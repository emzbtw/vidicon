//! Schedule sources for followed competitions (sports hub ticket 16, SPEC
//! 6.5): outside lists of the real matches, beside the provider (ADR 0001).
//! A source is told only a competition and dates. The hub takes its rows
//! from them for the competitions the user follows; the guide says where
//! each airs ([`crate::store::match_listed`]).
//!
//! Each source is a module behind [`Source`]; a new one is a new module and
//! an entry in [`SOURCES`].

#[cfg(feature = "devtools")]
pub mod demo;
pub mod espn;
pub mod guide;

use crate::import::Writer;
use crate::store;
use crate::xtream::{Gate, Limits, SPEC_LIMITS};
use reqwest::StatusCode;
use std::ops::Range;
use std::time::{Duration, Instant};
use tokio::sync::mpsc;

pub const DAY: i64 = 86_400;
/// How far back listed events are fetched and kept: a match aired again
/// within this is known as played.
pub const BACK_DAYS: i64 = 10;
/// How far ahead they are fetched, in days after today (UTC): the hub's
/// 48 h.
pub const AHEAD_DAYS: i64 = 2;
/// A request whose events are not yet settled is fetched again this long
/// after its last fetch: kick-off times move, matches are added.
pub const FETCH_EVERY: i64 = 3 * 3600;
/// A request is settled once fetched this long after its events' last
/// day ended (late finishes, postponements), and is not fetched again.
pub const SETTLE: i64 = 6 * 3600;
/// The most of a response body taken: a day's scoreboard is 60 to 120 KB.
const BODY_MAX: usize = 4 * 1024 * 1024;

/// A match a source lists.
#[derive(Clone, Debug, PartialEq)]
pub struct Event {
    /// The source's id for it, unique within the competition.
    pub id: String,
    /// Its start, UTC.
    pub start: i64,
    /// As the hub shows it: `Home v Away`, or `Away @ Home` where the
    /// sport writes it so.
    pub title: String,
    /// Each side's names, the fullest first.
    pub home: Vec<String>,
    pub away: Vec<String>,
}

/// What one response gives: the competition's name and abbreviation
/// when it says, and its events.
#[derive(Debug, Default, PartialEq)]
pub struct Listing {
    pub name: Option<String>,
    /// Its abbreviation, for the short code of an entry no catalogue has
    /// ([`short_code`]).
    pub short: Option<String>,
    pub events: Vec<Event>,
}

/// A competition a source knows, for the Settings picker.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Competition {
    /// The source's id for it.
    pub id: &'static str,
    /// The hub's badge for it (sports hub ticket 19): at most 5 letters.
    pub short: &'static str,
    pub name: &'static str,
    /// The picker's box, and the hub's section.
    pub sport: &'static str,
    /// Its heading within its sport's box in the follow picker
    /// (`Leagues`, `Cups`; sports hub ticket 26), or empty for none.
    pub kind: &'static str,
}

/// One request for a competition's events.
#[derive(Clone, Debug, PartialEq)]
pub struct Request {
    pub url: String,
    /// When the events it covers are over: fetched [`SETTLE`] after this,
    /// it is not fetched again.
    pub until: i64,
}

/// A schedule source.
pub trait Source: Sync {
    /// Its name in `config.toml` (`espn`).
    fn name(&self) -> &'static str;
    /// As Settings shows it (`ESPN`).
    fn label(&self) -> &'static str;
    /// The competitions it lists that Settings offers.
    fn catalogue(&self) -> &'static [Competition];
    /// The sport of `competition`: its catalogue entry's, or one the
    /// source tells from the id.
    fn sport(&self, competition: &str) -> Option<&'static str> {
        self.catalogue()
            .iter()
            .find(|c| c.id == competition)
            .map(|c| c.sport)
    }
    /// The requests for `competition` on the UTC days `days` (days since
    /// 1970), soonest first.
    fn requests(&self, competition: &str, days: Range<i64>) -> Vec<Request>;
    /// The events in a response body.
    fn parse(&self, body: &[u8]) -> Result<Listing, String>;
}

/// Every source, by [`Source::name`].
#[cfg(not(feature = "devtools"))]
pub const SOURCES: [&dyn Source; 2] = [&espn::Espn, &guide::Guide];
/// Every source, by [`Source::name`], and the demo's for screenshots.
#[cfg(feature = "devtools")]
pub const SOURCES: [&dyn Source; 3] = [&espn::Espn, &guide::Guide, &demo::Demo];

/// Whether the follow picker offers `source`'s competitions when the
/// provider shown is at `provider_url`: the demo's only on the demo
/// provider, so a devtools build against a real one lists the real
/// sources alone; and on the demo provider ESPN's not, so screenshots
/// name no real broadcaster or competition (sports hub ticket 26).
pub fn offered(source: &dyn Source, provider_url: &str) -> bool {
    #[cfg(feature = "devtools")]
    {
        let on_demo = provider_url.starts_with(demo::ORIGIN);
        if source.name() == demo::Demo.name() {
            return on_demo;
        }
        if source.name() == espn::Espn.name() {
            return !on_demo;
        }
    }
    let _ = (source, provider_url);
    true
}

pub fn source(name: &str) -> Option<&'static dyn Source> {
    SOURCES.into_iter().find(|s| s.name() == name)
}

/// A followed competition: `config.toml`'s `follow` entry
/// `<source>:<id>` (SPEC 4.2).
#[derive(Clone, Copy)]
pub struct Follow<'a> {
    pub source: &'static dyn Source,
    pub id: &'a str,
}

impl<'a> Follow<'a> {
    /// Reads an entry, or says why not.
    pub fn parse(entry: &'a str) -> Result<Self, String> {
        let (name, id) = entry
            .split_once(':')
            .filter(|(_, id)| !id.trim().is_empty())
            .ok_or_else(|| format!("follow = \"{entry}\": not <source>:<competition>"))?;
        // The id goes into a request's path: no query, fragment, host,
        // escapes, or `.`, `..` and empty segments to climb out of it.
        if !id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-' | b'/'))
            || id.split('/').any(|seg| matches!(seg, "" | "." | ".."))
        {
            return Err(format!(
                "follow = \"{entry}\": a competition id is letters, digits, '.', '_', '-' and '/'"
            ));
        }
        let names: Vec<&str> = SOURCES.iter().map(|s| s.name()).collect();
        let source = source(name).ok_or_else(|| {
            format!(
                "follow = \"{entry}\": no source {name:?}; sources: {}",
                names.join(", ")
            )
        })?;
        Ok(Self { source, id })
    }

    /// The entry as `config.toml` and the database hold it.
    pub fn key(&self) -> String {
        format!("{}:{}", self.source.name(), self.id)
    }

    /// Its name in the source's catalogue, if there.
    pub fn known(&self) -> Option<&'static Competition> {
        self.source.catalogue().iter().find(|c| c.id == self.id)
    }

    /// Its sport, the hub's section (sports hub ticket 19): the source's
    /// ([`Source::sport`]), else [`OTHER`].
    pub fn sport(&self) -> &'static str {
        self.source.sport(self.id).unwrap_or(OTHER)
    }
}

/// The hub's section for a competition of no known sport.
pub const OTHER: &str = "Other";

/// The sport of a `follow` entry, [`OTHER`] when it is not valid.
pub fn sport_of(entry: &str) -> &'static str {
    Follow::parse(entry).map_or(OTHER, |f| f.sport())
}

/// The hub's badge for a `follow` entry (sports hub ticket 19): its
/// catalogue entry's short code; else the abbreviation its answer gave
/// (`fetched`), when one word of at most 5 letters; else the first
/// letters of `name`'s words, at most 5 (`UEFA Champions League`: `UCL`).
pub fn short_code(entry: &str, fetched: Option<&str>, name: &str) -> String {
    if let Some(c) = Follow::parse(entry).ok().and_then(|f| f.known()) {
        return c.short.to_owned();
    }
    if let Some(s) = fetched
        .map(str::trim)
        .filter(|s| (1..=5).contains(&s.chars().count()) && !s.contains(char::is_whitespace))
    {
        return s.to_uppercase();
    }
    let short: String = name
        .split(|c: char| c.is_whitespace() || c == '-' || c == '/')
        .filter_map(|w| w.chars().find(|c| c.is_alphanumeric()))
        .flat_map(char::to_uppercase)
        .take(5)
        .collect();
    if short.is_empty() { "?".into() } else { short }
}

/// The valid entries of `follow`, invalid ones dropped (the config check
/// refuses them first).
pub fn follows(follow: &[String]) -> Vec<Follow<'_>> {
    follow
        .iter()
        .filter_map(|e| Follow::parse(e).ok())
        .collect()
}

/// A GET's status and body, or why it failed.
pub type Got = std::pin::Pin<
    Box<dyn std::future::Future<Output = Result<(StatusCode, Vec<u8>), String>> + Send>,
>;

/// What the fetch task tells the UI.
#[derive(Debug, PartialEq)]
pub enum Fetched {
    /// Listed events or their matches changed: the hub reads again.
    Changed,
}

/// The fetch task: a pass at start, then every `check_every` and when the
/// followed list changes (Settings), until `follow_rx` closes. A change
/// ends the running pass after its request in flight and starts one on
/// the new list at once, so a competition just followed gets its days
/// ahead within seconds, not after the last list's days back. Each pass
/// fetches what is due ([`pass`]) and matches every provider's guide
/// again, so the hub's window moves with the clock.
pub async fn run(
    writer: Writer,
    mut follow: Vec<String>,
    mut follow_rx: mpsc::UnboundedReceiver<Vec<String>>,
    tx: mpsc::UnboundedSender<Fetched>,
    check_every: Duration,
) {
    let http = crate::xtream::http();
    let mut gate = Gate::new();
    loop {
        let get = |url: String| -> Got {
            let http = http.clone();
            Box::pin(async move {
                let url = reqwest::Url::parse(&url).map_err(|e| e.to_string())?;
                crate::xtream::get_small(&http, url, BODY_MAX).await
            })
        };
        pass(
            &writer,
            &follows(&follow),
            &get,
            &|| !follow_rx.is_empty(),
            &mut gate,
            &SPEC_LIMITS,
            &tx,
        )
        .await;
        if follow_rx.is_empty() {
            tokio::select! {
                () = tokio::time::sleep(check_every) => {}
                f = follow_rx.recv() => match f {
                    Some(f) => follow = f,
                    None => return,
                },
            }
        }
        // Several saves in a row: the last list.
        while let Ok(f) = follow_rx.try_recv() {
            follow = f;
        }
    }
}

/// One look at the followed competitions: drops what is no longer
/// followed or older than [`BACK_DAYS`], fetches each request due
/// ([`due`]), the days ahead first so the hub fills early, one at a time
/// `limits.min_gap` apart, and matches every provider's guide after the
/// days ahead and again at the end. A 429 or 5xx backs off as a provider
/// does (SPEC 6.2) and ends the pass; the rest waits for the next.
/// `stop` true before a request ends the pass there too.
pub async fn pass(
    writer: &Writer,
    follows: &[Follow<'_>],
    get: &(dyn Fn(String) -> Got + Sync),
    stop: &(dyn Fn() -> bool + Sync),
    gate: &mut Gate,
    limits: &Limits,
    tx: &mpsc::UnboundedSender<Fetched>,
) {
    let now = crate::import::unix_now();
    let keys: Vec<String> = follows.iter().map(Follow::key).collect();
    let today = now.div_euclid(DAY);
    let days = today - BACK_DAYS..today + AHEAD_DAYS + 1;
    let mut plan: Vec<(usize, Request)> = Vec::new();
    {
        let conn = locked(writer);
        if let Err(e) = store::prune_listed(&conn, &keys, now - BACK_DAYS * DAY) {
            log::error!("pruning schedules: {e}");
        }
        let sports: Vec<(String, &str)> = follows.iter().map(|f| (f.key(), f.sport())).collect();
        if let Err(e) = store::set_followed_sports(&conn, &sports) {
            log::error!("saving schedules: {e}");
        }
        // Sessions from the guide fetch nothing: stored here so the
        // rematch builds them (ticket 17).
        for f in follows.iter().filter(|f| f.source.name() == guide::NAME) {
            if let Some(c) = f.known()
                && let Err(e) = store::follow_unfetched(&conn, &f.key(), c)
            {
                log::error!("saving schedules: {e}");
            }
        }
        for (i, f) in follows.iter().enumerate() {
            for r in f.source.requests(f.id, days.clone()) {
                let fetched = store::listed_fetched(&conn, &r.url).unwrap_or_else(|e| {
                    log::error!("reading schedules: {e}");
                    None
                });
                if due(fetched, r.until, now) {
                    plan.push((i, r));
                }
            }
        }
    }
    // Ahead first, soonest first; then back, latest first.
    plan.sort_by_key(|(_, r)| {
        if r.until > now {
            (0, r.until)
        } else {
            (1, -r.until)
        }
    });
    let ahead = plan.iter().filter(|(_, r)| r.until > now).count();
    // Backing off: nothing this pass. The gap after the last request alone
    // (a pass restarted by a save) is waited out below.
    if gate.next_at > Instant::now() + limits.min_gap {
        plan.clear();
    }
    // Per followed competition, its requests in this pass that are left
    // or failed: one that all answered clears its error, and no later
    // day's answer hides an earlier day's failure.
    let mut left = vec![0usize; follows.len()];
    for (i, _) in &plan {
        left[*i] += 1;
    }
    let mut failed = vec![false; follows.len()];
    let mut changed = false;
    for (n, (i, r)) in plan.iter().enumerate() {
        if n == ahead && changed {
            rematch(writer, tx);
            changed = false;
        }
        if stop() {
            break;
        }
        tokio::time::sleep_until(gate.next_at.into()).await;
        if stop() {
            break;
        }
        gate.next_at = Instant::now() + limits.min_gap;
        let f = follows[*i];
        let outcome = match get(r.url.clone()).await {
            Ok((status, body)) if status.is_success() => f.source.parse(&body),
            Ok((status, _)) => {
                if !gate.record(status, limits) {
                    // A definite no (a wrong id): asked again when due,
                    // not on every pass.
                    let conn = locked(writer);
                    let at = crate::import::unix_now();
                    if let Err(e) = store::listed_answered(&conn, &f.key(), &r.url, at) {
                        log::error!("saving schedule: {e}");
                    }
                }
                Err(format!("{} answered {status}", f.source.label()))
            }
            Err(e) => Err(format!("{} unreachable: {e}", f.source.label())),
        };
        let backing_off = gate.next_at > Instant::now() + limits.min_gap;
        let conn = locked(writer);
        let at = crate::import::unix_now();
        left[*i] -= 1;
        failed[*i] |= outcome.is_err();
        let saved = match outcome {
            Ok(listing) => {
                changed = true;
                store::save_listing(&conn, &f.key(), f.sport(), &r.url, &listing, at)
                    .map_err(|e| format!("saving schedule: {e}"))
            }
            Err(e) => {
                log::warn!("schedule {}: {e}", f.key());
                store::listed_failed(&conn, &f.key(), &e, at)
                    .map_err(|e| format!("saving schedule: {e}"))
            }
        };
        if let Err(e) = saved {
            log::error!("{e}");
        }
        drop(conn);
        if backing_off {
            break;
        }
    }
    {
        let conn = locked(writer);
        for (i, f) in follows.iter().enumerate() {
            let asked = plan.iter().any(|(j, _)| *j == i);
            if asked
                && left[i] == 0
                && !failed[i]
                && let Err(e) = store::listed_cleared(&conn, &f.key())
            {
                log::error!("saving schedule: {e}");
            }
        }
    }
    rematch(writer, tx);
}

/// The writer, which an import can hold for as long as its download takes.
/// The wait is announced to the runtime, so another thread polls the
/// network meanwhile: without that the download, and so the wait, may
/// never end.
fn locked(writer: &Writer) -> std::sync::MutexGuard<'_, rusqlite::Connection> {
    tokio::task::block_in_place(|| writer.lock().unwrap_or_else(|e| e.into_inner()))
}

/// Whether a request is due: never fetched, or not settled and fetched
/// [`FETCH_EVERY`] ago or more.
pub fn due(fetched: Option<i64>, until: i64, now: i64) -> bool {
    fetched.is_none_or(|t| t < until + SETTLE && now - t >= FETCH_EVERY)
}

/// Matches every provider's guide against the listed events and tells
/// the UI.
fn rematch(writer: &Writer, tx: &mpsc::UnboundedSender<Fetched>) {
    let conn = locked(writer);
    let now = crate::import::unix_now();
    let providers = store::provider_ids(&conn).unwrap_or_else(|e| {
        log::error!("reading providers: {e}");
        Vec::new()
    });
    for id in providers {
        if let Err(e) = store::match_listed(&conn, &id, now) {
            log::error!("matching schedules: {e}");
        }
    }
    let _ = tx.send(Fetched::Changed);
}

#[cfg(test)]
pub mod fake {
    //! A source for tests: its listing is set per URL, nothing fetches.

    use super::*;

    pub struct Fake;

    pub const CATALOGUE: [Competition; 1] = [Competition {
        id: "cup",
        short: "HC",
        name: "Harbour Cup",
        sport: "Football",
        kind: "",
    }];

    impl Source for Fake {
        fn name(&self) -> &'static str {
            "fake"
        }
        fn label(&self) -> &'static str {
            "Fake"
        }
        fn catalogue(&self) -> &'static [Competition] {
            &CATALOGUE
        }
        fn requests(&self, competition: &str, days: Range<i64>) -> Vec<Request> {
            days.map(|d| Request {
                url: format!("fake://{competition}/{d}"),
                until: (d + 1) * DAY,
            })
            .collect()
        }
        fn parse(&self, body: &[u8]) -> Result<Listing, String> {
            let events: Vec<(String, i64, String, String)> =
                serde_json::from_slice(body).map_err(|e| e.to_string())?;
            Ok(Listing {
                name: Some("Harbour Cup".into()),
                short: None,
                events: events
                    .into_iter()
                    .map(|(id, start, home, away)| Event {
                        id,
                        start,
                        title: format!("{home} v {away}"),
                        home: vec![home],
                        away: vec![away],
                    })
                    .collect(),
            })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Sports hub ticket 19: a catalogue entry's short code is its own;
    /// a hand-added one's is its answer's abbreviation when short, else
    /// its name's first letters, at most 5.
    #[test]
    fn short_codes() {
        assert_eq!(short_code("espn:soccer/uefa.champions", None, "x"), "UCL");
        assert_eq!(
            short_code(
                "espn:basketball/mens-college-basketball",
                Some("NCAAM"),
                "x"
            ),
            "NCAAM"
        );
        assert_eq!(
            short_code("espn:soccer/hbr.2", Some("hcl"), "Harbour"),
            "HCL"
        );
        // ESPN's football abbreviations are mostly names.
        assert_eq!(
            short_code(
                "espn:soccer/hbr.cup",
                Some("Harbour Cup"),
                "Northern Harbour Challenge Cup"
            ),
            "NHCC"
        );
        assert_eq!(
            short_code(
                "espn:soccer/hbr.3",
                None,
                "Coast and Isles Northern Premier League"
            ),
            "CAINP"
        );
        assert_eq!(short_code("espn:soccer/hbr.4", None, "soccer/hbr.4"), "SH");
    }

    /// Sports hub ticket 19: a hand-added entry's sport comes from its
    /// id's first segment, else it is `Other`.
    #[test]
    fn sports_of_entries() {
        assert_eq!(sport_of("espn:hockey/nhl"), "Ice Hockey");
        assert_eq!(sport_of("espn:soccer/hbr.1"), "Football");
        assert_eq!(sport_of("espn:football/hbr-league"), "American Football");
        assert_eq!(sport_of("espn:rugby/hbr"), OTHER);
        assert_eq!(sport_of("nowhere:x"), OTHER);
    }

    #[test]
    fn entries_name_a_source_and_its_id() {
        let f = Follow::parse("espn:soccer/eng.1").unwrap();
        assert_eq!(f.source.name(), "espn");
        assert_eq!(f.id, "soccer/eng.1");
        assert_eq!(f.key(), "espn:soccer/eng.1");
        assert_eq!(f.known().map(|c| c.name), Some("Premier League"));
        assert!(Follow::parse("soccer/eng.1").is_err());
        assert!(Follow::parse("espn:").is_err());
        assert!(Follow::parse("espn:soccer/eng.1?x=1").is_err());
        assert!(Follow::parse("espn:@host/x").is_err());
        assert!(Follow::parse("espn:../../x").is_err());
        assert!(Follow::parse("espn:soccer//eng.1").is_err());
        let e = Follow::parse("nope:x").err().unwrap();
        assert!(e.contains("sources: espn"), "{e}");
    }

    /// A source that fails: its competition says why, and what it
    /// listed before stays stored (ticket 16). No test fetches: the fake
    /// source answers from `get`.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_failed_fetch_keeps_the_stored_events() {
        let dir = tempfile::tempdir().unwrap();
        let conn = store::open(&dir.path().join("v.db")).unwrap();
        let writer: Writer = std::sync::Arc::new(std::sync::Mutex::new(conn));
        let follows = [Follow {
            source: &fake::Fake,
            id: "cup",
        }];
        let limits = Limits {
            min_gap: Duration::ZERO,
            ..SPEC_LIMITS
        };
        let (tx, mut rx) = mpsc::unbounded_channel();
        let now = crate::import::unix_now();
        let today = format!("fake://cup/{}", now.div_euclid(DAY));
        let body = serde_json::to_vec(&[("1", now + 3600, "Northwind Rovers", "Juniper Athletic")])
            .unwrap();
        let asked = std::sync::Mutex::new(Vec::new());
        let ok = |url: String| -> Got {
            asked.lock().unwrap().push(url.clone());
            let body = if url == today {
                body.clone()
            } else {
                b"[]".to_vec()
            };
            Box::pin(async move { Ok((StatusCode::OK, body)) })
        };
        let mut gate = Gate::new();
        pass(&writer, &follows, &ok, &|| false, &mut gate, &limits, &tx).await;
        // Today first, then the days ahead, then back: 13 days.
        let asked = asked.into_inner().unwrap();
        assert_eq!(asked.len(), (BACK_DAYS + AHEAD_DAYS + 1) as usize);
        assert_eq!(asked[0], today);
        assert_eq!(rx.try_recv(), Ok(Fetched::Changed));
        let status = |w: &Writer| store::followed_status(&w.lock().unwrap()).unwrap();
        let s = &status(&writer)[0];
        assert_eq!(
            (s.follow.as_str(), s.events, &s.error),
            ("fake:cup", 1, &None)
        );
        assert_eq!(s.name.as_deref(), Some("Harbour Cup"));
        // Its sport, the hub's section (ticket 19).
        let sport = |w: &Writer| -> Option<String> {
            w.lock()
                .unwrap()
                .query_row("SELECT sport FROM followed", [], |r| r.get(0))
                .unwrap()
        };
        assert_eq!(sport(&writer).as_deref(), Some("Football"));

        // Due again; the source is down. A sport not stored (a database
        // from before migration 41) is set all the same.
        writer
            .lock()
            .unwrap()
            .execute_batch("UPDATE followed SET sport = NULL")
            .unwrap();
        writer
            .lock()
            .unwrap()
            .execute(
                "UPDATE listed_fetch SET fetched = fetched - ?1",
                [FETCH_EVERY],
            )
            .unwrap();
        let down = |_: String| -> Got { Box::pin(async { Err("connection refused".into()) }) };
        pass(&writer, &follows, &down, &|| false, &mut gate, &limits, &tx).await;
        assert_eq!(sport(&writer).as_deref(), Some("Football"));
        let s = &status(&writer)[0];
        assert_eq!(s.events, 1);
        let (error, _) = s.error.as_ref().unwrap();
        assert_eq!(error, "Fake unreachable: connection refused");

        // Today fails, the other days answer: the failure still shows.
        let today_down = |url: String| -> Got {
            let fails = url == today;
            Box::pin(async move {
                if fails {
                    Err("timed out".into())
                } else {
                    Ok((StatusCode::OK, b"[]".to_vec()))
                }
            })
        };
        pass(
            &writer,
            &follows,
            &today_down,
            &|| false,
            &mut gate,
            &limits,
            &tx,
        )
        .await;
        let (error, _) = status(&writer)[0].error.clone().unwrap();
        assert_eq!(error, "Fake unreachable: timed out");
        // Today, still due, answers: the error goes.
        let up = |url: String| -> Got {
            let body = if url == today {
                body.clone()
            } else {
                b"[]".to_vec()
            };
            Box::pin(async move { Ok((StatusCode::OK, body)) })
        };
        pass(&writer, &follows, &up, &|| false, &mut gate, &limits, &tx).await;
        assert_eq!(status(&writer)[0].error, None);

        // A 503 backs off and ends the pass at its first request.
        writer
            .lock()
            .unwrap()
            .execute(
                "UPDATE listed_fetch SET fetched = fetched - ?1",
                [FETCH_EVERY],
            )
            .unwrap();
        let count = std::sync::atomic::AtomicUsize::new(0);
        let busy = |_: String| -> Got {
            count.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            Box::pin(async { Ok((StatusCode::SERVICE_UNAVAILABLE, Vec::new())) })
        };
        pass(&writer, &follows, &busy, &|| false, &mut gate, &limits, &tx).await;
        assert_eq!(count.load(std::sync::atomic::Ordering::Relaxed), 1);
        assert_eq!(status(&writer)[0].events, 1);

        // No longer followed: its events go.
        pass(
            &writer,
            &[],
            &busy,
            &|| false,
            &mut Gate::new(),
            &limits,
            &tx,
        )
        .await;
        assert!(status(&writer).is_empty());
    }

    /// A change to the followed list ends a pass before its next request
    /// (ticket 16): the new list does not wait for the old one's days.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_pass_stops_when_asked() {
        let dir = tempfile::tempdir().unwrap();
        let conn = store::open(&dir.path().join("v.db")).unwrap();
        let writer: Writer = std::sync::Arc::new(std::sync::Mutex::new(conn));
        let follows = [Follow {
            source: &fake::Fake,
            id: "cup",
        }];
        let limits = Limits {
            min_gap: Duration::ZERO,
            ..SPEC_LIMITS
        };
        let (tx, _rx) = mpsc::unbounded_channel();
        let asked = std::sync::atomic::AtomicUsize::new(0);
        let get = |_: String| -> Got {
            asked.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            Box::pin(async { Ok((StatusCode::OK, b"[]".to_vec())) })
        };
        let stop = || asked.load(std::sync::atomic::Ordering::Relaxed) >= 2;
        pass(
            &writer,
            &follows,
            &get,
            &stop,
            &mut Gate::new(),
            &limits,
            &tx,
        )
        .await;
        assert_eq!(asked.load(std::sync::atomic::Ordering::Relaxed), 2);
        // The next pass, started inside the gap after the last request,
        // waits the gap out and asks only what is left.
        asked.store(0, std::sync::atomic::Ordering::Relaxed);
        let limits = Limits {
            min_gap: Duration::from_millis(10),
            ..SPEC_LIMITS
        };
        let mut gate = Gate::new();
        gate.next_at = Instant::now() + limits.min_gap;
        pass(&writer, &follows, &get, &|| false, &mut gate, &limits, &tx).await;
        assert_eq!(
            asked.load(std::sync::atomic::Ordering::Relaxed),
            (BACK_DAYS + AHEAD_DAYS + 1 - 2) as usize
        );
    }

    /// An answer that lands while an import holds the writer waits for it
    /// without stopping the import's own download. Blocking the thread that
    /// polls the network left nothing to poll it, until something outside
    /// woke another thread (refresh stalls ticket 01).
    #[test]
    fn an_answer_during_an_import_does_not_stall_it() {
        use crate::fake_xtream::{self, FakeXtream, Reply};
        // The server on a runtime of its own, so it wakes none of the
        // app's threads.
        let server = tokio::runtime::Runtime::new().unwrap();
        let fake = server.block_on(FakeXtream::start_with(|target| {
            let (status, body) = fake_xtream::active(target);
            let slow = fake_xtream::action(target) == "get_live_streams";
            Reply {
                status,
                body: body.into_bytes(),
                delay: Duration::from_millis(if slow { 1000 } else { 0 }),
            }
        }));
        let limits = Limits {
            min_gap: Duration::ZERO,
            ..SPEC_LIMITS
        };
        let dir = tempfile::tempdir().unwrap();
        let conn = store::open(&dir.path().join("v.db")).unwrap();
        let writer: Writer = std::sync::Arc::new(std::sync::Mutex::new(conn));

        let app = tokio::runtime::Runtime::new().unwrap();
        let (done, finished) = std::sync::mpsc::channel();
        let (schedule_writer, schedule_done) = (writer.clone(), done.clone());
        app.spawn(async move {
            let follows = [Follow {
                source: &fake::Fake,
                id: "cup",
            }];
            // Lands while the import waits for its list.
            let get = |_: String| -> Got {
                Box::pin(async {
                    tokio::time::sleep(Duration::from_millis(400)).await;
                    Ok((StatusCode::OK, b"[]".to_vec()))
                })
            };
            let (tx, _rx) = mpsc::unbounded_channel();
            let (asked, mut gate) = (std::sync::atomic::AtomicUsize::new(0), Gate::new());
            let stop = || asked.fetch_add(1, std::sync::atomic::Ordering::Relaxed) >= 2;
            pass(
                &schedule_writer,
                &follows,
                &get,
                &stop,
                &mut gate,
                &limits,
                &tx,
            )
            .await;
            schedule_done.send("schedule").unwrap();
        });
        let provider = fake.provider();
        app.spawn(async move {
            tokio::time::sleep(Duration::from_millis(50)).await;
            let client = crate::xtream::Client::with_limits(provider.clone(), limits);
            let n = crate::import::channels(&client, &writer, &provider, "ts").await;
            assert_eq!(n, Ok(2));
            done.send("import").unwrap();
        });
        let within = Duration::from_secs(5);
        let ended = [finished.recv_timeout(within), finished.recv_timeout(within)];
        // Not dropped, which would wait for a blocked thread.
        app.shutdown_background();
        assert_eq!(ended, [Ok("import"), Ok("schedule")]);
    }

    #[test]
    fn a_request_is_due_until_settled() {
        let now = 100 * DAY;
        assert!(due(None, now + DAY, now));
        // Ahead: again after FETCH_EVERY.
        assert!(!due(Some(now - 60), now + DAY, now));
        assert!(due(Some(now - FETCH_EVERY), now + DAY, now));
        // A past day fetched SETTLE after it ended: never again.
        assert!(!due(Some(now - 5 * DAY + SETTLE), now - 5 * DAY, now));
        // One fetched before it settled: once more.
        assert!(due(Some(now - 5 * DAY + 60), now - 5 * DAY, now));
    }
}
