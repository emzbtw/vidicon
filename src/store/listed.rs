//! Listed events for followed competitions (sports hub ticket 16): what
//! the schedule fetch stores, how each provider's guide is matched to it,
//! and the hub's rows.

use super::{
    FixtureChannel, FixtureRow, FixtureText, LONGEST_MATCH, MATCH_LENGTH, MATCH_STOP, NOT_HIDDEN,
    NOT_RULED, airing, drop_single_slot_kickoffs,
};
use crate::schedule::Listing;
use rusqlite::{Connection, OptionalExtension, params};
use std::collections::HashMap;

/// An airing from this long before a listed start (the build-up)...
pub const BEFORE: i64 = 2 * 3600;
/// ...to this long after it is the match (ticket 15); later is a rerun
/// or a delayed showing. Of the airings matched over a day with 3 h
/// here, 4 of about 1,340 started from 30 to 90 min after (ticket 21).
pub const AFTER: i64 = 30 * 60;

/// How long a listed match of each sport lasts from its listed start, a
/// usual length and a margin (ticket 21): its row ends then, whatever its
/// airings' ends. A sport not here takes [`MATCH_LENGTH`].
pub const SPORT_LENGTHS: [(&str, i64); 5] = [
    ("Football", 2 * 3600 + 15 * 60),
    ("Basketball", 2 * 3600 + 30 * 60),
    ("Ice Hockey", 2 * 3600 + 45 * 60),
    ("Baseball", 3 * 3600 + 15 * 60),
    ("American Football", 3 * 3600 + 30 * 60),
];

/// The length of a match of `sport`, an SQL expression, as
/// [`SPORT_LENGTHS`], case ignored: a sport stored as spelled before
/// sports hub ticket 26 (`Ice hockey`) keeps its length until the next
/// fetch pass rewrites it.
fn length_of(sport: &str) -> String {
    let whens: String = SPORT_LENGTHS
        .iter()
        .map(|(s, n)| format!(" WHEN '{}' THEN {n}", s.to_lowercase()))
        .collect();
    format!("CASE lower({sport}){whens} ELSE {MATCH_LENGTH} END")
}

/// A listed row's key: its competition and the source's event id.
const KEY: &str = "e.follow || char(9) || e.event_id";

/// Drops what is not in `follow` (competitions no longer followed) and
/// events that started before `before`, with their requests.
pub fn prune_listed(conn: &Connection, follow: &[String], before: i64) -> rusqlite::Result<()> {
    let tx = conn.unchecked_transaction()?;
    tx.execute_batch(
        "CREATE TEMP TABLE IF NOT EXISTS kept (follow TEXT PRIMARY KEY); DELETE FROM kept;",
    )?;
    for f in follow {
        tx.execute("INSERT OR IGNORE INTO kept VALUES (?1)", [f])?;
    }
    for table in [
        "listed_event",
        "listed_fetch",
        "followed",
        "listed_airing",
        "listed_programme",
    ] {
        tx.execute(
            &format!("DELETE FROM {table} WHERE follow NOT IN (SELECT follow FROM kept)"),
            [],
        )?;
    }
    tx.execute("DELETE FROM listed_event WHERE start < ?1", [before])?;
    // A request's events all before `before`: its row goes, so the day is
    // not kept as fetched forever.
    tx.execute(
        "DELETE FROM listed_fetch WHERE fetched < ?1
           AND NOT EXISTS (SELECT 1 FROM listed_event e WHERE e.request = listed_fetch.url)",
        [before],
    )?;
    tx.execute("DELETE FROM kept", [])?;
    tx.commit()
}

/// When `url` last answered, if it has.
pub fn listed_fetched(conn: &Connection, url: &str) -> rusqlite::Result<Option<i64>> {
    conn.prepare_cached("SELECT fetched FROM listed_fetch WHERE url = ?1")?
        .query_row([url], |r| r.get(0))
        .optional()
}

/// Stores what request `url` for competition `follow`, of `sport`, listed
/// at `at`, in place of what it listed before.
pub fn save_listing(
    conn: &Connection,
    follow: &str,
    sport: &str,
    url: &str,
    listing: &Listing,
    at: i64,
) -> rusqlite::Result<()> {
    let keys = |names: &[String]| {
        let mut keys: Vec<String> = names
            .iter()
            .filter_map(|n| crate::fixture::side_key(n))
            .collect();
        // Names folded alike anywhere in the list, not only side by side.
        let mut seen = std::collections::HashSet::new();
        keys.retain(|k| seen.insert(k.clone()));
        keys.join("\n")
    };
    let tx = conn.unchecked_transaction()?;
    tx.execute(
        "DELETE FROM listed_event WHERE follow = ?1 AND request = ?2",
        [follow, url],
    )?;
    {
        let mut insert = tx.prepare_cached(
            "INSERT OR REPLACE INTO listed_event
                 (follow, event_id, start, title, home_keys, away_keys, request)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        )?;
        for e in &listing.events {
            insert.execute(params![
                follow,
                e.id,
                e.start,
                e.title,
                keys(&e.home),
                keys(&e.away),
                url
            ])?;
        }
    }
    tx.execute(
        "INSERT INTO listed_fetch (url, follow, fetched) VALUES (?1, ?2, ?3)
         ON CONFLICT (url) DO UPDATE SET fetched = ?3",
        params![url, follow, at],
    )?;
    tx.execute(
        "INSERT INTO followed (follow, name, ok_at, sport, short) VALUES (?1, ?2, ?3, ?4, ?5)
         ON CONFLICT (follow) DO UPDATE
             SET name = coalesce(?2, name), ok_at = ?3, sport = ?4, short = coalesce(?5, short)",
        params![follow, listing.name, at, sport, listing.short],
    )?;
    tx.commit()
}

/// Sets each stored competition's sport, `(follow, sport)`: a database
/// from before migration 41 has none.
pub fn set_followed_sports(conn: &Connection, sports: &[(String, &str)]) -> rusqlite::Result<()> {
    let mut update = conn.prepare_cached("UPDATE followed SET sport = ?2 WHERE follow = ?1")?;
    for (follow, sport) in sports {
        update.execute(params![follow, sport])?;
    }
    Ok(())
}

/// Stores a followed competition that has no fetch (a `guide:<sport>`
/// entry, ticket 17), so its sessions have a name and a sport.
pub fn follow_unfetched(
    conn: &Connection,
    follow: &str,
    c: &crate::schedule::Competition,
) -> rusqlite::Result<()> {
    conn.execute(
        "INSERT INTO followed (follow, name, sport, short) VALUES (?1, ?2, ?3, ?4)
         ON CONFLICT (follow) DO UPDATE SET name = ?2, sport = ?3, short = ?4",
        params![follow, c.name, c.sport, c.short],
    )
    .map(drop)
}

/// Notes that request `url` was answered at `at` without events (a 4xx),
/// so it waits until due again.
pub fn listed_answered(
    conn: &Connection,
    follow: &str,
    url: &str,
    at: i64,
) -> rusqlite::Result<()> {
    conn.execute(
        "INSERT INTO listed_fetch (url, follow, fetched) VALUES (?1, ?2, ?3)
         ON CONFLICT (url) DO UPDATE SET fetched = ?3",
        params![url, follow, at],
    )
    .map(drop)
}

/// Notes that a request for `follow` failed at `at`, saying why.
pub fn listed_failed(
    conn: &Connection,
    follow: &str,
    error: &str,
    at: i64,
) -> rusqlite::Result<()> {
    conn.execute(
        "INSERT INTO followed (follow, error, error_at) VALUES (?1, ?2, ?3)
         ON CONFLICT (follow) DO UPDATE SET error = ?2, error_at = ?3",
        params![follow, error, at],
    )
    .map(drop)
}

/// Forgets `follow`'s error: a pass asked all its due requests and each
/// answered.
pub fn listed_cleared(conn: &Connection, follow: &str) -> rusqlite::Result<()> {
    conn.execute(
        "UPDATE followed SET error = NULL, error_at = NULL WHERE follow = ?1",
        [follow],
    )
    .map(drop)
}

/// A followed competition's fetch, for the hub's header and Settings.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FollowedStatus {
    pub follow: String,
    /// As its source names it, once fetched.
    pub name: Option<String>,
    /// The abbreviation its source gave, once fetched (ticket 19).
    pub short: Option<String>,
    /// Its last request that answered.
    pub ok_at: Option<i64>,
    /// Why a request failed, and when, until a pass in which all its
    /// due requests answer.
    pub error: Option<(String, i64)>,
    /// Its listed events stored.
    pub events: i64,
}

/// Every followed competition's fetch as stored.
pub fn followed_status(conn: &Connection) -> rusqlite::Result<Vec<FollowedStatus>> {
    conn.prepare_cached(
        "SELECT f.follow, f.name, f.ok_at, f.error, f.error_at,
             -- A guide session is stored once per provider (ticket 17):
             -- counted once per start.
             (SELECT count(DISTINCT iif(e.request LIKE 'guide:%', e.start, e.event_id))
              FROM listed_event e WHERE e.follow = f.follow), f.short
         FROM followed f ORDER BY f.follow",
    )?
    .query_map([], |r| {
        let ok_at: Option<i64> = r.get(2)?;
        let error_at: Option<i64> = r.get(4)?;
        let error: Option<String> = r.get(3)?;
        Ok(FollowedStatus {
            follow: r.get(0)?,
            name: r.get(1)?,
            short: r.get(6)?,
            ok_at,
            error: error.zip(error_at),
            events: r.get(5)?,
        })
    })?
    .collect()
}

/// Every provider's id, for matching each guide.
pub fn provider_ids(conn: &Connection) -> rusqlite::Result<Vec<String>> {
    conn.prepare_cached("SELECT id FROM provider ORDER BY id")?
        .query_map([], |r| r.get(0))?
        .collect()
}

/// A listed event as the match reads it.
struct Listed {
    follow: String,
    id: String,
    start: i64,
    home: Vec<String>,
    away: Vec<String>,
}

impl Listed {
    /// Whether an airing with this kick-off may be the event's.
    fn near(&self, kickoff: i64) -> bool {
        (self.start - BEFORE..=self.start + AFTER).contains(&kickoff)
    }
}

/// The listed events starting at `from` or later, by start.
fn events_from(conn: &Connection, from: i64) -> rusqlite::Result<Vec<Listed>> {
    conn.prepare_cached(
        "SELECT follow, event_id, start, home_keys, away_keys FROM listed_event
             WHERE start >= ?1 ORDER BY start",
    )?
    .query_map([from], |r| {
        let split = |s: String| -> Vec<String> {
            s.split('\n')
                .filter(|k| !k.is_empty())
                .map(str::to_owned)
                .collect()
        };
        Ok(Listed {
            follow: r.get(0)?,
            id: r.get(1)?,
            start: r.get(2)?,
            home: split(r.get(3)?),
            away: split(r.get(4)?),
        })
    })?
    .collect()
}

/// Each side's key, to its events' places in `events`.
fn by_side(events: &[Listed]) -> HashMap<&str, Vec<usize>> {
    let mut by_side: HashMap<&str, Vec<usize>> = HashMap::new();
    for (i, e) in events.iter().enumerate() {
        for k in e.home.iter().chain(&e.away) {
            let v = by_side.entry(k.as_str()).or_default();
            if v.last() != Some(&i) {
                v.push(i);
            }
        }
    }
    by_side
}

/// Marks a guide just written, in its import's transaction, so the hub
/// does not lose these airings until the next [`match_listed`], which
/// comes after every other source of the refresh.
pub(super) fn mark_listed(tx: &Connection, provider_id: &str, now: i64) -> rusqlite::Result<()> {
    let events = events_from(tx, now - LONGEST_MATCH)?;
    mark_events(tx, provider_id, &events, &by_side(&events))
}

/// Marks the programmes of `provider_id` that name a match by ` at `, a
/// dash, ` x ` or ` / ` (ticket 28): fixtures only when both sides are one
/// listed event's, near its start ([`crate::fixture::split_teams`]). Rows
/// marked before that no longer are, as the listing changed, are unmarked.
/// Only rows that change are held and written. A scan of the provider's
/// guide: no index has titles, and one on import cost more.
fn mark_events(
    tx: &Connection,
    provider_id: &str,
    events: &[Listed],
    by_side: &HashMap<&str, Vec<usize>>,
) -> rusqlite::Result<()> {
    // An event channel's slots start before the kick-off in their title.
    // With no events the range is empty, and only marked rows are read.
    let (from, until) = match (events.first(), events.last()) {
        (Some(first), Some(last)) => (first.start - LONGEST_MATCH, last.start + AFTER),
        _ => (1, 0),
    };
    let named = |key: &str, kickoff: i64| {
        key.split_once(" v ")
            .and_then(|(a, _)| by_side.get(a))
            .is_some_and(|of| {
                of.iter().any(|&i| {
                    let e = &events[i];
                    e.near(kickoff) && both_named(&e.home, &e.away, key)
                })
            })
    };
    // Each `(channel, start)` with its key, kick-off and whether that is
    // the title's, or none to unmark it.
    type Mark = (String, i64, bool);
    let mut changed: Vec<(String, i64, Option<Mark>)> = Vec::new();
    let mut stmt = tx.prepare_cached(
        "SELECT epg_channel_id, start, title, fixture FROM programme
         WHERE provider_id = ?1
           AND (fixture IS NULL AND start BETWEEN ?2 AND ?3 OR listed)",
    )?;
    let mut rows = stmt.query(params![provider_id, from, until])?;
    while let Some(r) = rows.next()? {
        let start: i64 = r.get(1)?;
        let title = r.get_ref(2)?.as_str()?;
        let mut titled = None;
        let key = crate::fixture::split_teams(title, start, |key| {
            // The kick-off is read only for a listed team's title.
            key.split_once(" v ")
                .is_some_and(|(a, _)| by_side.contains_key(a))
                && {
                    titled = crate::fixture::kickoff(title, start);
                    named(key, titled.unwrap_or(start))
                }
        });
        if key.as_deref() != r.get_ref(3)?.as_str_or_null()? {
            let mark = key.map(|k| (k, titled.unwrap_or(start), titled.is_some()));
            changed.push((r.get(0)?, start, mark));
        }
    }
    drop(rows);
    if changed.is_empty() {
        return Ok(());
    }
    let mut update = tx.prepare_cached(
        "UPDATE programme SET fixture = ?4, competition = NULL, kickoff = ?5,
             kickoff_from_title = ?6, listed = iif(?4 IS NULL, NULL, 1)
         WHERE provider_id = ?1 AND epg_channel_id = ?2 AND start = ?3",
    )?;
    for (channel, start, mark) in &changed {
        let (key, kickoff, from_title) = match mark {
            Some((k, at, titled)) => (Some(k), Some(at), Some(titled)),
            None => (None, None, None),
        };
        update.execute(params![
            provider_id,
            channel,
            start,
            key,
            kickoff,
            from_title
        ])?;
    }
    // As an import does once its fixtures are marked.
    drop_single_slot_kickoffs(tx, provider_id)
}

/// Matches `provider_id`'s guide to the listed events (ticket 16, SPEC
/// 8.2): a fixture airing whose key has a side named exactly as a listed
/// event's side, and whose kick-off falls from [`BEFORE`] before to
/// [`AFTER`] after that event's start, is that match. With one side
/// named, the other must be no other listed event's team
/// ([`other_listed_team`], ticket 21), and must be the event's other team
/// as far as the guide says ([`has_other_team`], ticket 29). Both sides named beat one, then
/// the nearer start. Events from a day back are read, so live ones stay
/// matched; their airings are read by `programme_fixture` in that span
/// only, after [`mark_events`] has marked those titled with ` at `, a
/// dash, ` x ` or ` / `. Returns the airings matched.
pub fn match_listed(conn: &Connection, provider_id: &str, now: i64) -> rusqlite::Result<usize> {
    let events = events_from(conn, now - LONGEST_MATCH)?;
    let teams = listed_sides(conn)?;
    let by_side = by_side(&events);
    let tx = conn.unchecked_transaction()?;
    mark_events(&tx, provider_id, &events, &by_side)?;
    tx.commit()?;
    let mut matched: Vec<(String, i64, usize)> = Vec::new();
    if let (Some(first), Some(last)) = (events.first(), events.last()) {
        let mut stmt = conn.prepare_cached(
            "SELECT DISTINCT fixture, kickoff FROM programme INDEXED BY programme_fixture
             WHERE provider_id = ?1 AND kickoff >= ?2 AND kickoff <= ?3
               AND fixture IS NOT NULL",
        )?;
        let rows = stmt.query_map(
            params![provider_id, first.start - BEFORE, last.start + AFTER],
            |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?)),
        )?;
        for row in rows {
            let (fixture, kickoff) = row?;
            let Some((a, b)) = fixture.split_once(" v ") else {
                continue;
            };
            let fixture = fixture.as_str();
            let other_team = |e: &Listed| {
                let key = format!("{}\t{}", e.follow, e.id);
                other_listed_team(&e.home, &e.away, fixture, &key, &teams)
            };
            let mut best: Option<((bool, i64), usize)> = None;
            for &i in [a, b].iter().filter_map(|k| by_side.get(k)).flatten() {
                let e = &events[i];
                if !e.near(kickoff) {
                    continue;
                }
                let both = both_named(&e.home, &e.away, fixture);
                if !both
                    && (other_team(e) || !has_other_team(conn, provider_id, e, fixture, kickoff)?)
                {
                    continue;
                }
                let rank = (!both, (kickoff - e.start).abs());
                if best.is_none_or(|(r, _)| rank < r) {
                    best = Some((rank, i));
                }
            }
            if let Some((_, i)) = best {
                matched.push((fixture.to_owned(), kickoff, i));
            }
        }
    }
    let tx = conn.unchecked_transaction()?;
    tx.execute(
        "DELETE FROM listed_airing WHERE provider_id = ?1",
        [provider_id],
    )?;
    {
        let mut insert = tx.prepare_cached(
            "INSERT OR REPLACE INTO listed_airing (provider_id, fixture, kickoff, follow, event_id)
             VALUES (?1, ?2, ?3, ?4, ?5)",
        )?;
        for (fixture, kickoff, i) in &matched {
            let e = &events[*i];
            insert.execute(params![provider_id, fixture, kickoff, e.follow, e.id])?;
        }
    }
    tx.commit()?;
    Ok(matched.len() + match_sessions(conn, provider_id, now)?)
}

/// How far ahead [`match_sessions`] reads the guide: past the hub's 48 h.
const SESSIONS_AHEAD: i64 = 3 * 86_400;

/// Builds the sessions of every followed `guide:<sport>` entry from
/// `provider_id`'s guide (ticket 17, [`crate::schedule::guide::sessions`]),
/// in place of the ones built before: each a `listed_event` whose request
/// is `guide:<provider_id>`, with its programmes in `listed_programme`.
/// Programmes from a day back to [`SESSIONS_AHEAD`] are read, only those
/// whose title has one of the followed sports' words. Returns
/// the airings stored.
pub fn match_sessions(conn: &Connection, provider_id: &str, now: i64) -> rusqlite::Result<usize> {
    let request = format!("guide:{provider_id}");
    // Each followed sport with its words from `fixture::SPORTS`.
    let sports: Vec<(String, &str, &[&str])> = conn
        .prepare_cached("SELECT follow FROM followed WHERE follow LIKE 'guide:%' ORDER BY follow")?
        .query_map([], |r| r.get::<_, String>(0))?
        .filter_map(|f| {
            let f = match f {
                Ok(f) => f,
                Err(e) => return Some(Err(e)),
            };
            let (sport, words) = *crate::fixture::SPORTS
                .iter()
                .find(|(s, _)| Some(*s) == f.strip_prefix("guide:"))?;
            Some(Ok((f, sport, words)))
        })
        .collect::<rusqlite::Result<_>>()?;
    let mut built: Vec<(&str, crate::schedule::guide::Session)> = Vec::new();
    if !sports.is_empty() {
        let words: Vec<String> = sports
            .iter()
            .flat_map(|(_, _, ws)| ws.iter())
            .map(|w| format!("%{w}%"))
            .collect();
        let like = (4..4 + words.len())
            .map(|n| format!("p.title LIKE ?{n}"))
            .collect::<Vec<_>>()
            .join(" OR ");
        let (from, until) = (now - LONGEST_MATCH, now + SESSIONS_AHEAD);
        let mut args: Vec<&dyn rusqlite::ToSql> = vec![&provider_id, &from, &until];
        args.extend(words.iter().map(|w| w as &dyn rusqlite::ToSql));
        let programmes: Vec<crate::schedule::guide::Programme> = conn
            .prepare_cached(&format!(
                "SELECT p.epg_channel_id, p.start, p.stop, p.title,
                        (SELECT count(*) FROM channel c
                         WHERE c.provider_id = ?1 AND c.guide_id = p.epg_channel_id
                           AND {NOT_HIDDEN} AND {NOT_RULED})
                 FROM programme p
                 WHERE p.provider_id = ?1 AND p.stop > ?2 AND p.start < ?3 AND ({like})"
            ))?
            .query_map(args.as_slice(), |r| {
                Ok(crate::schedule::guide::Programme {
                    channel: r.get(0)?,
                    start: r.get(1)?,
                    stop: r.get(2)?,
                    title: r.get(3)?,
                    listed_channels: r.get::<_, i64>(4)? as usize,
                })
            })?
            .collect::<rusqlite::Result<_>>()?;
        for (follow, sport, _) in &sports {
            for s in crate::schedule::guide::sessions(sport, &programmes) {
                built.push((follow, s));
            }
        }
    }
    let tx = conn.unchecked_transaction()?;
    tx.execute(
        "DELETE FROM listed_programme WHERE provider_id = ?1",
        [provider_id],
    )?;
    tx.execute("DELETE FROM listed_event WHERE request = ?1", [&request])?;
    let mut airings = 0;
    {
        let mut event = tx.prepare_cached(
            "INSERT OR REPLACE INTO listed_event
                 (follow, event_id, start, title, home_keys, away_keys, request)
             VALUES (?1, ?2, ?3, ?4, '', '', ?5)",
        )?;
        let mut airing = tx.prepare_cached(
            "INSERT OR REPLACE INTO listed_programme
                 (provider_id, epg_channel_id, start, follow, event_id)
             VALUES (?1, ?2, ?3, ?4, ?5)",
        )?;
        for (follow, s) in &built {
            // Per provider: each guide has its own sessions.
            let id = format!("{provider_id}/{}", s.start);
            event.execute(params![follow, id, s.start, s.title, request])?;
            for (channel, start) in &s.airings {
                airings += airing.execute(params![provider_id, channel, start, follow, id])?;
            }
        }
    }
    tx.execute(
        "UPDATE followed SET ok_at = ?1 WHERE follow LIKE 'guide:%'",
        [now],
    )?;
    tx.commit()?;
    Ok(airings)
}

/// The `FROM` and `WHERE` of the window's guide sessions (ticket 17): each
/// listed event `e` with one of its programmes `p` on channel `c`, not
/// ended at `?2` and starting before `?3`, on a channel no category or
/// rule hides.
fn sessions_from() -> String {
    format!(
        "FROM listed_event e
         CROSS JOIN listed_programme s
         CROSS JOIN programme p
         CROSS JOIN channel c
         WHERE s.provider_id = ?1 AND s.follow = e.follow AND s.event_id = e.event_id
           AND p.provider_id = ?1 AND p.epg_channel_id = s.epg_channel_id AND p.start = s.start
           AND c.provider_id = p.provider_id AND c.guide_id = p.epg_channel_id
           AND e.start > ?2 - {LONGEST_MATCH} AND e.start < ?3
           AND p.stop > ?2 AND {NOT_HIDDEN} AND {NOT_RULED}"
    )
}

/// The hub's rows (SPEC 8.2) as `r`: listed events
/// starting before `?3` with an airing on a shown channel, one row each.
/// A row starts at the event's start and ends its sport's length after
/// it ([`SPORT_LENGTHS`], ticket 21), whether its airings end before or
/// after; a session ends with its programmes. An ended row is left out. Each has its
/// competition's name and sport (`Other` when not stored), `first`, the
/// earliest start of its sport's rows, `rank`, its place in its section,
/// and `place`, its section's: the rows are in sections per sport (ticket
/// 19), ordered by `(place, sport, rank, key)`. A live row's rank is its
/// start negated and one to come its start, so live rows come first,
/// latest start first, then those to come by start; a section's place is
/// its least rank: its latest live start, or with none live its next
/// start (ticket 22). A session from the guide
/// (ticket 17) is read through its programmes.
fn listed_rows() -> String {
    let sport = sport_of_event();
    format!(
        "WITH g AS (
           SELECT e.start AS start, {END} AS stop, {KEY} AS key, e.title AS title,
               {NAME} AS name, {SPORT} AS sport
           FROM listed_event e
           -- CROSS JOIN keeps this order: from the few listed events out,
           -- not a scan of the provider's fixtures (75 ms on the stress
           -- guide with no event listed).
           CROSS JOIN listed_airing m
           CROSS JOIN programme p INDEXED BY programme_teams
           CROSS JOIN channel c
           WHERE m.provider_id = ?1 AND m.follow = e.follow AND m.event_id = e.event_id
             AND p.provider_id = ?1 AND p.fixture = m.fixture AND p.kickoff = m.kickoff
             AND c.provider_id = p.provider_id AND c.guide_id = p.epg_channel_id
             AND e.start > ?2 - {LONGEST_MATCH} AND e.start < ?3
             AND {LISTED} AND {AIRING}
             AND {NOT_HIDDEN} AND {NOT_RULED}
           GROUP BY e.follow, e.event_id
           UNION ALL
           -- Sessions from the guide (ticket 17): their programmes.
           SELECT e.start, max(p.stop), {KEY}, e.title, {NAME}, {SPORT}
           {SESSIONS}
           GROUP BY e.follow, e.event_id),
         l AS (SELECT g.*, iif(g.start <= ?2, -g.start, g.start) AS rank FROM g
               WHERE g.stop > ?2),
         r AS (SELECT l.*, min(l.start) OVER w AS first, min(l.rank) OVER w AS place FROM l
               WINDOW w AS (PARTITION BY l.sport))",
        AIRING = airing("p"),
        END = row_end(),
        LISTED = still_listed(),
        SESSIONS = sessions_from(),
        NAME = "(SELECT f.name FROM followed f WHERE f.follow = e.follow)",
        SPORT = sport,
    )
}

/// [`listed_fixtures`]' query, public to the benchmark that prints its plan.
pub(crate) fn listed_query() -> String {
    format!(
        "{ROWS}
         SELECT start, stop, key, title, name, sport FROM r
         WHERE (place, sport, rank, key) > (?4, ?5, ?6, ?7)
         ORDER BY place, sport, rank, key
         LIMIT ?8 OFFSET ?9",
        ROWS = listed_rows()
    )
}

/// Where a listed row is in the hub's order (ticket 19): its section's
/// place ([`ListedSection::place`]), its sport, its start and key.
pub type ListedAt<'a> = (i64, &'a str, i64, &'a str);

/// A listed row's rank in its section at `now` (ticket 22): its start
/// negated while live, else its start, as [`listed_rows`] gives it.
fn rank(start: i64, now: i64) -> i64 {
    if start <= now { -start } else { start }
}

/// The hub's rows (sports hub tickets 16 and 25): up to `limit` listed
/// events with an airing, in the order of [`listed_rows`], after `after`
/// and then `skip` more. A row's competition is its source's name for it;
/// its channels are its matched airings' ([`listed_channels`]).
#[allow(clippy::too_many_arguments)]
pub fn listed_fixtures(
    conn: &Connection,
    provider_id: &str,
    now: i64,
    until: i64,
    after: Option<ListedAt>,
    skip: usize,
    limit: usize,
    names: &HashMap<String, String>,
) -> rusqlite::Result<Vec<FixtureRow>> {
    let (place, sport, rank, key) = after.map_or((i64::MIN, "", i64::MIN, ""), |(p, s, t, k)| {
        (p, s, rank(t, now), k)
    });
    let rows: Vec<(i64, i64, String, String, Option<String>, String)> = conn
        .prepare_cached(&listed_query())?
        .query_map(
            params![
                provider_id,
                now,
                until,
                place,
                sport,
                rank,
                key,
                limit as i64,
                skip as i64
            ],
            |r| {
                Ok((
                    r.get(0)?,
                    r.get(1)?,
                    r.get(2)?,
                    r.get(3)?,
                    r.get(4)?,
                    r.get(5)?,
                ))
            },
        )?
        .collect::<rusqlite::Result<_>>()?;
    rows.into_iter()
        .map(|(start, stop, key, title, name, sport)| {
            let (mut best, channels) = listed_channels(conn, provider_id, now, &key, 1)?;
            Ok(FixtureRow {
                start,
                stop,
                best: best.pop().ok_or(rusqlite::Error::QueryReturnedNoRows)?,
                competition: competition(&key, name, names),
                key,
                title,
                channels,
                sport,
            })
        })
        .collect()
}

/// A section of the hub (ticket 19): a sport, the earliest
/// start of its rows, where it comes, and how many rows it has.
#[derive(Clone, Debug, PartialEq)]
pub struct ListedSection {
    pub sport: String,
    pub first: i64,
    /// Its latest live start negated, or with none live its next start:
    /// sections are in this order, then by sport (ticket 22).
    pub place: i64,
    pub rows: usize,
}

/// The hub's sections for the window, in order.
pub fn listed_sections(
    conn: &Connection,
    provider_id: &str,
    now: i64,
    until: i64,
) -> rusqlite::Result<Vec<ListedSection>> {
    conn.prepare_cached(&format!(
        "{ROWS}
         SELECT sport, first, place, count(*) FROM r GROUP BY sport ORDER BY place, sport",
        ROWS = listed_rows()
    ))?
    .query_map(params![provider_id, now, until], |r| {
        Ok(ListedSection {
            sport: r.get(0)?,
            first: r.get(1)?,
            place: r.get(2)?,
            rows: r.get::<_, i64>(3)? as usize,
        })
    })?
    .collect()
}

/// A listed row's competition: the name Settings gives it, else its
/// source's, else its entry.
fn competition(
    key: &str,
    fetched: Option<String>,
    names: &HashMap<String, String>,
) -> Option<String> {
    let follow = key.split_once('\t').map_or(key, |(f, _)| f);
    names
        .get(follow)
        .cloned()
        .or(fetched)
        .or_else(|| Some(follow.to_owned()))
}

/// How many rows [`listed_fixtures`] reads for the window, or with
/// `before`, how many come before that place.
pub fn listed_count(
    conn: &Connection,
    provider_id: &str,
    now: i64,
    until: i64,
    before: Option<ListedAt>,
) -> rusqlite::Result<usize> {
    let (place, sport, rank, key) = before.map_or((i64::MAX, "", i64::MAX, ""), |(p, s, t, k)| {
        (p, s, rank(t, now), k)
    });
    conn.prepare_cached(&format!(
        "{ROWS}
         SELECT count(*) FROM r WHERE (place, sport, rank, key) < (?4, ?5, ?6, ?7)",
        ROWS = listed_rows()
    ))?
    .query_row(
        params![provider_id, now, until, place, sport, rank, key],
        |r| r.get::<_, i64>(0),
    )
    .map(|n| n as usize)
}

/// Up to `limit` of the channels airing listed row `key`, and how many
/// there are: the shown channels with one of its matched airings not yet ended, or any while the row
/// has not ended (ticket 21), live first, then by start, a favourite
/// first at one start, ended last.
pub fn listed_channels(
    conn: &Connection,
    provider_id: &str,
    now: i64,
    key: &str,
    limit: usize,
) -> rusqlite::Result<(Vec<FixtureChannel>, i64)> {
    let (follow, event_id) = key.split_once('\t').unwrap_or((key, ""));
    let mut total = 0;
    let channels = conn
        .prepare_cached(&format!(
            "SELECT c.rowid, c.name, c.icon_url, c.guide_id, a.slot, min(a.kickoff),
                 count(*) OVER (),
                 (SELECT k.name FROM category k
                  WHERE k.provider_id = ?1 AND k.kind = 'live' AND k.category_id = c.category_id),
                 a.fixture
             FROM (SELECT c.rowid AS channel, p.fixture, p.kickoff, max(p.start) AS slot,
                          max({MATCH_STOP}) AS stop
                   -- CROSS JOIN keeps this order: from the event's airings
                   -- out, not a scan of the provider's fixtures (105 ms a
                   -- row on the stress guide). Without the named index
                   -- SQLite picks the primary key and reads every channel
                   -- of the provider per airing (5 ms a row).
                   FROM listed_airing m
                   CROSS JOIN programme p INDEXED BY programme_teams
                        ON p.provider_id = m.provider_id AND p.fixture = m.fixture
                       AND p.kickoff = m.kickoff
                   CROSS JOIN channel c INDEXED BY channel_by_guide ON c.provider_id = p.provider_id
                                 AND c.guide_id = p.epg_channel_id
                   WHERE m.provider_id = ?1 AND m.follow = ?3 AND m.event_id = ?4
                     AND ({MATCH_STOP} > ?2
                          OR (SELECT {END} FROM listed_event e
                              WHERE e.follow = ?3 AND e.event_id = ?4) > ?2)
                     AND {AIRING} AND c.shown
                     AND NOT EXISTS (SELECT 1 FROM category k
                                     WHERE k.provider_id = ?1 AND k.kind = 'live'
                                       AND k.category_id = c.category_id AND NOT k.shown)
                   GROUP BY c.rowid, p.fixture, p.kickoff
                   UNION ALL
                   -- A session's programmes (ticket 17): no teams key.
                   SELECT c.rowid, '', p.start, p.start, p.stop
                   FROM listed_programme s
                   CROSS JOIN programme p
                        ON p.provider_id = s.provider_id AND p.epg_channel_id = s.epg_channel_id
                       AND p.start = s.start
                   CROSS JOIN channel c INDEXED BY channel_by_guide ON c.provider_id = p.provider_id
                                 AND c.guide_id = p.epg_channel_id
                   WHERE s.provider_id = ?1 AND s.follow = ?3 AND s.event_id = ?4
                     AND p.stop > ?2 AND c.shown
                     AND NOT EXISTS (SELECT 1 FROM category k
                                     WHERE k.provider_id = ?1 AND k.kind = 'live'
                                       AND k.category_id = c.category_id AND NOT k.shown)) a
             JOIN channel c ON c.rowid = a.channel
             GROUP BY c.rowid
             -- An ended airing (ticket 21 keeps them) is never the best.
             ORDER BY max(a.stop) <= ?2,
                      iif(min(a.kickoff) <= ?2, 0, min(a.kickoff)),
                      (SELECT position FROM favourite f
                       WHERE f.provider_id = ?1 AND f.kind = 'live' AND f.stream_id = c.stream_id)
                      NULLS LAST,
                      c.num, c.category_id, c.rowid
             LIMIT {limit}",
            AIRING = airing("p"),
            END = row_end(),
        ))?
        .query_map(params![provider_id, now, follow, event_id], |r| {
            total = r.get(6)?;
            Ok(FixtureChannel {
                key: r.get(0)?,
                name: r.get(1)?,
                icon_url: r.get(2)?,
                guide_id: r.get(3)?,
                slot: r.get(4)?,
                start: r.get(5)?,
                category: r.get(7)?,
                fixture: r.get(8)?,
            })
        })?
        .collect::<rusqlite::Result<_>>()?;
    Ok((channels, total))
}

/// What the hub's filter matches (sports hub ticket 06): every listed row
/// in the window, by section's first start, sport, start and key, with
/// its channels' names.
pub fn listed_texts(
    conn: &Connection,
    provider_id: &str,
    now: i64,
    until: i64,
    names: &HashMap<String, String>,
) -> rusqlite::Result<Vec<FixtureText>> {
    let mut channels: HashMap<String, Vec<String>> = HashMap::new();
    let mut stmt = conn.prepare_cached(&format!(
        "SELECT DISTINCT {KEY}, c.name
         FROM listed_event e
         CROSS JOIN listed_airing m
         CROSS JOIN programme p INDEXED BY programme_teams
         CROSS JOIN channel c
         WHERE m.provider_id = ?1 AND m.follow = e.follow AND m.event_id = e.event_id
           AND p.provider_id = ?1 AND p.fixture = m.fixture AND p.kickoff = m.kickoff
           AND c.provider_id = p.provider_id AND c.guide_id = p.epg_channel_id
           AND e.start > ?2 - {LONGEST_MATCH} AND e.start < ?3
           AND {LISTED} AND {AIRING}
           AND {NOT_HIDDEN} AND {NOT_RULED}
         UNION
         SELECT {KEY}, c.name
         {SESSIONS}",
        AIRING = airing("p"),
        LISTED = still_listed(),
        SESSIONS = sessions_from(),
    ))?;
    let rows = stmt.query_map(params![provider_id, now, until], |r| {
        Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
    })?;
    for row in rows {
        let (key, name) = row?;
        channels.entry(key).or_default().push(name);
    }
    // In section and start order, the order the filter keeps for rows
    // that match equally (ticket 22).
    conn.prepare_cached(&format!(
        "{ROWS}
         SELECT start, stop, key, title, name, sport FROM r
         ORDER BY first, sport, start, key",
        ROWS = listed_rows()
    ))?
    .query_map(params![provider_id, now, until], |r| {
        let key: String = r.get(2)?;
        let mut names_of = channels.remove(&key).unwrap_or_default();
        names_of.sort_unstable();
        names_of.dedup();
        Ok(FixtureText {
            start: r.get(0)?,
            stop: r.get(1)?,
            competition: competition(&key, r.get(4)?, names),
            key,
            title: r.get(3)?,
            channels: names_of,
            sport: r.get(5)?,
        })
    })?
    .collect()
}

/// One airing of a listed event on a shown channel, for
/// `--probe-listed`.
#[cfg(feature = "devtools")]
pub struct ListedAiring {
    /// The row's key, as [`listed_fixtures`] gives it.
    pub key: String,
    pub listed_start: i64,
    /// The competition's sport, [`crate::schedule::OTHER`] when not stored.
    pub sport: String,
    pub start: i64,
    /// The airing's kick-off, what [`match_listed`] compares.
    pub kickoff: i64,
    pub stop: i64,
    pub title: String,
    /// The airing's teams key, and the event's sides' keys.
    pub fixture: String,
    pub home: Vec<String>,
    pub away: Vec<String>,
}

/// Every airing the hub would show for `provider_id` from `now` to
/// `until` (`--probe-listed`).
/// With `ended`, those that ended before `now` too.
#[cfg(feature = "devtools")]
pub fn listed_airings(
    conn: &Connection,
    provider_id: &str,
    now: i64,
    until: i64,
    ended: bool,
) -> rusqlite::Result<Vec<ListedAiring>> {
    let split = |s: String| -> Vec<String> {
        s.split('\n')
            .filter(|k| !k.is_empty())
            .map(str::to_owned)
            .collect()
    };
    conn.prepare(&format!(
        "SELECT {KEY}, e.start, p.start, p.stop, p.title, p.fixture,
             e.home_keys, e.away_keys, p.kickoff,
             {SPORT}
         FROM listed_event e
         CROSS JOIN listed_airing m
         CROSS JOIN programme p INDEXED BY programme_teams
         CROSS JOIN channel c INDEXED BY channel_by_guide
         WHERE m.provider_id = ?1 AND m.follow = e.follow AND m.event_id = e.event_id
           AND p.provider_id = ?1 AND p.fixture = m.fixture AND p.kickoff = m.kickoff
           AND c.provider_id = p.provider_id AND c.guide_id = p.epg_channel_id
           AND e.start > ?2 - {LONGEST_MATCH} AND e.start < ?3
           AND ({MATCH_STOP} > ?2 OR ?4) AND {AIRING}
           AND {NOT_HIDDEN} AND {NOT_RULED}
         ORDER BY e.start, {KEY}",
        AIRING = airing("p"),
        SPORT = sport_of_event(),
    ))?
    .query_map(params![provider_id, now, until, ended], |r| {
        Ok(ListedAiring {
            key: r.get(0)?,
            listed_start: r.get(1)?,
            start: r.get(2)?,
            stop: r.get(3)?,
            title: r.get(4)?,
            fixture: r.get(5)?,
            home: split(r.get(6)?),
            away: split(r.get(7)?),
            kickoff: r.get(8)?,
            sport: r.get(9)?,
        })
    })?
    .collect()
}

/// A listed event `e`'s sport, an SQL expression: its competition's,
/// [`crate::schedule::OTHER`] when not stored.
fn sport_of_event() -> String {
    format!(
        "coalesce((SELECT f.sport FROM followed f WHERE f.follow = e.follow), '{}')",
        crate::schedule::OTHER
    )
}

/// The end of listed event `e`'s row, an SQL expression: its start and
/// its sport's length (ticket 21).
fn row_end() -> String {
    format!("e.start + {}", length_of(&sport_of_event()))
}

/// A matched airing `p` of listed event `e` that the hub still lists at
/// `?2`: not ended, or its row not ended (ticket 21). A match whose
/// airings are 2 h (a title's kick-off, a 2 h slot) keeps them until its
/// row ends.
fn still_listed() -> String {
    format!("({MATCH_STOP} > ?2 OR {} > ?2)", row_end())
}

/// Whether the teams key `fixture` (`a v b`) names both of a listed
/// event's sides, `home` and `away`, exactly.
pub fn both_named(home: &[String], away: &[String], fixture: &str) -> bool {
    let (a, b) = fixture.split_once(" v ").unwrap_or((fixture, ""));
    let has = |side: &[String], k: &str| side.iter().any(|s| s == k);
    has(home, a) && has(away, b) || has(home, b) && has(away, a)
}

/// Whether `provider_id`'s airing `(fixture, kickoff)`, which names one
/// side of the listed event `e` exactly, has its other team too (ticket
/// 29): its other side looks like that team, or one of its titles has a
/// name of it. True when no name of that team is stored.
fn has_other_team(
    conn: &Connection,
    provider_id: &str,
    e: &Listed,
    fixture: &str,
    kickoff: i64,
) -> rusqlite::Result<bool> {
    let (a, b) = fixture.split_once(" v ").unwrap_or((fixture, ""));
    // Each way one side is named: that side, the airing's other side and
    // the names of the event's other team, which it should be.
    let ways: Vec<(&str, &str, &[String])> = [(a, b), (b, a)]
        .into_iter()
        .flat_map(|(named, other)| {
            [(&e.home, &e.away), (&e.away, &e.home)]
                .into_iter()
                .filter(move |(side, _)| side.iter().any(|s| s == named))
                .map(move |(_, names)| (named, other, names.as_slice()))
        })
        .collect();
    if ways
        .iter()
        .any(|(_, other, names)| names.is_empty() || crate::fixture::looks_like(other, names))
    {
        return Ok(true);
    }
    let titles = airing_titles(conn, provider_id, fixture, kickoff)?;
    Ok(titles.iter().any(|t| {
        ways.iter()
            .any(|(named, _, names)| crate::fixture::title_has_team(t, named, names))
    }))
}

/// The titles of `provider_id`'s airing `(fixture, kickoff)`.
fn airing_titles(
    conn: &Connection,
    provider_id: &str,
    fixture: &str,
    kickoff: i64,
) -> rusqlite::Result<Vec<String>> {
    conn.prepare_cached(
        "SELECT DISTINCT title FROM programme INDEXED BY programme_teams
         WHERE provider_id = ?1 AND fixture = ?2 AND kickoff = ?3",
    )?
    .query_map(params![provider_id, fixture, kickoff], |r| r.get(0))?
    .collect()
}

/// Whether the side of `fixture` that the listed event `key` does not
/// name (its sides `home` and `away`) is a side of another listed event,
/// by `teams` from [`listed_sides`] (ticket 21): then the airing is that
/// team's match, not this one.
pub fn other_listed_team(
    home: &[String],
    away: &[String],
    fixture: &str,
    key: &str,
    teams: &HashMap<String, Vec<String>>,
) -> bool {
    let (a, b) = fixture.split_once(" v ").unwrap_or((fixture, ""));
    let named = |k: &str| home.iter().chain(away).any(|s| s == k);
    let unnamed = if named(a) { b } else { a };
    teams
        .get(unnamed)
        .is_some_and(|keys| keys.iter().any(|k| k != key))
}

/// Every stored listed event's sides, `side key -> event keys`: whether
/// an airing's other side is another listed team (ticket 21).
pub fn listed_sides(conn: &Connection) -> rusqlite::Result<HashMap<String, Vec<String>>> {
    let mut sides: HashMap<String, Vec<String>> = HashMap::new();
    let mut stmt = conn.prepare(&format!(
        "SELECT {KEY}, home_keys || char(10) || away_keys FROM listed_event e"
    ))?;
    let rows = stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?;
    for row in rows {
        let (key, keys) = row?;
        for k in keys.split('\n').filter(|k| !k.is_empty()) {
            sides.entry(k.to_owned()).or_default().push(key.clone());
        }
    }
    Ok(sides)
}
