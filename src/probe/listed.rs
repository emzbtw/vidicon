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
use std::collections::BTreeMap;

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
        let airings =
            store::listed_airings(&db, &p.id, now, now + AHEAD).map_err(|e| e.to_string())?;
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
    }
    Ok(())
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
        let (x, y) = a.fixture.split_once(" v ").unwrap_or((&a.fixture, ""));
        let has = |side: &[String], k: &str| side.iter().any(|s| s == k);
        let both = has(&a.home, x) && has(&a.away, y) || has(&a.home, y) && has(&a.away, x);
        if both { "both" } else { "one" }.into()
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
