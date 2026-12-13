//! `--probe-followed <path>` (`devtools` only, sports hub ticket 15): how
//! the competitions the user follows would match the guide if the hub
//! took their events from a schedule source. The list is a JSON file a
//! script fetched outside the app, `--probe-fixtures-list`'s format with
//! sessions added: `{"events": [{"sport", "league", "start", "sides":
//! [[names], [names]]} | {"sport", "league", "start", "session"}]}`,
//! `start` in UTC. Matches (football, NFL, NBA): listed events with an
//! airing and where their airings fall; the hub's rows in those
//! competitions that match no listed event. Sessions (F1, darts,
//! snooker): guide programmes with the sport's words, by title shape and
//! words, and for a listed sport where they fall against its sessions.
//! Counts and shapes only: no titles, team, channel or provider names.

use super::fixtures_list::{GENERIC, Side, candidates, pct, side_level, utc, words};
use super::runs::mask;
use crate::config::{Provider, Source};
use crate::import::unix_now;
use crate::store;
use serde::Deserialize;
use std::collections::{BTreeMap, HashMap, HashSet};

const HOUR: i64 = 3600;
const DAY: i64 = 86_400;
/// The hub's window ahead (SPEC 8.2).
const AHEAD: i64 = 48 * HOUR;
/// How far back listed events are read: ticket 16's fetch.
const BACK: i64 = 10 * DAY;
/// An airing from this long before a listed start (the build-up)...
const BEFORE: i64 = 2 * HOUR;
/// ...to this long after it is the event; later is a rerun.
const AFTER: i64 = 3 * HOUR;

#[derive(Deserialize)]
struct List {
    events: Vec<Event>,
}

#[derive(Deserialize)]
struct Event {
    sport: String,
    league: String,
    start: String,
    #[serde(default)]
    sides: Vec<Vec<String>>,
    session: Option<String>,
}

struct Match {
    comp: &'static str,
    start: i64,
    sides: [Side; 2],
}

struct Session {
    sport: &'static str,
    kind: &'static str,
    start: i64,
}

/// Words that put a hub row in a followed competition when no listed
/// event matches it, by competition. No provider data.
const FOLLOWED: [(&str, &[&str]); 3] = [
    ("nfl", &["nfl"]),
    ("nba", &["nba"]),
    (
        "football",
        &[
            "premier league",
            "epl",
            "la liga",
            "laliga",
            "serie a",
            "bundesliga",
            "ligue 1",
            "super lig",
            "superlig",
            "champions league",
            "europa league",
            "conference league",
            "uefa",
            "fa cup",
            "carabao",
            "efl cup",
            "league cup",
            "copa del rey",
            "coppa italia",
            "dfb pokal",
            "coupe de france",
            "turkiye kupasi",
            "turkish cup",
            "nations league",
            "world cup",
            "euro 2028",
            "friendly",
        ],
    ),
];

/// A session sport's words in a title, first match wins.
const SESSION_SPORTS: [(&str, &[&str]); 3] = [
    ("darts", &["darts", "pdc"]),
    ("snooker", &["snooker", "wst"]),
    ("f1", &["f1", "formula 1", "formula one"]),
];

/// What a session programme's title says about it, by words.
const FLAGS: [(&str, &[&str]); 5] = [
    ("live", &["live"]),
    (
        "replay",
        &["replay", "repeat", "rerun", "encore", "classic", "rewind"],
    ),
    ("highlights", &["highlights"]),
    (
        "build-up",
        &["preview", "build up", "countdown", "pre race", "warm up"],
    ),
    (
        "review",
        &["review", "reaction", "debrief", "analysis", "post race"],
    ),
];

/// A channel with this many of a sport's programmes in the span airs it.
const OFTEN: usize = 5;

pub fn run(providers: &[Provider], path: &str) -> Result<(), String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("{path}: {e}"))?;
    let list: List = serde_json::from_str(&text).map_err(|e| format!("{path}: {e}"))?;
    let side = |n: &Vec<String>| -> Side {
        n.iter()
            .map(|s| words(s))
            .filter(|w| !w.is_empty())
            .collect()
    };
    let (mut matches, mut sessions, mut bad) = (Vec::new(), Vec::new(), 0);
    for e in &list.events {
        let Some(start) = utc(&e.start) else {
            bad += 1;
            continue;
        };
        if let Some(s) = &e.session {
            sessions.push(Session {
                sport: match e.league.as_str() {
                    "f1" => "f1",
                    "darts" => "darts",
                    "snooker" => "snooker",
                    _ => "other",
                },
                kind: session_kind(s),
                start,
            });
            continue;
        }
        let [a, b] = e.sides.as_slice() else {
            bad += 1;
            continue;
        };
        let sides = [side(a), side(b)];
        if sides[0].is_empty() || sides[1].is_empty() {
            bad += 1;
            continue;
        }
        let comp = match (e.sport.as_str(), e.league.as_str()) {
            ("football", "nfl") => "nfl",
            ("basketball", "nba") => "nba",
            ("soccer", _) => "football",
            _ => "other",
        };
        matches.push(Match { comp, start, sides });
    }
    let now = unix_now();
    let mut index: HashMap<&str, Vec<usize>> = HashMap::new();
    for (i, m) in matches.iter().enumerate() {
        for w in m.sides.iter().flatten().flatten() {
            if !GENERIC.contains(&w.as_str()) {
                let v = index.entry(w.as_str()).or_default();
                if v.last() != Some(&i) {
                    v.push(i);
                }
            }
        }
    }
    println!(
        "list: {} matches, {} sessions, {bad} left out (no time, or not two named sides)",
        matches.len(),
        sessions.len()
    );

    let db = store::open_reader(&crate::config::database_path()).map_err(|e| e.to_string())?;
    for (n, p) in (1..).zip(providers) {
        let source = match p.source {
            Source::Xtream => "xtream",
            Source::M3u => "m3u",
        };
        println!("\nprovider {n} ({source})");
        let slots = store::hub_slots(&db, &p.id, now - BACK - DAY, now + AHEAD)
            .map_err(|e| e.to_string())?;
        airings(&slots, &matches, &index, now);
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
        hub_rows(&rows, &matches, &index);
        let like: Vec<&str> = SESSION_SPORTS
            .iter()
            .flat_map(|(_, w)| w.iter().copied())
            .chain(["grand prix"])
            .collect();
        let progs = store::programmes_with_words(&db, &p.id, now - BACK - DAY, now + AHEAD, &like)
            .map_err(|e| e.to_string())?;
        session_programmes(&progs, &sessions, now);
    }
    Ok(())
}

/// The sides of a fixture key (ticket 09's teams, `@` left in), as words.
fn key_sides(key: &str) -> Option<(Vec<String>, Vec<String>)> {
    let (a, b) = key.split_once(" v ").or_else(|| key.split_once(" @ "))?;
    let (a, b) = (words(a), words(b));
    (!a.is_empty() && !b.is_empty()).then_some((a, b))
}

/// The listed match both sides name, best level first (2 exact, 1
/// loose), then the nearest start to `at`.
fn best(
    a: &[String],
    b: &[String],
    at: i64,
    matches: &[Match],
    index: &HashMap<&str, Vec<usize>>,
) -> Option<(u8, usize)> {
    let ca = candidates(a, index);
    let cb = candidates(b, index);
    let mut best: Option<(u8, i64, usize)> = None;
    for &i in ca.intersection(&cb) {
        let m = &matches[i];
        let level = (side_level(a, &m.sides[0]).min(side_level(b, &m.sides[1])))
            .max(side_level(a, &m.sides[1]).min(side_level(b, &m.sides[0])));
        if level == 0 {
            continue;
        }
        let gap = (at - m.start).abs();
        if best.is_none_or(|(bl, bg, _)| (level, -gap) > (bl, -bg)) {
            best = Some((level, gap, i));
        }
    }
    best.map(|(l, _, i)| (l, i))
}

/// An airing's offset from its event's start: 0 at it (2 h before to 3 h
/// after), 1 later (a rerun), 2 earlier (the times disagree).
fn bucket(d: i64) -> usize {
    match d {
        d if d < -BEFORE => 2,
        d if d <= AFTER => 0,
        _ => 1,
    }
}

/// Listed matches from 10 days back to 48 h ahead, and the fixture
/// airings the guide has for them on shown channels.
fn airings(
    slots: &[store::HubSlot],
    matches: &[Match],
    index: &HashMap<&str, Vec<usize>>,
    now: i64,
) {
    // One airing per channel, fixture and kick-off: an event channel's
    // run repeats one in every slot.
    let mut seen = HashSet::new();
    // Listed match -> airings by bucket.
    let mut per: HashMap<usize, [usize; 3]> = HashMap::new();
    let mut loose = 0;
    for (guide, fixture, _, _, _, kickoff, _) in slots {
        if !seen.insert((guide.as_str(), fixture.as_str(), *kickoff)) {
            continue;
        }
        let Some((a, b)) = key_sides(fixture) else {
            continue;
        };
        let Some((level, i)) = best(&a, &b, *kickoff, matches, index) else {
            continue;
        };
        loose += usize::from(level == 1);
        per.entry(i).or_default()[bucket(kickoff - matches[i].start)] += 1;
    }
    // By competition and whether played: events; with an airing at the
    // start; with only later ones; with none at all; airings at, later,
    // earlier.
    let mut tally: BTreeMap<(&str, &str), [usize; 7]> = BTreeMap::new();
    for (i, m) in matches.iter().enumerate() {
        if m.start < now - BACK || m.start >= now + AHEAD {
            continue;
        }
        let when = match now - m.start {
            d if d > 3 * DAY => "played 3+ days ago",
            d if d > AFTER => "played to 3 days ago",
            _ => "live or ahead",
        };
        let t = tally.entry((m.comp, when)).or_default();
        t[0] += 1;
        let b = per.get(&i).copied().unwrap_or_default();
        if b[0] > 0 {
            t[1] += 1;
        } else if b[1] > 0 {
            t[2] += 1;
        } else {
            t[3] += 1;
        }
        t[4] += b[0];
        t[5] += b[1];
        t[6] += b[2];
    }
    // Days back the stored guide's fixture airings reach, at the 10th
    // percentile and the median of channels: played events before that
    // cannot have an airing.
    let mut first: HashMap<&str, i64> = HashMap::new();
    for (guide, _, start, ..) in slots {
        let f = first.entry(guide.as_str()).or_insert(*start);
        *f = (*f).min(*start);
    }
    let mut back: Vec<i64> = first.values().map(|s| (now - s) / HOUR).collect();
    back.sort_unstable();
    if !back.is_empty() {
        println!(
            "  fixture airings reach back {} h at most, {} h or more on 10 % of {} channels, {} h on half",
            back[back.len() - 1],
            back[back.len() * 9 / 10],
            back.len(),
            back[back.len() / 2]
        );
    }
    println!(
        "  listed matches: events, with an airing at the start (2 h before to 3 h after), only later ones, none at or after it; airings at, later (reruns), earlier ({loose} airings matched loosely)"
    );
    for ((comp, when), t) in &tally {
        println!(
            "    {comp:<9} {when:<21} {:>4} {:>4} {:>4} {:>4}   {:>4} {:>4} {:>4}  with an airing at the start {}",
            t[0],
            t[1],
            t[2],
            t[3],
            t[4],
            t[5],
            t[6],
            pct(t[1], t[0])
        );
    }
}

/// The hub's rows today (live and 48 h) against the followed list: a
/// listed match at its start, a rerun of one, a followed team but not a
/// listed match, a followed competition by words only, or not followed.
fn hub_rows(rows: &[store::FixtureRow], matches: &[Match], index: &HashMap<&str, Vec<usize>>) {
    let mut tally: BTreeMap<&str, [usize; 7]> = BTreeMap::new();
    for r in rows {
        let text = format!("{} {}", r.title, r.competition.as_deref().unwrap_or(""));
        let by_words = followed_by_words(&text);
        let Some((a, b)) = key_sides(&r.key) else {
            if let Some(comp) = by_words {
                tally.entry(comp).or_default()[5] += 1;
            } else {
                tally.entry("not followed").or_default()[6] += 1;
            }
            continue;
        };
        if let Some((_, i)) = best(&a, &b, r.start, matches, index) {
            let slot = bucket(r.start - matches[i].start);
            tally.entry(matches[i].comp).or_default()[slot] += 1;
            continue;
        }
        // Listed matches naming one side exactly: the team is followed. One
        // at the row's time means the other side's spelling missed it.
        let team: Vec<usize> = candidates(&a, index)
            .into_iter()
            .chain(candidates(&b, index))
            .filter(|&i| {
                matches[i]
                    .sides
                    .iter()
                    .any(|s| side_level(&a, s) == 2 || side_level(&b, s) == 2)
            })
            .collect();
        let at_time = team
            .iter()
            .find(|&&i| bucket(r.start - matches[i].start) == 0);
        if let Some(&i) = at_time {
            tally.entry(matches[i].comp).or_default()[3] += 1;
        } else if let Some(&i) = team.first() {
            tally.entry(matches[i].comp).or_default()[4] += 1;
        } else if let Some(comp) = by_words {
            tally.entry(comp).or_default()[5] += 1;
        } else {
            tally.entry("not followed").or_default()[6] += 1;
        }
    }
    println!(
        "  hub rows ({}): a listed match at its start, later (rerun), earlier; a followed team listed at this time (a spelling missed), not at it; followed words only; not followed",
        rows.len()
    );
    for (comp, t) in &tally {
        println!("    {comp:<12} {t:?}");
    }
}

/// A title's [`words`] joined, with a space at each end for [`has_word`].
fn padded(title: &str) -> String {
    format!(" {} ", words(title).join(" "))
}

/// Whether `padded` holds `w` as whole words.
fn has_word(padded: &str, w: &str) -> bool {
    padded.contains(&format!(" {w} "))
}

fn followed_by_words(text: &str) -> Option<&'static str> {
    let padded = padded(text);
    let has = |w: &&str| has_word(&padded, w);
    // `Premier League` and `World Cup` are darts events too.
    if SESSION_SPORTS.iter().any(|(_, ws)| ws.iter().any(has)) {
        return None;
    }
    FOLLOWED
        .iter()
        .find(|(_, ws)| ws.iter().any(has))
        .map(|(c, _)| *c)
}

fn session_sport(title: &str) -> Option<&'static str> {
    let padded = padded(title);
    SESSION_SPORTS
        .iter()
        .find(|(_, ws)| ws.iter().any(|w| has_word(&padded, w)))
        .map(|(s, _)| *s)
}

fn flags(title: &str) -> Vec<&'static str> {
    let padded = padded(title);
    let mut out: Vec<&str> = FLAGS
        .iter()
        .filter(|(_, ws)| ws.iter().any(|w| has_word(&padded, w)))
        .map(|(f, _)| *f)
        .collect();
    if title.contains("(R)") {
        out.push("(R)");
    }
    out
}

fn session_kind(s: &str) -> &'static str {
    match s {
        "Race" => "race",
        "Qualifying" | "Sprint Qualifying" => "qualifying",
        "Sprint" => "sprint",
        _ => "practice",
    }
}

/// Programmes with a session sport's words: by sport, how many and on how
/// many channels, their words and shapes, the UTC hour they start; for a
/// sport with listed sessions, where they fall against those.
fn session_programmes(progs: &[(String, i64, i64, String)], sessions: &[Session], now: i64) {
    let mut grand_prix_only = 0;
    let mut by_sport: BTreeMap<&str, Vec<&(String, i64, i64, String)>> = BTreeMap::new();
    for p in progs {
        match session_sport(&p.3) {
            Some(s) => by_sport.entry(s).or_default().push(p),
            None => {
                grand_prix_only += usize::from(has_word(&padded(&p.3), "grand prix"));
            }
        }
    }
    println!(
        "  session sports' programmes, 11 days back to 48 h ahead ({grand_prix_only} more say only `grand prix`):"
    );
    for (sport, ps) in &by_sport {
        let mut per_channel: HashMap<&str, usize> = HashMap::new();
        for p in ps {
            *per_channel.entry(p.0.as_str()).or_default() += 1;
        }
        let often = ps
            .iter()
            .filter(|p| per_channel[p.0.as_str()] >= OFTEN)
            .count();
        let ahead = ps.iter().filter(|p| p.1 >= now).count();
        println!(
            "    {sport}: {} programmes ({ahead} ahead) on {} channels, {often} on channels with {OFTEN}+",
            ps.len(),
            per_channel.len()
        );
        let mut flagged: BTreeMap<String, usize> = BTreeMap::new();
        let mut hours: BTreeMap<String, [usize; 24]> = BTreeMap::new();
        for p in ps {
            let f = flags(&p.3);
            let f = if f.is_empty() {
                "no flag".to_owned()
            } else {
                f.join("+")
            };
            *flagged.entry(f.clone()).or_default() += 1;
            let class = if f.starts_with("live") {
                "live"
            } else {
                "other"
            };
            hours.entry(class.into()).or_default()[(p.1.rem_euclid(DAY) / HOUR) as usize] += 1;
        }
        println!("      words: {flagged:?}");
        for (class, h) in &hours {
            println!("      start hour UTC, {class}: {h:?}");
        }
        let mut shapes: HashMap<String, usize> = HashMap::new();
        for p in ps {
            *shapes.entry(mask(&p.3)).or_default() += 1;
        }
        let mut shapes: Vec<_> = shapes.into_iter().collect();
        shapes.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
        let top: Vec<String> = shapes
            .iter()
            .take(8)
            .map(|(s, n)| format!("{n} {s:?}"))
            .collect();
        println!(
            "      title shapes ({} kinds): {}",
            shapes.len(),
            top.join(", ")
        );
        let listed: Vec<&Session> = sessions.iter().filter(|s| s.sport == *sport).collect();
        if listed.is_empty() {
            continue;
        }
        sessions_against(ps, &listed, &per_channel);
    }
}

/// Each programme against its nearest listed session: how far from the
/// start, live or not; per kind of session, how many the guide's span
/// holds and how many have a programme at the start.
fn sessions_against(
    ps: &[&(String, i64, i64, String)],
    listed: &[&Session],
    per_channel: &HashMap<&str, usize>,
) {
    let (first, last) = (
        ps.iter().map(|p| p.1).min().unwrap_or(0),
        ps.iter().map(|p| p.1).max().unwrap_or(0),
    );
    // Offsets: earlier than 2 h before, 2 h to 30 min before, at (30 min
    // before to 15 min after), to 3 h after, later.
    let mut at: BTreeMap<&str, [usize; 5]> = BTreeMap::new();
    let mut hit: HashMap<usize, (bool, bool)> = HashMap::new();
    for p in ps {
        let Some((i, s)) = listed
            .iter()
            .enumerate()
            .min_by_key(|(_, s)| (p.1 - s.start).abs())
        else {
            continue;
        };
        let d = p.1 - s.start;
        let slot = match d {
            d if d < -2 * HOUR => 0,
            d if d < -30 * 60 => 1,
            d if d <= 15 * 60 => 2,
            d if d <= AFTER => 3,
            _ => 4,
        };
        let live = flags(&p.3).contains(&"live");
        let class = match (live, per_channel[p.0.as_str()] >= OFTEN) {
            (true, _) => "live",
            (false, true) => "not live, channel airs it",
            (false, false) => "not live, other channel",
        };
        at.entry(class).or_default()[slot] += 1;
        if slot == 2 {
            let h = hit.entry(i).or_default();
            h.0 = true;
            h.1 |= live;
        }
    }
    println!(
        "      against the nearest listed session (earlier, 2 h to 30 min before, at it (30 min before to 15 after), to 3 h after, later):"
    );
    for (class, a) in &at {
        println!("        {class:<26} {a:?}");
    }
    let mut kinds: BTreeMap<&str, [usize; 3]> = BTreeMap::new();
    for (i, s) in listed.iter().enumerate() {
        if s.start < first || s.start > last {
            continue;
        }
        let k = kinds.entry(s.kind).or_default();
        k[0] += 1;
        if let Some(h) = hit.get(&i) {
            k[1] += 1;
            k[2] += usize::from(h.1);
        }
    }
    println!(
        "      listed sessions within the guide's span: (sessions, with a programme at the start, one of them live) {kinds:?}"
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rows_are_followed_by_words_not_darts() {
        assert_eq!(followed_by_words("Premier League: A v B"), Some("football"));
        assert_eq!(followed_by_words("Premier League Darts: A v B"), None);
        assert_eq!(followed_by_words("NBA: A @ B"), Some("nba"));
        assert_eq!(followed_by_words("Coastal Cup: A v B"), None);
    }

    #[test]
    fn programmes_get_a_sport_and_flags() {
        assert_eq!(session_sport("Live F1: Qualifying"), Some("f1"));
        assert_eq!(session_sport("World Snooker Live"), Some("snooker"));
        assert_eq!(session_sport("Grand Prix Horse Racing"), None);
        assert_eq!(flags("Live PDC Darts"), vec!["live"]);
        assert_eq!(flags("Darts Highlights (R)"), vec!["highlights", "(R)"]);
    }

    #[test]
    fn airings_bucket_by_offset() {
        assert_eq!(bucket(-3 * HOUR), 2);
        assert_eq!(bucket(-HOUR), 0);
        assert_eq!(bucket(2 * HOUR), 0);
        assert_eq!(bucket(5 * HOUR), 1);
    }
}
