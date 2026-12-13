//! `--probe-fixtures-list <path>` (`devtools` only, sports hub ticket 11):
//! how many of the hub's rows an outside list of fixtures has, by kind of
//! competition, and where each matched airing falls against the list's
//! kick-off. The list is a JSON file a script fetched outside the app:
//! `{"events": [{"sport", "league", "start", "sides": [[names], [names]]}]}`,
//! `start` in UTC (`2026-12-08T20:00Z`). Counts only: no titles, team,
//! channel or provider names.

use crate::config::{Provider, Source};
use crate::fixture;
use crate::import::unix_now;
use crate::store;
use serde::Deserialize;
use std::collections::{BTreeMap, HashMap, HashSet};
use unicode_normalization::UnicodeNormalization;

/// The hub's window ahead (SPEC 8.2).
const AHEAD: i64 = 48 * 3600;
/// An airing this close to the list's kick-off is the match itself.
const ON_TIME: i64 = 15 * 60;
/// A match is over by then, so an airing starting later is a rerun.
const DURING: i64 = 3 * 3600;
const DAY: i64 = 86_400;
/// An airing starting up to this much before the kick-off opens with
/// the build-up; earlier, the times disagree (a zone, a typo).
const BUILD_UP: i64 = 2 * 3600;

#[derive(Deserialize)]
struct List {
    events: Vec<Event>,
}

#[derive(Deserialize)]
struct Event {
    sport: String,
    league: String,
    start: String,
    sides: Vec<Vec<String>>,
}

/// One side of a listed match: each name it goes by, as words.
pub(super) type Side = Vec<Vec<String>>;

struct Listed {
    kind: &'static str,
    start: i64,
    sides: [Side; 2],
}

/// Words that name no team on their own.
pub(super) const GENERIC: [&str; 23] = [
    "ac",
    "cd",
    "ca",
    "club",
    "de",
    "and",
    "of",
    "united",
    "city",
    "town",
    "state",
    "real",
    "sporting",
    "athletic",
    "athletico",
    "county",
    "rovers",
    "women",
    "womens",
    "men",
    "mens",
    "university",
    "st",
];

/// Kinds of competition, first match wins, by words in the row's title
/// and competition. League and sport words, no provider data.
const KINDS: [(&str, &[&str]); 9] = [
    (
        "youth",
        &[
            "u17", "u18", "u19", "u20", "u21", "u23", "youth", "academy", "juniors", "reserves",
        ],
    ),
    ("high school", &["high school", "hs", "varsity", "prep"]),
    (
        "college",
        &["ncaa", "ncaaf", "ncaab", "college", "cfb", "cbb"],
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
        ],
    ),
    (
        "cricket",
        &[
            "cricket",
            "t20",
            "odi",
            "ipl",
            "bbl",
            "big bash",
            "test match",
            "sa20",
            "ilt20",
            "psl",
            "cpl",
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
            "premiership rugby",
        ],
    ),
    (
        "us leagues",
        &["nfl", "nba", "wnba", "mlb", "nhl", "mls", "ahl", "g league"],
    ),
    (
        "big football",
        &[
            "premier league",
            "epl",
            "la liga",
            "laliga",
            "serie a",
            "bundesliga",
            "ligue 1",
            "champions league",
            "europa league",
            "conference league",
            "fa cup",
            "carabao",
            "efl cup",
            "copa del rey",
            "coppa italia",
            "dfb",
            "eredivisie",
            "primeira",
            "uefa",
            "world cup",
            "nations league",
        ],
    ),
    (
        "other football",
        &[
            "football",
            "soccer",
            "league one",
            "league two",
            "championship",
            "national league",
            "liga",
            "serie b",
            "ligue 2",
            "2 bundesliga",
            "copa",
            "cup",
        ],
    ),
];

pub fn run(providers: &[Provider], path: &str) -> Result<(), String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("{path}: {e}"))?;
    let list: List = serde_json::from_str(&text).map_err(|e| format!("{path}: {e}"))?;
    let side = |n: &Vec<String>| -> Side {
        n.iter()
            .map(|s| words(s))
            .filter(|w| !w.is_empty())
            .collect()
    };
    let listed: Vec<Listed> = list
        .events
        .iter()
        .filter_map(|e| {
            let [a, b] = e.sides.as_slice() else {
                return None;
            };
            let sides = [side(a), side(b)];
            (!sides[0].is_empty() && !sides[1].is_empty()).then_some(Listed {
                kind: list_kind(&e.sport, &e.league),
                start: utc(&e.start)?,
                sides,
            })
        })
        .collect();
    let bad = list.events.len() - listed.len();
    let now = unix_now();
    let mut by_sport: BTreeMap<&str, usize> = BTreeMap::new();
    for l in &listed {
        *by_sport.entry(l.kind).or_default() += 1;
    }
    println!(
        "list: {} events ({bad} left out: not two named sides, or no time), {} start in the hub's window; by kind {by_sport:?}",
        list.events.len(),
        listed
            .iter()
            .filter(|l| l.start > now - DURING && l.start < now + AHEAD)
            .count()
    );
    // Word to listed events, as a matcher after each import would keep.
    let t = std::time::Instant::now();
    let mut index: HashMap<&str, Vec<usize>> = HashMap::new();
    for (i, l) in listed.iter().enumerate() {
        for w in l.sides.iter().flatten().flatten() {
            if !GENERIC.contains(&w.as_str()) {
                let v = index.entry(w.as_str()).or_default();
                if v.last() != Some(&i) {
                    v.push(i);
                }
            }
        }
    }
    let indexed = t.elapsed();

    let db = store::open_reader(&crate::config::database_path()).map_err(|e| e.to_string())?;
    for (n, p) in (1..).zip(providers) {
        let source = match p.source {
            Source::Xtream => "xtream",
            Source::M3u => "m3u",
        };
        let mut rows = Vec::new();
        let mut after: Option<(i64, String)> = None;
        loop {
            let page = store::fixtures(
                &db,
                &p.id,
                now,
                now + AHEAD,
                after.as_ref().map(|(s, k)| (*s, k.as_str())),
                0,
                500,
            )
            .map_err(|e| e.to_string())?;
            let Some(last) = page.last() else { break };
            after = Some((last.start, last.key.clone()));
            rows.extend(page);
        }
        println!("\nprovider {n} ({source}): {} hub rows", rows.len());
        report(&rows, &listed, &index, now, indexed);
    }
    Ok(())
}

#[derive(Default)]
struct Tally {
    rows: usize,
    exact: usize,
    loose: usize,
    team_known: usize,
}

fn report(
    rows: &[store::FixtureRow],
    listed: &[Listed],
    index: &HashMap<&str, Vec<usize>>,
    now: i64,
    indexed: std::time::Duration,
) {
    let t = std::time::Instant::now();
    let mut kinds: BTreeMap<&str, Tally> = BTreeMap::new();
    // Title kick-off or not -> [at kick-off, during, to a day after,
    // later, to 2 h before, earlier].
    let mut when: BTreeMap<&str, [usize; 6]> = BTreeMap::new();
    let mut found: HashSet<usize> = HashSet::new();
    let mut empty = 0;
    for r in rows {
        // A key that is not two teams is the folded title (ticket 09),
        // `@` left in.
        let sides = r.key.split_once(" v ").or_else(|| r.key.split_once(" @ "));
        let (a, b) = sides.map(|(a, b)| (words(a), words(b))).unwrap_or_default();
        if a.is_empty() || b.is_empty() {
            empty += 1;
            kinds.entry("no teams").or_default().rows += 1;
            continue;
        }
        let ca = candidates(&a, index);
        let cb = candidates(&b, index);
        // The best event for both sides: 2 exact, 1 loose, the nearest
        // kick-off among equals.
        let mut best: Option<(u8, i64, usize)> = None;
        for &i in ca.intersection(&cb) {
            let l = &listed[i];
            let level = (side_level(&a, &l.sides[0]).min(side_level(&b, &l.sides[1])))
                .max(side_level(&a, &l.sides[1]).min(side_level(&b, &l.sides[0])));
            if level == 0 {
                continue;
            }
            let gap = (r.start - l.start).abs();
            if best.is_none_or(|(bl, bg, _)| (level, -gap) > (bl, -bg)) {
                best = Some((level, gap, i));
            }
        }
        // Else an event naming one side exactly: the team is listed, this match
        // is not (out of the list's days, or a pairing it does not have).
        let known = || {
            ca.iter()
                .map(|&i| (&a, i))
                .chain(cb.iter().map(|&i| (&b, i)))
                .find(|(side, i)| listed[*i].sides.iter().any(|s| side_level(side, s) == 2))
                .map(|(_, i)| i)
        };
        let listed_kind = best
            .map(|(_, _, i)| i)
            .or_else(known)
            .map(|i| listed[i].kind);
        let text = format!("{} {}", r.title, r.competition.as_deref().unwrap_or(""));
        let kind = listed_kind.unwrap_or_else(|| row_kind(&text));
        let k = kinds.entry(kind).or_default();
        k.rows += 1;
        let Some((level, _, i)) = best else {
            k.team_known += usize::from(listed_kind.is_some());
            continue;
        };
        if level == 2 {
            k.exact += 1;
        } else {
            k.loose += 1;
        }
        found.insert(i);
        let d = r.start - listed[i].start;
        let slot = match d {
            _ if d.abs() <= ON_TIME => 0,
            d if d < -BUILD_UP => 5,
            d if d < 0 => 4,
            d if d <= DURING => 1,
            d if d <= DAY => 2,
            _ => 3,
        };
        let titled = fixture::kickoff(&r.title, r.start).is_some();
        let class = match (titled, level) {
            (true, 2) => "title kick-off, exact",
            (true, _) => "title kick-off, loose",
            (false, 2) => "no title kick-off, exact",
            (false, _) => "no title kick-off, loose",
        };
        when.entry(class).or_default()[slot] += 1;
    }
    let ms = t.elapsed().as_secs_f64() * 1000.0;
    let total: usize = kinds.values().map(|k| k.rows).sum();
    let (exact, loose): (usize, usize) = kinds
        .values()
        .fold((0, 0), |(e, l), k| (e + k.exact, l + k.loose));
    println!(
        "  matched {exact} exact + {loose} loose of {total} ({}), {empty} without two teams",
        pct(exact + loose, total)
    );
    println!(
        "  by kind (the list's when it names a side, else title and competition words): rows, exact, loose, a side listed but not this match, none"
    );
    for (kind, k) in &kinds {
        let none = k.rows - k.exact - k.loose - k.team_known;
        println!(
            "    {kind:<15} {:>5} {:>5} {:>5} {:>5} {:>5}  matched {}",
            k.rows,
            k.exact,
            k.loose,
            k.team_known,
            none,
            pct(k.exact + k.loose, k.rows)
        );
    }
    println!(
        "  matched airings against the list's kick-off: at it (15 min), during (to 3 h after), 3 to 24 h after, later, 15 min to 2 h before, earlier"
    );
    for (class, w) in &when {
        println!("    {class:<26} {:?}", w);
    }
    let mut in_hub: BTreeMap<&str, (usize, usize)> = BTreeMap::new();
    for (i, l) in listed.iter().enumerate() {
        if l.start > now - DURING && l.start < now + AHEAD {
            let e = in_hub.entry(l.kind).or_default();
            e.0 += 1;
            e.1 += usize::from(found.contains(&i));
        }
    }
    println!("  list events in the window, (all, in the hub) by kind: {in_hub:?}");
    println!(
        "  matching took {ms:.1} ms, the list's index {:.1} ms",
        indexed.as_secs_f64() * 1000.0
    );
}

/// Listed events sharing a team word with one side.
pub(super) fn candidates(side: &[String], index: &HashMap<&str, Vec<usize>>) -> HashSet<usize> {
    side.iter()
        .filter(|w| !GENERIC.contains(&w.as_str()))
        .filter_map(|w| index.get(w.as_str()))
        .flatten()
        .copied()
        .collect()
}

/// 2 when the guide's side is one of the listed side's names, 1 when the
/// words of one hold the other's and they share a word that is not
/// generic, 0 otherwise.
pub(super) fn side_level(guide: &[String], listed: &Side) -> u8 {
    let mut level = 0;
    for name in listed {
        if guide == name.as_slice() {
            return 2;
        }
        let has = |a: &[String], b: &[String]| a.iter().all(|w| b.contains(w));
        let shared = guide
            .iter()
            .any(|w| w.len() >= 3 && !GENERIC.contains(&w.as_str()) && name.contains(w));
        // A women's side is not the club's men's side.
        let women = |a: &[String]| {
            a.iter()
                .any(|w| matches!(w.as_str(), "women" | "womens" | "w"))
        };
        if shared && women(guide) == women(name) && (has(guide, name) || has(name, guide)) {
            level = 1;
        }
    }
    level
}

/// Lowercase words, accents and punctuation off, club tags dropped.
pub(super) fn words(s: &str) -> Vec<String> {
    let folded: String = s
        .nfd()
        .filter(|c| !unicode_normalization::char::is_combining_mark(*c))
        .map(|c| if c.is_alphanumeric() { c } else { ' ' })
        .collect::<String>()
        .to_lowercase();
    folded
        .split_whitespace()
        .filter(|w| !matches!(*w, "fc" | "sc" | "afc" | "cf" | "fk" | "sk" | "the"))
        .map(str::to_owned)
        .collect()
}

fn row_kind(text: &str) -> &'static str {
    let w = words(text).join(" ");
    let padded = format!(" {w} ");
    for (kind, list) in KINDS {
        if list.iter().any(|k| padded.contains(&format!(" {k} "))) {
            return kind;
        }
    }
    "unknown"
}

fn list_kind(sport: &str, league: &str) -> &'static str {
    const BIG: [&str; 14] = [
        "eng.1",
        "esp.1",
        "ita.1",
        "ger.1",
        "fra.1",
        "uefa.champions",
        "uefa.europa",
        "uefa.europa.conf",
        "eng.fa",
        "eng.league_cup",
        "esp.copa_del_rey",
        "ita.coppa_italia",
        "ger.dfb_pokal",
        "ned.1",
    ];
    let youth = league
        .split(['.', '-', '_'])
        .any(|w| w.len() == 3 && w.starts_with('u') && w[1..].bytes().all(|c| c.is_ascii_digit()));
    match sport {
        _ if league.contains("college") || league.contains("ncaa") => "college",
        "soccer" if BIG.contains(&league) => "big football",
        "soccer" if youth => "youth",
        "soccer" => "other football",
        "football" if league == "nfl" => "us leagues",
        "basketball" if matches!(league, "nba" | "wnba") => "us leagues",
        "baseball" if league == "mlb" => "us leagues",
        "hockey" if league == "nhl" => "us leagues",
        "rugby" | "rugby-league" => "rugby",
        "mma" => "combat",
        "cricket" => "cricket",
        _ => "other sport",
    }
}

/// `2026-12-08T20:00Z` or `2026-12-08T20:00:00Z` as Unix time; the
/// zone is taken as UTC, as the list's format says.
pub(super) fn utc(s: &str) -> Option<i64> {
    let n = |r: std::ops::Range<usize>| s.get(r)?.parse::<i64>().ok();
    let days = crate::import::days_from_civil(n(0..4)?, n(5..7)?, n(8..10)?);
    Some(days * 86_400 + n(11..13)? * 3600 + n(14..16)? * 60)
}

pub(super) fn pct(n: usize, of: usize) -> String {
    if of == 0 {
        return "0 %".into();
    }
    format!("{:.0} %", n as f64 * 100.0 / of as f64)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn utc_reads_iso_times() {
        assert_eq!(utc("1970-01-01T00:00Z"), Some(0));
        assert_eq!(utc("2026-12-08T20:00Z"), Some(1_796_760_000));
    }

    #[test]
    fn sides_match_exactly_or_loosely() {
        let side: Side = vec![words("Northwind Rovers FC"), words("NWR")];
        assert_eq!(side_level(&words("northwind rovers"), &side), 2);
        assert_eq!(side_level(&words("northwind"), &side), 1);
        assert_eq!(side_level(&words("rovers"), &side), 0);
        assert_eq!(side_level(&words("eastmere rovers"), &side), 0);
        let women: Side = vec![words("Northwind Rovers Women")];
        assert_eq!(side_level(&words("northwind rovers"), &women), 0);
        assert_eq!(side_level(&words("northwind women"), &women), 1);
    }

    #[test]
    fn rows_get_a_kind_by_words() {
        assert_eq!(row_kind("Coastal Cup U21: A v B"), "youth");
        assert_eq!(row_kind("NFL: A @ B"), "us leagues");
        assert_eq!(row_kind("A v B"), "unknown");
        assert_eq!(list_kind("soccer", "eng.u18"), "youth");
        assert_eq!(list_kind("soccer", "usa.ncaa.m.1"), "college");
    }
}
