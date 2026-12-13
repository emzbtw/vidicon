//! `--probe-listed` (`devtools` only): from the database alone, the
//! schedule-first hub's airings (sports hub ticket 16) by whether their
//! channel is in a category marked sport (ticket 10), to decide whether
//! that filter should apply to listed rows. Counts and title shapes only:
//! no titles, channel, category or provider names.

use super::runs::mask;
use crate::config::{Provider, Source};
use crate::fixture;
use crate::import::unix_now;
use crate::store::{self, ListedAiring};
use std::collections::{BTreeMap, BTreeSet, HashMap};

/// The hub's window ahead (SPEC 8.2).
const AHEAD: i64 = 48 * 3600;

pub fn run(providers: &[Provider]) -> Result<(), String> {
    let db = store::open_reader(&crate::config::database_path()).map_err(|e| e.to_string())?;
    let now = unix_now();
    for (n, p) in (1..).zip(providers) {
        let kind = match p.source {
            Source::Xtream => "xtream",
            Source::M3u => "m3u",
        };
        let marked = store::any_sport(&db, &p.id).map_err(|e| e.to_string())?;
        let airings = store::listed_airings(&db, &p.id, now, now + AHEAD, false)
            .map_err(|e| e.to_string())?;
        println!(
            "\nprovider {n} ({kind}): {} airings, categories marked sport: {}",
            airings.len(),
            if marked {
                "yes"
            } else {
                "none (the filter keeps every channel)"
            }
        );
        if !airings.is_empty() {
            report(&airings, marked);
        }
        let past = store::listed_airings(&db, &p.id, now, now, true).map_err(|e| e.to_string())?;
        if !past.is_empty() {
            let sides = store::listed_sides(&db).map_err(|e| e.to_string())?;
            report_past(&past, &sides, now);
        }
    }
    Ok(())
}

/// Matched airings of events that started in the last day, ended or not
/// (ticket 21): when they start against the listed start, by sport, and
/// those whose other side is another listed event's team.
fn report_past(airings: &[ListedAiring], sides: &HashMap<String, Vec<String>>, now: i64) {
    let rows: BTreeSet<&str> = airings.iter().map(|a| a.key.as_str()).collect();
    println!(
        "  last 24 h: {} matched airings on {} rows",
        airings.len(),
        rows.len()
    );
    const BUCKETS: [&str; 5] = [
        "over 30 min before",
        "within 30 min",
        "30 to 90 min after",
        "90 to 180 min after",
        "over 180 min after",
    ];
    let bucket = |a: &ListedAiring| match (a.kickoff - a.listed_start) / 60 {
        ..-30 => 0,
        -30..=30 => 1,
        31..=90 => 2,
        91..=180 => 3,
        _ => 4,
    };
    let mut by_sport: BTreeMap<&str, [usize; 5]> = BTreeMap::new();
    for a in airings {
        by_sport.entry(&a.sport).or_default()[bucket(a)] += 1;
    }
    let mut all = [0; 5];
    for v in by_sport.values() {
        for (t, n) in all.iter_mut().zip(v) {
            *t += n;
        }
    }
    println!("    kick-off against the listed start:");
    for (i, label) in BUCKETS.iter().enumerate() {
        println!("      {:>4}  {label}", all[i]);
    }
    println!("    by sport (the same five, in order):");
    for (sport, v) in &by_sport {
        println!("      {sport}: {v:?}");
    }
    // Rows with an airing not ended, by its end: the rule before ticket
    // 21. Matched airings now stop 30 min after the listed start, so the
    // later buckets above read none.
    let mut last: BTreeMap<&str, (i64, i64, &str)> = BTreeMap::new();
    for a in airings {
        let r = last
            .entry(&a.key)
            .or_insert((a.listed_start, a.stop, &a.sport));
        r.1 = r.1.max(a.stop);
    }
    println!("    rows live now, by how long since the listed start:");
    let mut live: BTreeMap<(&str, &str), usize> = BTreeMap::new();
    for (start, stop, sport) in last.values() {
        if *stop > now && *start <= now {
            let since = match (now - start) / 60 {
                ..=150 => "up to 2 h 30 min",
                151..=240 => "2 h 30 min to 4 h",
                _ => "over 4 h",
            };
            *live.entry((sport, since)).or_default() += 1;
        }
    }
    for ((sport, since), n) in &live {
        println!("      {n:>4}  {sport}, {since}");
    }
    // On-time airings' lengths, minutes, by sport: what the guide gives.
    println!("    on-time airings' lengths by sport (min, quartiles, max, minutes):");
    let mut lengths: BTreeMap<&str, Vec<i64>> = BTreeMap::new();
    for a in airings.iter().filter(|a| bucket(a) == 1) {
        lengths
            .entry(&a.sport)
            .or_default()
            .push((a.stop - a.start) / 60);
    }
    for (sport, v) in &mut lengths {
        v.sort_unstable();
        let q = |f: usize| v[(v.len() - 1) * f / 4];
        println!(
            "      {sport}: {} {} {} {} {} ({} airings)",
            q(0),
            q(1),
            q(2),
            q(3),
            q(4),
            v.len()
        );
    }
    // One side named exactly; the other another listed event's team.
    let mut other = 0;
    let mut other_rows: BTreeSet<&str> = BTreeSet::new();
    let mut one = 0;
    for a in airings {
        if store::both_named(&a.home, &a.away, &a.fixture) {
            continue;
        }
        one += 1;
        if store::other_listed_team(&a.home, &a.away, &a.fixture, &a.key, sides) {
            other += 1;
            other_rows.insert(&a.key);
        }
    }
    println!("    one side named: {one} airings");
    println!(
        "      the other another listed team: {other} airings on {} rows",
        other_rows.len()
    );
}

fn report(airings: &[ListedAiring], marked: bool) {
    let rows: std::collections::BTreeSet<&str> = airings.iter().map(|a| a.key.as_str()).collect();
    println!("  rows: {}", rows.len());
    // With none marked, every airing, to see what marking would cost.
    let outside: Vec<&ListedAiring> = if marked {
        // Rows by where their airings are.
        let mut rows: BTreeMap<&str, (usize, usize)> = BTreeMap::new();
        for a in airings {
            let r = rows.entry(&a.key).or_default();
            if a.marked {
                r.0 += 1;
            } else {
                r.1 += 1;
            }
        }
        let count = |f: &dyn Fn(&(usize, usize)) -> bool| rows.values().filter(|r| f(r)).count();
        println!(
            "    every airing in a marked category: {}",
            count(&|r| r.1 == 0)
        );
        println!(
            "    some outside (the filter drops those channels): {}",
            count(&|r| r.0 > 0 && r.1 > 0)
        );
        println!(
            "    all outside (the filter drops the row): {}",
            count(&|r| r.0 == 0)
        );
        let outside: Vec<&ListedAiring> = airings.iter().filter(|a| !a.marked).collect();
        println!("  airings outside a marked category: {}", outside.len());
        outside
    } else {
        // Rows whose airings are all on channels no sport word names:
        // what marking the sport-named categories would drop.
        let mut named: BTreeMap<&str, bool> = BTreeMap::new();
        for a in airings {
            *named.entry(&a.key).or_default() |= sport_named(a) != "neither";
        }
        println!(
            "    with no airing whose category or channel names a sport: {}",
            named.values().filter(|n| !**n).count()
        );
        println!("  every airing:");
        airings.iter().collect()
    };
    let by = |label: &str, f: &dyn Fn(&ListedAiring) -> String| {
        let mut m: BTreeMap<String, usize> = BTreeMap::new();
        for a in &outside {
            *m.entry(f(a)).or_default() += 1;
        }
        let mut v: Vec<_> = m.into_iter().collect();
        v.sort_by(|x, y| y.1.cmp(&x.1).then_with(|| x.0.cmp(&y.0)));
        println!("    by {label}:");
        for (k, n) in v.iter().take(12) {
            println!("      {n:>4}  {k}");
        }
        if v.len() > 12 {
            println!("      ... {} more", v.len() - 12);
        }
    };
    by("the channel's category or name naming a sport", &|a| {
        sport_named(a).into()
    });
    by("start against the listed start", &|a| {
        let d = (a.start - a.listed_start) / 60;
        match d {
            ..-60 => "over 60 min before",
            -60..-15 => "15 to 60 min before",
            -15..=15 => "within 15 min",
            16..=60 => "15 to 60 min after",
            _ => "over 60 min after",
        }
        .into()
    });
    by("length", &|a| {
        match (a.stop - a.start) / 60 {
            ..60 => "under 60 min",
            60..=150 => "60 to 150 min",
            _ => "over 150 min",
        }
        .into()
    });
    by("sides named exactly", &|a| {
        if store::both_named(&a.home, &a.away, &a.fixture) {
            "both"
        } else {
            "one"
        }
        .into()
    });
    by("title shape", &|a| mask(&a.title));
}

/// Whether the airing's channel's category or name names a sport.
fn sport_named(a: &ListedAiring) -> &'static str {
    let named = |s: &str| fixture::sport([s, "", "", ""]).is_some();
    if named(a.category.as_deref().unwrap_or_default()) {
        "category names a sport"
    } else if named(&a.channel) {
        "channel name names a sport"
    } else {
        "neither"
    }
}
