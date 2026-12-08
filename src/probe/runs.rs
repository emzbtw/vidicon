//! `--probe-runs` (`devtools` only, sports hub ticket 07): from the
//! database alone, how event channels repeat a fixture in back-to-back
//! slots, which titles say when the match is, and where that falls
//! against the slots. Counts and title shapes only (letters as `a`,
//! digits as `9`): no titles, channel or provider names.

use crate::config::{Provider, Source};
use crate::fixture::{self, clock, stamp, twelve_hour};
use crate::import::unix_now;
use crate::store;
use std::collections::BTreeMap;

/// How far back runs are read, so a run that started before the window
/// is seen whole.
const BACK: i64 = 2 * 86_400;
/// The hub's window ahead (SPEC 8.2).
const AHEAD: i64 = 48 * 3600;

/// One run: one channel, one fixture, slots back to back.
struct Run {
    slots: Vec<(i64, i64)>,
    title: String,
}

impl Run {
    fn first(&self) -> (i64, i64) {
        self.slots[0]
    }

    fn last(&self) -> (i64, i64) {
        self.slots[self.slots.len() - 1]
    }
}

pub fn run(providers: &[Provider]) -> Result<(), String> {
    let db = store::open_reader(&crate::config::database_path()).map_err(|e| e.to_string())?;
    let now = unix_now();
    for (n, p) in (1..).zip(providers) {
        let kind = match p.source {
            Source::Xtream => "xtream",
            Source::M3u => "m3u",
        };
        let slots =
            store::hub_slots(&db, &p.id, now - BACK, now + AHEAD).map_err(|e| e.to_string())?;
        println!("\nprovider {n} ({kind}): {} fixture slots", slots.len());
        if slots.is_empty() {
            continue;
        }
        report(&runs(slots), now);
        let t = std::time::Instant::now();
        let n =
            store::fixture_count(&db, &p.id, now, now + AHEAD, None).map_err(|e| e.to_string())?;
        let counted = t.elapsed();
        // Every page of 100 after the last, the slowest, and the last
        // page by offset from the top, as `G` reads it.
        let (mut after, mut slowest, mut times) = (None::<(i64, String)>, 0.0f64, Vec::new());
        loop {
            let t = std::time::Instant::now();
            let page = store::fixtures(
                &db,
                &p.id,
                now,
                now + AHEAD,
                after.as_ref().map(|(s, k)| (*s, k.as_str())),
                0,
                100,
            )
            .map_err(|e| e.to_string())?;
            let ms = t.elapsed().as_secs_f64() * 1000.0;
            slowest = slowest.max(ms);
            times.push(ms);
            let Some(last) = page.last() else { break };
            after = Some((last.start, last.key.clone()));
        }
        let t = std::time::Instant::now();
        store::fixtures(
            &db,
            &p.id,
            now,
            now + AHEAD,
            None,
            n.saturating_sub(50),
            100,
        )
        .map_err(|e| e.to_string())?;
        println!(
            "hub rows: {n}, counted in {:.1} ms; pages {times:.1?}, slowest {slowest:.2} ms; last page by offset {:.1} ms",
            counted.as_secs_f64() * 1000.0,
            t.elapsed().as_secs_f64() * 1000.0
        );
    }
    Ok(())
}

/// Splits `(guide_id, fixture, start, stop, title)` rows, ordered by the
/// first three, into runs.
fn runs(slots: Vec<store::HubSlot>) -> Vec<Run> {
    let mut out: Vec<Run> = Vec::new();
    let mut last: Option<(String, String)> = None;
    for (guide, fixture, start, stop, title) in slots {
        let same = last.as_ref() == Some(&(guide.clone(), fixture.clone()));
        match out.last_mut() {
            Some(r) if same && r.last().1 == start => r.slots.push((start, stop)),
            _ => out.push(Run {
                slots: vec![(start, stop)],
                title,
            }),
        }
        last = Some((guide, fixture));
    }
    out
}

fn report(runs: &[Run], now: i64) {
    // Runs still in the hub's window.
    let live: Vec<&Run> = runs.iter().filter(|r| r.last().1 > now).collect();
    let multi: Vec<&Run> = live.iter().copied().filter(|r| r.slots.len() > 1).collect();
    let slots: usize = live
        .iter()
        .map(|r| r.slots.iter().filter(|s| s.1 > now).count())
        .sum();
    println!(
        "in the window: {slots} slots, {} runs, {} of them 2+ slots",
        live.len(),
        multi.len()
    );
    let mut lengths = BTreeMap::new();
    for r in &live {
        let bucket = match r.slots.len() {
            1 => "1",
            2..=4 => "2-4",
            5..=12 => "5-12",
            13..=24 => "13-24",
            _ => "25+",
        };
        *lengths.entry(bucket).or_insert(0) += 1;
    }
    println!("slots per run: {lengths:?}");

    // Where runs of 2+ start and end: at the match, or the guide's span.
    let mut bounds = BTreeMap::new();
    for r in &multi {
        let hour = |t: i64| t.rem_euclid(86_400) / 3600;
        *bounds
            .entry((hour(r.first().0), hour(r.last().1)))
            .or_insert(0) += 1;
    }
    let mut bounds: Vec<_> = bounds.into_iter().collect();
    bounds.sort_by_key(|&(k, c)| (-c, k));
    println!(
        "runs of 2+ by (first start, last stop) hour UTC, top: {:?}",
        &bounds[..bounds.len().min(5)]
    );

    let mut masks = BTreeMap::new();
    for r in &multi {
        *masks.entry(mask(&r.title)).or_insert(0) += 1;
    }
    let mut masks: Vec<_> = masks.into_iter().collect();
    masks.sort_by_key(|(m, c)| (-c, m.clone()));
    println!("title shapes of runs of 2+, top:");
    for (m, c) in masks.iter().take(10) {
        println!("  {c:5}  {m}");
    }

    // By what the title says of the match's time: the zone words beside
    // it, and where its kick-off (read in New York's time) falls.
    let mut shapes = BTreeMap::new();
    for r in &multi {
        let twelve = twelve_hour(&r.title).is_some();
        let has_clock = twelve || clock(&r.title).is_some();
        let shape = if stamp(&r.title).is_some() {
            "stamp"
        } else if has_clock && fixture::iso_date(&r.title).is_some() {
            "iso date"
        } else if has_clock && fixture::month_day(&r.title).is_some() {
            "month word"
        } else if has_clock && fixture::day_slash_month(&r.title).is_some() {
            "d/m"
        } else if has_clock {
            "clock, no day"
        } else {
            "no time"
        };
        let e = shapes
            .entry(shape)
            .or_insert_with(|| (0, BTreeMap::new(), BTreeMap::new(), BTreeMap::new()));
        e.0 += 1;
        let lower = r.title.to_lowercase();
        let zone = lower
            .split(|c: char| !c.is_ascii_alphanumeric())
            .find(|w| ["et", "est", "edt", "pt", "ct", "uk", "gmt", "utc", "cet"].contains(w))
            .unwrap_or("-")
            .to_owned();
        *e.1.entry((zone, if twelve { "12 h" } else { "24 h" }))
            .or_insert(0) += 1;
        if let Some(k) = fixture::kickoff(&r.title, r.last().0) {
            *e.2.entry(place(k, r)).or_insert(0) += 1;
            let when = if k + 7200 <= now - 7 * 86_400 {
                "ended a week+ ago"
            } else if k + 7200 <= now {
                "ended"
            } else if k < now + AHEAD {
                "live or in 48 h"
            } else if k < now + 7 * 86_400 {
                "in 2 to 7 days"
            } else {
                "a week+ ahead"
            };
            *e.3.entry(when).or_insert(0) += 1;
        }
    }
    for (shape, (n, zones, places, when)) in shapes {
        println!("{shape}: {n} runs; (zone word, clock): {zones:?}");
        if !places.is_empty() {
            println!("  kick-off against the run: {places:?}");
            println!("  kick-off against now: {when:?}");
        }
    }

    // A stamp and a 12 h time in one title: minutes between them.
    let mut agree = BTreeMap::new();
    for r in &multi {
        if let (Some(s), Some(m)) = (stamp(&r.title), twelve_hour(&r.title)) {
            let d = (i64::from(m) - s.rem_euclid(86_400) / 60).rem_euclid(1440);
            *agree.entry(d).or_insert(0) += 1;
        }
    }
    println!("12 h time minus the stamp's, minutes: {agree:?}");
    // With the stamp's day dropped: how often the next such clock after
    // the run's first or last slot (in New York) is the stamp's day.
    let mut found = BTreeMap::new();
    for r in &multi {
        let Some(s) = stamp(&r.title) else { continue };
        let next = |t: i64| {
            let t = t - 5 * 3600;
            let at = t.div_euclid(86_400) * 86_400 + s.rem_euclid(86_400);
            if at < t { at + 86_400 } else { at }
        };
        for (name, t) in [("first slot", r.first().0), ("last slot", r.last().0)] {
            let e = found.entry(name).or_insert((0, 0));
            e.0 += i32::from(next(t) == s);
            e.1 += 1;
        }
    }
    println!("the stamp's day from its clock alone, after the (right, of): {found:?}");

    // Ticket 07's rows, per channel, before one match on two channels is
    // made one row.
    let mut kinds = BTreeMap::new();
    for r in &live {
        let last = r.last();
        let one = r.slots.len() == 1;
        let (kind, start, stop) = match fixture::kickoff(&r.title, last.0) {
            Some(k) if one => ("one slot, kick-off", k, k + 7200),
            Some(k) => ("run, kick-off", k, k + 7200),
            None if one => ("one slot", last.0, last.1),
            None => ("run, no kick-off", last.0, last.1),
        };
        let e = kinds.entry(kind).or_insert((0, 0, 0, 0));
        e.0 += 1;
        if stop <= now {
            e.1 += 1;
        } else if start >= now + AHEAD {
            e.2 += 1;
        } else {
            e.3 += 1;
        }
    }
    println!("ticket 07 (runs, ended, after 48 h, in the hub): {kinds:?}");
}

/// Where `t` falls against a run's slots.
fn place(t: i64, r: &Run) -> &'static str {
    let (first, last) = (r.first(), r.last());
    if t < first.0 {
        "before"
    } else if t >= last.1 + 86_400 {
        "a day+ after"
    } else if t >= last.1 {
        "after, within a day"
    } else if t >= last.0 {
        "last slot"
    } else if t < first.1 {
        "first slot"
    } else {
        "middle slot"
    }
}

/// Letters as `a`, digits as `9`, repeats collapsed: a title's shape
/// without its words.
fn mask(title: &str) -> String {
    let mut out = String::new();
    for c in title.chars() {
        let m = if c.is_alphabetic() {
            'a'
        } else if c.is_ascii_digit() {
            '9'
        } else {
            c
        };
        if !(out.ends_with(m) && (m == 'a' || m == '9')) {
            out.push(m);
        }
    }
    out
}
