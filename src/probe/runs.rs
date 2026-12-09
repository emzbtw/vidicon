//! `--probe-runs` (`devtools` only, sports hub ticket 07): from the
//! database alone, how event channels repeat a fixture in back-to-back
//! slots, which titles say when the match is, and where that falls
//! against the slots; then one row per match across its airings (ticket
//! 09). Counts and title shapes only (letters as `a`, digits as `9`): no
//! titles, channel or provider names.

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
    guide: String,
    fixture: String,
    slots: Vec<(i64, i64)>,
    title: String,
    /// The stored kick-off when it is the title's (ticket 07).
    kickoff: Option<i64>,
}

impl Run {
    fn first(&self) -> (i64, i64) {
        self.slots[0]
    }

    fn last(&self) -> (i64, i64) {
        self.slots[self.slots.len() - 1]
    }

    /// An event channel's run (2+ slots, or a title's kick-off) or an
    /// ordinary channel's programme, with a title kick-off or none.
    fn kind(&self) -> &'static str {
        let event = self.slots.len() > 1 || self.kickoff.is_some();
        match (event, self.kickoff.is_some()) {
            (true, true) => "event, title kick-off",
            (true, false) => "event, none",
            (false, true) => "ordinary, title kick-off",
            (false, false) => "ordinary, none",
        }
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
        let runs = runs(slots);
        report(&runs, now);
        let reach = store::guide_reach(&db, &p.id).map_err(|e| e.to_string())?;
        let cats = store::guide_categories(&db, &p.id).map_err(|e| e.to_string())?;
        airings(&runs, now, &reach, &cats);
        let t = std::time::Instant::now();
        let n =
            store::fixture_count(&db, &p.id, now, now + AHEAD, None).map_err(|e| e.to_string())?;
        let counted = t.elapsed();
        // Every page of 100 after the last, the slowest, and the last
        // page by offset from the top, as `G` reads it.
        let (mut after, mut slowest, mut times) = (None::<(i64, String)>, 0.0f64, Vec::new());
        let mut hub = Vec::new();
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
            hub.extend(page);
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
        // The filter (ticket 06): its texts, read on `/`, then a match per
        // keystroke, for queries of growing length.
        let t = std::time::Instant::now();
        let texts = crate::search::Fixtures::read(&db, &p.id, now, now + AHEAD)
            .map_err(|e| e.to_string())?;
        let read = t.elapsed().as_secs_f64() * 1000.0;
        let mut search = crate::search::Search::new();
        let matched: Vec<String> = ["c", "ci", "cit", "city", "city v", "fc"]
            .iter()
            .map(|q| {
                let t = std::time::Instant::now();
                let n = texts.matching(&mut search, q).len();
                format!("{q:?} {n} in {:.1} ms", t.elapsed().as_secs_f64() * 1000.0)
            })
            .collect();
        println!(
            "hub filter: {} rows' texts in {read:.1} ms; {}",
            texts.rows.len(),
            matched.join(", ")
        );
        let cats = store::channel_categories(&db, &p.id).map_err(|e| e.to_string())?;
        sports(&hub, &cats);
        slot_recordings(&hub, &runs);
    }
    Ok(())
}

/// Sports and their words, lowercased, matched as whole words (ticket
/// 13). Sport and league words only, no provider data.
const SPORTS: [(&str, &[&str]); 21] = [
    (
        "american football",
        &[
            "american football",
            "nfl",
            "ncaaf",
            "cfb",
            "college football",
            "high school football",
            "hs football",
            "ncaa football",
            "xfl",
            "ufl",
            "cfl",
            "super bowl",
        ],
    ),
    (
        "football",
        &[
            "football",
            "soccer",
            "futbol",
            "premier league",
            "epl",
            "la liga",
            "laliga",
            "serie a",
            "serie b",
            "bundesliga",
            "ligue 1",
            "ligue 2",
            "champions league",
            "europa league",
            "conference league",
            "fa cup",
            "national league",
            "efl",
            "carabao",
            "eredivisie",
            "primeira",
            "uefa",
            "fifa",
            "mls",
            "liga mx",
            "spl",
            "spfl",
            "a league",
            "j league",
            "ucl",
            "copa",
        ],
    ),
    (
        "basketball",
        &[
            "basketball",
            "hoops",
            "nba",
            "wnba",
            "ncaab",
            "cbb",
            "euroleague",
            "eurocup",
            "g league",
            "nbl",
            "acb",
        ],
    ),
    (
        "ice hockey",
        &["hockey", "nhl", "ahl", "khl", "shl", "ohl", "whl", "echl"],
    ),
    ("baseball", &["baseball", "mlb", "npb", "kbo", "milb"]),
    (
        "tennis",
        &[
            "tennis",
            "atp",
            "wta",
            "wimbledon",
            "roland garros",
            "davis cup",
        ],
    ),
    (
        "cricket",
        &[
            "cricket",
            "t20",
            "t20i",
            "odi",
            "ipl",
            "bbl",
            "big bash",
            "test match",
            "sa20",
            "ilt20",
            "psl",
            "cpl",
            "ashes",
        ],
    ),
    (
        "rugby",
        &[
            "rugby",
            "nrl",
            "six nations",
            "top 14",
            "urc",
            "super rugby",
            "state of origin",
        ],
    ),
    (
        "motorsport",
        &[
            "f1",
            "formula 1",
            "formula one",
            "motogp",
            "nascar",
            "indycar",
            "wrc",
            "wec",
            "supercars",
            "motorsport",
            "motorsports",
        ],
    ),
    (
        "combat",
        &[
            "ufc",
            "boxing",
            "mma",
            "bellator",
            "pfl",
            "wwe",
            "aew",
            "kickboxing",
            "wrestling",
        ],
    ),
    ("golf", &["golf", "pga", "lpga", "ryder cup"]),
    ("darts", &["darts", "pdc"]),
    ("snooker", &["snooker"]),
    ("volleyball", &["volleyball"]),
    ("handball", &["handball"]),
    ("cycling", &["cycling", "tour de france", "giro"]),
    ("aussie rules", &["afl", "aussie rules"]),
    ("gaelic", &["gaa", "hurling", "gaelic"]),
    ("lacrosse", &["lacrosse", "pll", "nll"]),
    ("horse racing", &["horse racing"]),
    ("softball", &["softball"]),
];

/// What a source's words tell of a row's sport.
#[derive(Clone, Copy)]
enum Told {
    One(&'static str),
    Several,
}

/// What `text` tells, `None` with no sport word. American football's
/// words win over football's, so `college football` is the first.
fn tell(text: &str) -> Option<Told> {
    let words: String = text
        .to_lowercase()
        .chars()
        .map(|c| if c.is_alphanumeric() { c } else { ' ' })
        .collect();
    let words = format!(
        " {} ",
        words.split_whitespace().collect::<Vec<_>>().join(" ")
    );
    let mut found: Vec<&str> = SPORTS
        .iter()
        .filter(|(_, ws)| ws.iter().any(|w| words.contains(&format!(" {w} "))))
        .map(|(s, _)| *s)
        .collect();
    if found.contains(&"american football") {
        found.retain(|s| *s != "football");
    }
    match found.as_slice() {
        [] => None,
        [one] => Some(Told::One(one)),
        _ => Some(Told::Several),
    }
}

/// Ticket 13: the hub's rows (as `store::fixtures` pages them, so sport
/// marks apply) by what tells their sport: the best channel's category,
/// the competition, the best channel's name, the title, each alone and
/// in that order; rows by sport, sources that disagree, rows told by
/// none.
fn sports(rows: &[store::FixtureRow], cats: &std::collections::HashMap<i64, Option<String>>) {
    const SOURCES: [&str; 4] = ["category", "competition", "channel", "title"];
    // Per source alone: rows it tells one sport, rows it names several.
    let (mut one_alone, mut several_alone) = ([0; 4], [0; 4]);
    let mut first_by = [0; 4];
    let mut by_sport: BTreeMap<&str, usize> = BTreeMap::new();
    let (mut none, mut disagree, mut only_several) = (0, 0, 0);
    let mut pairs: BTreeMap<(&str, &str), usize> = BTreeMap::new();
    for r in rows {
        let texts = [
            cats.get(&r.best.key).cloned().flatten().unwrap_or_default(),
            r.competition.clone().unwrap_or_default(),
            r.best.name.clone(),
            r.title.clone(),
        ];
        let told: Vec<Option<Told>> = texts.iter().map(|t| tell(t)).collect();
        for (i, t) in told.iter().enumerate() {
            match t {
                Some(Told::One(_)) => one_alone[i] += 1,
                Some(Told::Several) => several_alone[i] += 1,
                None => {}
            }
        }
        let one: Vec<(usize, &str)> = told
            .iter()
            .enumerate()
            .filter_map(|(i, t)| match t {
                Some(Told::One(s)) => Some((i, *s)),
                _ => None,
            })
            .collect();
        match one.first() {
            Some(&(i, sport)) => {
                first_by[i] += 1;
                *by_sport.entry(sport).or_insert(0) += 1;
            }
            None if told.iter().any(Option::is_some) => only_several += 1,
            None => none += 1,
        }
        if one.iter().any(|(_, s)| *s != one[0].1) {
            disagree += 1;
            for (a, (i, x)) in one.iter().enumerate() {
                for (j, y) in &one[a + 1..] {
                    if x != y {
                        *pairs.entry((SOURCES[*i], SOURCES[*j])).or_insert(0) += 1;
                    }
                }
            }
        }
    }
    let n = rows.len().max(1);
    let pct = |c: usize| (c * 100 + n / 2) / n;
    println!("\nticket 13: {} hub rows, sport told", rows.len());
    for (i, s) in SOURCES.iter().enumerate() {
        println!(
            "  by the {s} alone: {} ({} %), two sports or more {}",
            one_alone[i],
            pct(one_alone[i]),
            several_alone[i]
        );
    }
    let told: usize = first_by.iter().sum();
    println!(
        "  in order: {told} ({} %), first by {:?}; two sports or more only {only_several}; by none {none} ({} %)",
        pct(told),
        SOURCES.iter().zip(first_by).collect::<Vec<_>>(),
        pct(none)
    );
    let mut counts: Vec<_> = by_sport.into_iter().collect();
    counts.sort_by_key(|&(s, c)| (std::cmp::Reverse(c), s));
    println!("  by sport: {counts:?}");
    println!("  rows whose sources disagree: {disagree}, by pair {pairs:?}");
}

/// Splits [`store::HubSlot`]s, ordered by guide, fixture and start, into
/// runs.
fn runs(slots: Vec<store::HubSlot>) -> Vec<Run> {
    let mut out: Vec<Run> = Vec::new();
    let mut last: Option<(String, String)> = None;
    for (guide, fixture, start, stop, title, kickoff, from_title) in slots {
        let same = last.as_ref() == Some(&(guide.clone(), fixture.clone()));
        let kickoff = from_title.then_some(kickoff);
        match out.last_mut() {
            Some(r) if same && r.last().1 == start => {
                r.slots.push((start, stop));
                r.kickoff = kickoff;
            }
            _ => out.push(Run {
                guide: guide.clone(),
                fixture: fixture.clone(),
                slots: vec![(start, stop)],
                title,
                kickoff,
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

/// One airing of a match: a run, at its kick-off when its title gives one.
struct Airing<'a> {
    run: &'a Run,
    start: i64,
    stop: i64,
    /// None for a replay.
    key: Option<String>,
}

/// Ticket 09: ticket 07's rows (one per run) against one row per match:
/// a match is a [`fixture::detect`] key, the teams, and its row is its
/// earliest airing, as `store::hub_from` reads it. Counts replays among
/// the stored fixtures (none once migration 35 has run), what still
/// splits a match, and the airings the row leaves out.
fn airings(
    runs: &[Run],
    now: i64,
    reach: &std::collections::HashMap<String, i64>,
    cats: &std::collections::HashMap<String, Vec<Option<String>>>,
) {
    use std::collections::{BTreeSet, HashMap, HashSet};
    let all: Vec<Airing> = runs
        .iter()
        .map(|r| {
            let (start, stop) = r.kickoff.map_or(r.last(), |k| (k, k + 7200));
            let key = fixture::detect(&r.title, r.last().0).map(|f| f.key);
            Airing {
                run: r,
                start,
                stop,
                key,
            }
        })
        .collect();
    let window: Vec<&Airing> = all
        .iter()
        .filter(|a| a.stop > now && a.start < now + AHEAD)
        .collect();
    let rows = |of: &[&Airing]| {
        of.iter()
            .map(|a| (a.start, a.run.fixture.as_str()))
            .collect::<HashSet<_>>()
            .len()
    };
    let kept: Vec<&Airing> = window.iter().copied().filter(|a| a.key.is_some()).collect();
    let key = |a: &Airing| a.key.clone().unwrap_or_default();
    let mut groups: HashMap<String, Vec<&Airing>> = HashMap::new();
    for a in &kept {
        groups.entry(key(a)).or_default().push(a);
    }
    println!(
        "\nticket 09: {} rows as stored keys them, {} of them replays; {} matches by teams",
        rows(&window),
        rows(&window) - rows(&kept),
        groups.len()
    );

    // Still split: two keys at one start with the sides swapped, or
    // sharing one side.
    let sides = |k: &str| {
        k.split_once(" v ")
            .map(|(h, a)| (h.to_owned(), a.to_owned()))
    };
    let mut at: HashMap<i64, BTreeSet<String>> = HashMap::new();
    for a in &kept {
        at.entry(a.start).or_default().insert(key(a));
    }
    let (mut swapped, mut one_side) = (0, 0);
    for keys in at.values() {
        let keys: Vec<_> = keys.iter().filter_map(|k| sides(k)).collect();
        for (i, x) in keys.iter().enumerate() {
            for y in &keys[i + 1..] {
                if x.0 == y.1 && x.1 == y.0 {
                    swapped += 1;
                } else if x.0 == y.0 || x.1 == y.1 {
                    one_side += 1;
                }
            }
        }
    }
    println!("split at one start: {swapped} swapped sides, {one_side} sharing one side");

    // Within a match, title kick-offs: agreeing, close (a zone or a
    // typo), or far apart (a series).
    let mut kickoffs = BTreeMap::new();
    for g in groups.values() {
        let ks: BTreeSet<i64> = g.iter().filter_map(|a| a.run.kickoff).collect();
        let span = ks.last().zip(ks.first()).map_or(0, |(l, f)| l - f);
        let kind = match (ks.len(), g.iter().any(|a| a.run.kickoff.is_none())) {
            (0, _) => "none",
            (1, false) => "one",
            (1, true) => "one, and rows without",
            _ if span < 6 * 3600 => "under 6 h apart",
            _ if span < 24 * 3600 => "6 to 24 h apart",
            _ => "24 h+ apart",
        };
        *kickoffs.entry(kind).or_insert(0) += 1;
    }
    println!("matches by title kick-offs: {kickoffs:?}");

    // The row: an airing with no airing of its teams starting in the 48 h
    // before it, unless the two titles' kick-offs are 6 h+ apart (a
    // series). Those it leaves out either overlap the earlier one or
    // start after it ended, reruns, by how long after the first.
    let mut by_key: HashMap<String, Vec<&Airing>> = HashMap::new();
    for a in all.iter().filter(|a| a.key.is_some()) {
        by_key.entry(key(a)).or_default().push(a);
    }
    let mut first: HashSet<(i64, String)> = HashSet::new();
    let mut row_airings: Vec<&Airing> = Vec::new();
    // Per channel: its airings, and those the rule calls reruns.
    let mut per_channel: HashMap<&str, (usize, usize)> = HashMap::new();
    let (mut overlapping, mut reruns, mut series) = (0, BTreeMap::new(), 0);
    for a in &kept {
        let k = key(a);
        let earlier: Vec<&&Airing> = by_key[&k]
            .iter()
            .filter(|e| e.start < a.start && e.start >= a.start - AHEAD)
            .collect();
        let same: Vec<&&&Airing> = earlier
            .iter()
            .filter(|e| {
                !e.run
                    .kickoff
                    .zip(a.run.kickoff)
                    .is_some_and(|(x, y)| (x - y).abs() >= 6 * 3600)
            })
            .collect();
        per_channel.entry(a.run.guide.as_str()).or_default().0 += 1;
        if same.is_empty() {
            series += usize::from(!earlier.is_empty());
            first.insert((a.start, k));
            row_airings.push(a);
        } else if same.iter().all(|e| e.stop > a.start) {
            overlapping += 1;
        } else {
            per_channel.entry(a.run.guide.as_str()).or_default().1 += 1;
            let since = a.start - same.iter().map(|e| e.start).min().unwrap_or(a.start);
            let bucket = match since {
                s if s < 6 * 3600 => "under 6 h",
                s if s < 24 * 3600 => "6 to 24 h",
                _ => "24 to 48 h",
            };
            *reruns.entry(bucket).or_insert(0) += 1;
        }
    }
    println!(
        "one row per match: {} rows; airings left out: {overlapping} overlapping an earlier one, reruns {reruns:?}; {series} rows a series",
        first.len()
    );

    // Rows still split by a side spelled otherwise (after accents and
    // fillers, ticket 09): pairs of rows under 2 h apart, by keys. Those
    // sharing one side exactly, by how the other sides differ: one's words
    // inside the other's (a word more), the same first word or its start
    // (a short form), or neither (another match: a team's other sport or
    // side). Then pairs sharing no side but both sides' first words. Each
    // pair counts once, and each row in a likely duplicate pair once.
    let first_word = |x: &str| x.split(' ').next().unwrap_or("").to_owned();
    let first_words_close = |x: &str, y: &str| {
        let (x, y) = (first_word(x), first_word(y));
        x == y || x.len().min(y.len()) >= 3 && (x.starts_with(&y) || y.starts_with(&x))
    };
    let word_inside = |x: &str, y: &str| {
        let (x, y) = (format!(" {x} "), format!(" {y} "));
        x.contains(&y) || y.contains(&x)
    };
    let row_sides: Vec<(i64, String, (String, String))> = row_airings
        .iter()
        .filter_map(|a| Some((a.start, key(a), sides(&key(a))?)))
        .collect();
    let (mut word_more, mut short, mut apart, mut both_close) = (0, 0, 0, 0);
    let mut duplicate_rows: HashSet<(i64, &str)> = HashSet::new();
    for (i, (s1, k1, (h, w))) in row_sides.iter().enumerate() {
        for (s2, k2, (bh, bw)) in &row_sides[i + 1..] {
            if k1 == k2 || (s1 - s2).abs() >= 2 * 3600 {
                continue;
            }
            let other = if h == bh {
                Some((w, bw))
            } else if h == bw {
                Some((w, bh))
            } else if w == bh {
                Some((h, bw))
            } else if w == bw {
                Some((h, bh))
            } else {
                None
            };
            let duplicate = match other {
                Some((x, y)) if word_inside(x, y) => {
                    word_more += 1;
                    true
                }
                Some((x, y)) if first_words_close(x, y) => {
                    short += 1;
                    true
                }
                Some(_) => {
                    apart += 1;
                    false
                }
                None if (first_words_close(h, bh) && first_words_close(w, bw))
                    || (first_words_close(h, bw) && first_words_close(w, bh)) =>
                {
                    both_close += 1;
                    true
                }
                None => false,
            };
            if duplicate {
                duplicate_rows.insert((*s1, k1));
                duplicate_rows.insert((*s2, k2));
            }
        }
    }
    println!(
        "pairs of rows under 2 h apart sharing one side: {word_more} a word more, {short} a short form, {apart} neither; sharing both sides' first words only: {both_close}; rows in a likely duplicate pair: {}",
        duplicate_rows.len()
    );

    upcoming(&row_airings, &all, now, reach, &per_channel);
    sport_categories(&row_airings, &kept, cats);

    // Keys' shapes, to see what the key leaves in.
    let mut masks = BTreeMap::new();
    for k in groups.keys() {
        *masks.entry(mask(k)).or_insert(0) += 1;
    }
    let mut masks: Vec<_> = masks.into_iter().collect();
    masks.sort_by_key(|(m, c)| (-c, m.clone()));
    println!("key shapes, top: {:?}", &masks[..masks.len().min(8)]);
    let digits = groups
        .keys()
        .filter(|k| k.contains(|c: char| c.is_ascii_digit()))
        .count();
    let long = groups.keys().filter(|k| k.split(' ').count() > 9).count();
    println!("keys with a digit: {digits}; with 10+ words: {long}");
}

/// The rows the hub shows as starting later (not live), the ones a user
/// may see as reruns (ticket 09 hand-off): counted by what the guide could
/// tell a rerun by. `rows` are the airings that make a row, `all` every
/// airing read, `reach` each channel's earliest stored programme, and
/// `per_channel` each channel's airings and reruns by the rule.
fn upcoming(
    rows: &[&Airing],
    all: &[Airing],
    now: i64,
    reach: &std::collections::HashMap<String, i64>,
    per_channel: &std::collections::HashMap<&str, (usize, usize)>,
) {
    // One per row: the first channel of each (start, teams).
    let mut seen = std::collections::HashSet::new();
    let up: Vec<&&Airing> = rows
        .iter()
        .filter(|a| a.start > now && seen.insert((a.start, a.key.clone())))
        .collect();
    let mut signals = BTreeMap::new();
    let mut kinds = BTreeMap::new();
    let mut ahead = BTreeMap::new();
    let mut later = BTreeMap::new();
    let mut short_reach = BTreeMap::new();
    let mut near = BTreeMap::new();
    let mut share = BTreeMap::new();
    let mut hours: BTreeMap<&str, [usize; 8]> = BTreeMap::new();
    for a in &up {
        let r = a.run;
        let kind = r.kind();
        *kinds.entry(kind).or_insert(0) += 1;
        let h = a.start - now;
        *ahead
            .entry(match h {
                h if h < 6 * 3600 => "under 6 h",
                h if h < 24 * 3600 => "6 to 24 h",
                _ => "24 to 48 h",
            })
            .or_insert(0) += 1;
        let key = a.key.clone().unwrap_or_default();
        let n = all
            .iter()
            .filter(|b| {
                b.key.as_deref() == Some(key.as_str()) && b.start > a.start && b.start < now + AHEAD
            })
            .count();
        *later
            .entry(match n {
                0 => "none",
                1 => "1",
                _ => "2+",
            })
            .or_insert(0) += 1;
        // The channel's guide starts less than 48 h before the airing,
        // so an earlier airing there could be out of reach.
        let gap = reach.get(&r.guide).map_or(0, |e| a.start - e);
        *short_reach
            .entry((
                kind,
                match gap {
                    g if g < 12 * 3600 => "under 12 h",
                    g if g < AHEAD => "12 to 48 h",
                    _ => "48 h+",
                },
            ))
            .or_insert(0) += 1;
        // An earlier airing, ended, within 48 h, of teams sharing a side
        // or one side's words inside the other's: a spelling apart.
        let sides = |k: &str| {
            k.split_once(" v ")
                .map(|(h, w)| (h.to_owned(), w.to_owned()))
        };
        let close = |x: &str, y: &str| x == y || x.contains(y) || y.contains(x);
        let found = sides(&key).is_some_and(|(h, w)| {
            all.iter().any(|b| {
                b.stop <= a.start
                    && b.start >= a.start - AHEAD
                    && b.key.as_deref() != Some(key.as_str())
                    && b.key.as_deref().and_then(sides).is_some_and(|(bh, bw)| {
                        (close(&h, &bh) && close(&w, &bw)) || (close(&h, &bw) && close(&w, &bh))
                    })
            })
        });
        *near.entry((kind, found)).or_insert(0) += 1;
        let (n, re) = per_channel.get(r.guide.as_str()).copied().unwrap_or((1, 0));
        let pct = re * 100 / n.max(1);
        *share
            .entry((
                kind,
                match pct {
                    0 => "0 %",
                    p if p < 25 => "under 25 %",
                    p if p < 50 => "25 to 50 %",
                    _ => "50 %+",
                },
            ))
            .or_insert(0) += 1;
        let hour = (a.start.rem_euclid(86_400) / 3600 / 3) as usize;
        hours.entry(kind).or_insert([0; 8])[hour] += 1;
        // Ordinary channels with no title kick-off: which signals each has.
        if kind == "ordinary, none" {
            let mut on = Vec::new();
            if gap < 12 * 3600 {
                on.push("reach");
            }
            if found {
                on.push("spelling");
            }
            if pct >= 25 {
                on.push("channel");
            }
            if (2..5).contains(&hour) {
                on.push("06-15 UTC");
            }
            *signals.entry(on.len()).or_insert(0) += 1;
        }
    }
    println!("\nupcoming rows (not live): {}", up.len());
    println!(
        "ordinary, none, by rerun signals (reach under 12 h, spelling, channel 25 %+, 06-15 UTC): {signals:?}"
    );
    println!("by kind: {kinds:?}");
    println!("starting in: {ahead:?}");
    println!("later airings of the same teams in the window: {later:?}");
    println!("channel's guide reach before the airing: {short_reach:?}");
    println!("an ended airing within 48 h spelled otherwise: {near:?}");
    println!("channel's airings the rule calls reruns: {share:?}");
    println!("start hour, UTC, 3 h buckets from 00: {hours:?}");
    // The same for title kick-offs anywhere, the hours matches are played.
    let mut played = [0usize; 8];
    for a in all.iter().filter(|a| a.run.kickoff.is_some()) {
        played[(a.start.rem_euclid(86_400) / 3600 / 3) as usize] += 1;
    }
    println!("title kick-offs read, by the same hours: {played:?}");
}

/// Ticket 10: the hub's rows by whether their channels' live categories
/// name a sport (the words of `--probe-fixtures`), by kind. A row's
/// channels are the airings of its teams starting while its first airing
/// is on. Then the categories without a sport word that hold rows'
/// channels: how many, and how many of them hold most of those rows.
fn sport_categories(
    rows: &[&Airing],
    kept: &[&Airing],
    cats: &std::collections::HashMap<String, Vec<Option<String>>>,
) {
    use std::collections::{HashMap, HashSet};
    let sporty = |name: &str| {
        let name = name.to_lowercase();
        super::fixtures::SPORTY.iter().any(|w| name.contains(w))
    };
    let mut by_key: HashMap<&str, Vec<&Airing>> = HashMap::new();
    for a in kept {
        if let Some(k) = a.key.as_deref() {
            by_key.entry(k).or_default().push(a);
        }
    }
    let mut seen = HashSet::new();
    let mut table: BTreeMap<(&str, &str), usize> = BTreeMap::new();
    // Rows with no channel in a sport-named category, per other category.
    let mut other: HashMap<&str, usize> = HashMap::new();
    let mut unlisted = 0;
    for a in rows {
        let Some(key) = a.key.as_deref() else {
            continue;
        };
        if !seen.insert((a.start, key)) {
            continue;
        }
        let r = a.run;
        let kind = r.kind();
        let names: Vec<Option<&str>> = by_key[key]
            .iter()
            .filter(|b| b.start >= a.start && b.start < a.stop)
            .flat_map(|b| cats.get(&b.run.guide).into_iter().flatten())
            .map(|n| n.as_deref())
            .collect();
        let named = names.iter().filter(|n| n.is_some_and(sporty)).count();
        let class = match named {
            0 => "none",
            n if n == names.len() => "all",
            _ => "some",
        };
        *table.entry((kind, class)).or_insert(0) += 1;
        if named == 0 {
            let mut each: HashSet<Option<&str>> = names.into_iter().collect();
            unlisted += usize::from(each.remove(&None));
            for n in each.into_iter().flatten() {
                *other.entry(n).or_insert(0) += 1;
            }
        }
    }
    let rows = seen.len();
    println!(
        "\nticket 10: {rows} rows by kind and channels in sport-named categories (all, some, none): {table:?}"
    );
    let mut counts: Vec<usize> = other.values().copied().collect();
    counts.sort_unstable_by(|a, b| b.cmp(a));
    let total: usize = counts.iter().sum();
    let mut sum = 0;
    let most = counts
        .iter()
        .take_while(|&&c| {
            let before = sum;
            sum += c;
            before * 10 < total * 8
        })
        .count();
    println!(
        "rows with none: on {} categories without a sport word ({} hold 80 % of {total} row-categories), {unlisted} on a channel with no listed category; largest {:?}",
        counts.len(),
        most,
        &counts[..counts.len().min(10)]
    );
    let listed: HashSet<&str> = cats
        .values()
        .flatten()
        .filter_map(|n| n.as_deref())
        .collect();
    println!(
        "shown live categories with channels: {}, {} with a sport word",
        listed.len(),
        listed.iter().filter(|n| sporty(n)).count()
    );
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

/// Ticket 14: hub rows whose best channel is an event channel's run with
/// a title kick-off, and what recording its last slot, as `R` does,
/// loses of the match (the kick-off and 2 h after), with the default
/// padding of 2 min before and 5 after.
fn slot_recordings(hub: &[store::FixtureRow], runs: &[Run]) {
    let bucket = |m: i64| match m {
        ..=0 => "0",
        1..=15 => "1-15",
        16..=30 => "16-30",
        31..=60 => "31-60",
        61..=119 => "61-119",
        _ => "120+",
    };
    let (mut titled, mut off_start) = (0, 0);
    let (mut late, mut early, mut lost) = (BTreeMap::new(), BTreeMap::new(), BTreeMap::new());
    let mut places = BTreeMap::new();
    for row in hub {
        let b = &row.best;
        let Some(run) = runs.iter().find(|r| {
            r.guide == b.guide_id && r.fixture == row.key && r.slots.iter().any(|s| s.0 == b.slot)
        }) else {
            continue;
        };
        let Some(k) = run.kickoff else { continue };
        let Some(&(start, stop)) = run.slots.iter().find(|s| s.0 == b.slot) else {
            continue;
        };
        titled += 1;
        if start != k {
            off_start += 1;
        }
        *places.entry(place(k, run)).or_insert(0) += 1;
        let starts_late = ((start - 120) - k).clamp(0, 7200) / 60;
        let ends_early = ((k + 7200) - (stop + 300)).clamp(0, 7200) / 60;
        *late.entry(bucket(starts_late)).or_insert(0) += 1;
        *early.entry(bucket(ends_early)).or_insert(0) += 1;
        *lost
            .entry(bucket((starts_late + ends_early).min(120)))
            .or_insert(0) += 1;
    }
    println!(
        "slot recordings (ticket 14): {} hub rows, {titled} with the best channel a run with a title kick-off",
        hub.len()
    );
    if titled == 0 {
        return;
    }
    println!("  kick-off not the slot's start: {off_start}; kick-off against the run: {places:?}");
    println!("  minutes of the match a padded slot recording misses at the start: {late:?}");
    println!("  at the end: {early:?}");
    println!("  in all: {lost:?}");
}
