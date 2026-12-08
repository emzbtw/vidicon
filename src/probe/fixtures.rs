//! `--probe-fixtures [url-or-path] [--poll]` (`devtools` only, sports hub
//! ticket 01): how fixtures look in a guide feed, before the import is
//! built to detect them. Streams the feed once, gzip, xz or plain, and
//! prints counts only: fixture-like titles by pattern, the same patterns
//! in sub-titles and descriptions, title shapes, categories, duplicates
//! across channels, fixtures per day and programme lengths. With no
//! source it reads the active M3U provider's header feeds from the
//! database and calls them `feed 1`, `feed 2`, so their URLs, which can
//! hold the account's password, stay off the command line. `--poll` then
//! fetches each feed every [`EVERY`] for about 9 h with conditional
//! requests and prints one line per poll: when the feed changed and what
//! the change did to its fixtures. Never URLs, hosts, validator values,
//! titles, competitions or channel names, so the output can be pasted
//! anywhere.

use crate::config::{self, Source};
use crate::import::{ChunkReader, unix_now, xmltv_time};
use crate::store;
use crate::xtream::{http, redact};
use quick_xml::events::Event;
use reqwest::Url;
use reqwest::header::{ETAG, IF_MODIFIED_SINCE, IF_NONE_MATCH, LAST_MODIFIED};
use std::collections::{HashMap, HashSet};
use std::hash::{DefaultHasher, Hasher};
use std::io::{BufReader, Read};
use std::time::Duration;
use tokio::sync::mpsc;

/// How often `--poll` fetches each feed, and how many times.
const EVERY: Duration = Duration::from_secs(30 * 60);
const POLLS: usize = 18;

/// Title patterns, lowercased, each counted alone.
const PATTERNS: [&str; 4] = [" v ", " vs ", " vs. ", " @ "];
/// Category words counted as sport-like.
pub(super) const SPORTY: [&str; 18] = [
    "sport",
    "football",
    "soccer",
    "basketball",
    "baseball",
    "hockey",
    "rugby",
    "cricket",
    "tennis",
    "golf",
    "boxing",
    "mma",
    "racing",
    "motor",
    "darts",
    "snooker",
    "cycling",
    "nfl",
];

pub async fn run(source: Option<String>, poll: bool) -> Result<(), String> {
    let feeds: Vec<(String, String)> = match source {
        Some(s) => vec![("feed".into(), s)],
        None => active_feeds()?
            .into_iter()
            .enumerate()
            .map(|(i, url)| (format!("feed {}", i + 1), url))
            .collect(),
    };
    let is_url = |s: &str| Url::parse(s).is_ok_and(|u| matches!(u.scheme(), "http" | "https"));
    if poll && !feeds.iter().all(|(_, s)| is_url(s)) {
        return Err("--poll needs a URL, not a path".into());
    }
    let mut seen = Vec::new();
    for (label, source) in &feeds {
        let now = unix_now();
        let t = std::time::Instant::now();
        let got = match Url::parse(source) {
            Ok(url) if matches!(url.scheme(), "http" | "https") => fetch(url, None).await,
            _ => match std::fs::File::open(source) {
                Ok(file) => tokio::task::spawn_blocking(move || scan(file))
                    .await
                    .map_err(|e| format!("scan task failed: {e}"))?
                    .map(|f| Fetched::Body(Default::default(), Box::new(f))),
                Err(e) => Err(e.to_string()),
            },
        };
        match got {
            Ok(Fetched::Body(head, feed)) => {
                print_feed(label, &head, &feed, now, t.elapsed().as_secs_f64());
                seen.push(Some((head, feed, now)));
            }
            Ok(Fetched::NotModified) => unreachable!("no validators were sent"),
            Err(e) => {
                println!("{label}: {}", redact(&e));
                seen.push(None);
            }
        }
    }
    if poll {
        let feeds = feeds
            .into_iter()
            .filter_map(|(l, s)| Some((l, Url::parse(&s).ok()?)))
            .collect();
        self::poll(feeds, seen, EVERY, POLLS).await;
    }
    Ok(())
}

/// The header feeds of the provider the app would start on, which must be
/// an M3U one.
fn active_feeds() -> Result<Vec<String>, String> {
    let path = config::credentials_path(None);
    let providers = config::load_credentials(&path).map_err(|s| s.message(&path))?;
    let settings = config::load_settings(&config::settings_path())?;
    let db = store::open_reader(&config::database_path()).map_err(|e| e.to_string())?;
    let last = store::last_provider(&db).map_err(|e| e.to_string())?;
    let provider = &providers[config::start_provider(&providers, &settings, last.as_deref())?];
    if provider.source != Source::M3u {
        return Err(
            "the active provider is not an M3U one: switch to it in the app, or give a feed".into(),
        );
    }
    let feeds = store::playlist_guides(&db, &provider.id).map_err(|e| e.to_string())?;
    if feeds.is_empty() {
        return Err("the active provider's playlist names no guide feeds: run the app once".into());
    }
    Ok(feeds)
}

/// What a response's head said: validators present, their values kept for
/// the next request and never printed.
#[derive(Default)]
struct Head {
    etag: Option<String>,
    last_modified: Option<String>,
}

enum Fetched {
    Body(Head, Box<Feed>),
    NotModified,
}

/// Streams the feed through [`scan`], conditionally when `since` has
/// validators. Errors carry no URL.
async fn fetch(url: Url, since: Option<&Head>) -> Result<Fetched, String> {
    let mut req = http().get(url);
    if let Some(h) = since {
        if let Some(e) = &h.etag {
            req = req.header(IF_NONE_MATCH, e);
        }
        if let Some(m) = &h.last_modified {
            req = req.header(IF_MODIFIED_SINCE, m);
        }
    }
    let mut resp = req.send().await.map_err(|e| e.without_url().to_string())?;
    let status = resp.status();
    if status == reqwest::StatusCode::NOT_MODIFIED {
        return Ok(Fetched::NotModified);
    }
    if !status.is_success() {
        return Err(format!("HTTP {status}"));
    }
    let header = |name| {
        resp.headers()
            .get(name)
            .and_then(|v: &reqwest::header::HeaderValue| v.to_str().ok())
            .map(str::to_owned)
    };
    let head = Head {
        etag: header(ETAG),
        last_modified: header(LAST_MODIFIED),
    };
    let (tx, rx) = mpsc::channel(8);
    let job = tokio::task::spawn_blocking(move || scan(ChunkReader::new(rx)));
    let streamed = async {
        while let Some(chunk) = resp.chunk().await? {
            if tx.send(Ok(chunk)).await.is_err() {
                break;
            }
        }
        Ok::<_, reqwest::Error>(())
    }
    .await
    .map_err(|e| e.without_url().to_string());
    if let Err(e) = &streamed {
        let _ = tx.send(Err(e.clone())).await;
    }
    drop(tx);
    let scanned = job.await.map_err(|e| format!("scan task failed: {e}"))?;
    streamed?;
    Ok(Fetched::Body(head, Box::new(scanned?)))
}

/// A fixture-like programme. Titles are kept to compare polls and find
/// duplicates, never printed.
#[derive(Clone)]
struct Fixture {
    channel: String,
    /// Lowercased, spaces collapsed.
    plain: String,
    /// [`Self::plain`] with `vs` and `vs.` as `v`.
    folded: String,
    start: i64,
    stop: i64,
}

#[derive(Default)]
struct Feed {
    /// A hash of the unpacked XML, to tell a changed body from the same one.
    hash: u64,
    /// `<tv date>`: absent, or present and parsed or not.
    tv_date: Option<Option<i64>>,
    programmes: usize,
    /// Per pattern of [`PATTERNS`], titles, sub-titles and descriptions
    /// with it.
    title: [usize; PATTERNS.len()],
    sub_title: [usize; PATTERNS.len()],
    desc: [usize; PATTERNS.len()],
    with_sub_title: usize,
    /// Fixture-like by sub-title or description and not by title.
    only_sub_title: usize,
    only_desc: usize,
    /// Of fixture-like titles: a prefix before `:` or `|`, a clock time, a
    /// trailing bracketed tag, the word `live`.
    prefixed: usize,
    timed: usize,
    tagged: usize,
    live: usize,
    /// Of fixture-like titles: ` @ ` before a digit (a time, not a
    /// venue), and those fixture-like only that way.
    at_time: usize,
    at_time_only: usize,
    with_category: usize,
    categories: HashSet<String>,
    /// Fixture-like titles with a sport-like category, and sport-like
    /// programmes whose title is not fixture-like.
    fixture_sporty: usize,
    sporty_not_fixture: usize,
    fixtures: Vec<Fixture>,
    /// Every programme's length in minutes, for the median.
    lengths: Vec<i64>,
}

fn pattern_hits(lower: &str) -> [bool; PATTERNS.len()] {
    PATTERNS.map(|p| lower.contains(p))
}

fn collapse(s: &str) -> String {
    s.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

/// `plain` with ` vs. ` and ` vs ` as ` v `, so `A v B` and `A vs B`
/// match.
fn fold(plain: &str) -> String {
    plain.replace(" vs. ", " v ").replace(" vs ", " v ")
}

/// A clock time such as `19:45`, `19.45` or `7.45pm` in `s`.
fn has_time(s: &str) -> bool {
    let b = s.as_bytes();
    (1..b.len().saturating_sub(2)).any(|i| {
        matches!(b[i], b':' | b'.' | b'h')
            && b[i - 1].is_ascii_digit()
            && b[i + 1].is_ascii_digit()
            && b[i + 2].is_ascii_digit()
            && b.get(i + 3).is_none_or(|c| !c.is_ascii_digit())
    })
}

/// Which text is being collected.
#[derive(PartialEq, Clone, Copy)]
enum Field {
    Other,
    Title,
    SubTitle,
    Desc,
    Category,
}

/// One programme's collected text.
#[derive(Default)]
struct Prog {
    channel: String,
    start: Option<i64>,
    stop: Option<i64>,
    title: Option<String>,
    sub_title: Option<String>,
    desc: Option<String>,
    categories: Vec<String>,
}

/// Pull-parses a whole XMLTV body, gzip, xz or plain, into counts. Holds
/// only fixture-like programmes and the distinct categories.
fn scan(body: impl Read) -> Result<Feed, String> {
    let inner = crate::import::unpacked(body).map_err(|e| e.to_string())?;
    let mut hasher = DefaultHasher::new();
    let src = BufReader::with_capacity(64 * 1024, Hashing(inner, &mut hasher));
    let mut feed = Feed::default();
    let mut reader = quick_xml::Reader::from_reader(src);
    let mut buf = Vec::new();
    let mut prog: Option<Prog> = None;
    let (mut field, mut text) = (Field::Other, String::new());
    let mut complete = false;
    loop {
        let event = reader.read_event_into(&mut buf).map_err(|e| match e {
            quick_xml::Error::Io(e) => format!("feed interrupted: {e}"),
            _ => format!("invalid XMLTV at byte {}", reader.error_position()),
        })?;
        match event {
            Event::Start(e) => match (e.name().as_ref(), &prog) {
                ("tv", _) => {
                    for a in e.attributes().flatten() {
                        if a.key.as_ref() == "date" {
                            let v = a.normalized_value(quick_xml::XmlVersion::Implicit1_0);
                            feed.tv_date = Some(v.ok().and_then(|v| tv_date(&v)));
                        }
                    }
                }
                ("programme", _) => {
                    let mut p = Prog::default();
                    for a in e.attributes().flatten() {
                        let Ok(v) = a.normalized_value(quick_xml::XmlVersion::Implicit1_0) else {
                            continue;
                        };
                        match a.key.as_ref() {
                            "channel" => p.channel = v.into_owned(),
                            "start" => p.start = xmltv_time(&v),
                            "stop" => p.stop = xmltv_time(&v),
                            _ => {}
                        }
                    }
                    prog = Some(p);
                }
                ("title", Some(p)) if p.title.is_none() => field = Field::Title,
                ("sub-title", Some(p)) if p.sub_title.is_none() => field = Field::SubTitle,
                ("desc", Some(p)) if p.desc.is_none() => field = Field::Desc,
                ("category", Some(_)) => field = Field::Category,
                _ => {}
            },
            Event::Text(t) if field != Field::Other => text.push_str(&t.xml10_content()),
            Event::CData(t) if field != Field::Other => text.push_str(&t.xml10_content()),
            Event::GeneralRef(r) if field != Field::Other => match r.resolve_char_ref() {
                Ok(Some(c)) => text.push(c),
                _ => {
                    if let Some(s) = quick_xml::escape::resolve_predefined_entity(&r) {
                        text.push_str(s);
                    }
                }
            },
            Event::End(e) => match e.name().as_ref() {
                "title" | "sub-title" | "desc" | "category" if field != Field::Other => {
                    let value = collapse(&text);
                    text.clear();
                    if let Some(p) = &mut prog {
                        match field {
                            Field::Title => p.title = Some(value),
                            Field::SubTitle => p.sub_title = Some(value),
                            Field::Desc => p.desc = Some(value),
                            Field::Category if !value.is_empty() => p.categories.push(value),
                            _ => {}
                        }
                    }
                    field = Field::Other;
                }
                "programme" => {
                    if let Some(p) = prog.take() {
                        count(&mut feed, p);
                    }
                }
                "tv" => complete = true,
                _ => {}
            },
            Event::Eof => break,
            _ => {}
        }
        buf.clear();
    }
    if !complete {
        return Err("feed incomplete: no closing </tv>".into());
    }
    drop(reader);
    feed.hash = hasher.finish();
    Ok(feed)
}

/// `<tv date>`: XMLTV time, or a bare `YYYYMMDD`.
fn tv_date(v: &str) -> Option<i64> {
    xmltv_time(v).or_else(|| {
        let v = v.trim();
        (v.len() == 8).then(|| xmltv_time(&format!("{v}0000")))?
    })
}

/// A `Read` that hashes what passes through it.
struct Hashing<'a, R>(R, &'a mut DefaultHasher);

impl<R: Read> Read for Hashing<'_, R> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        let k = self.0.read(buf)?;
        // `write`, not `hash`: a slice's hash adds its length, so the
        // same body read in other chunks would hash differently.
        self.1.write(&buf[..k]);
        Ok(k)
    }
}

fn count(feed: &mut Feed, p: Prog) {
    let (Some(start), Some(stop), Some(title)) = (p.start, p.stop, p.title) else {
        return;
    };
    if stop <= start || title.is_empty() || p.channel.is_empty() {
        return;
    }
    feed.programmes += 1;
    feed.lengths.push((stop - start) / 60);
    let in_title = pattern_hits(&title);
    let is_fixture = in_title.contains(&true);
    let add = |n: &mut [usize; PATTERNS.len()], hits: [bool; PATTERNS.len()]| {
        for (n, h) in n.iter_mut().zip(hits) {
            *n += usize::from(h);
        }
    };
    add(&mut feed.title, in_title);
    if let Some(s) = &p.sub_title {
        feed.with_sub_title += 1;
        let hits = pattern_hits(s);
        add(&mut feed.sub_title, hits);
        feed.only_sub_title += usize::from(!is_fixture && hits.contains(&true));
    }
    if let Some(d) = &p.desc {
        let hits = pattern_hits(d);
        add(&mut feed.desc, hits);
        feed.only_desc += usize::from(!is_fixture && hits.contains(&true));
    }
    let sporty = p
        .categories
        .iter()
        .any(|c| SPORTY.iter().any(|w| c.contains(w)));
    if !p.categories.is_empty() {
        feed.with_category += 1;
    }
    feed.categories.extend(p.categories);
    if !is_fixture {
        feed.sporty_not_fixture += usize::from(sporty);
        return;
    }
    feed.fixture_sporty += usize::from(sporty);
    let first = PATTERNS
        .iter()
        .filter_map(|p| title.find(p))
        .min()
        .unwrap_or(0);
    feed.prefixed += usize::from(title[..first].contains([':', '|']));
    feed.timed += usize::from(has_time(&title));
    feed.tagged += usize::from(title.ends_with([')', ']']));
    feed.live += usize::from(
        title
            .split(|c: char| !c.is_alphanumeric())
            .any(|w| w == "live"),
    );
    let at_time = title
        .match_indices(" @ ")
        .any(|(i, _)| title[i + 3..].starts_with(|c: char| c.is_ascii_digit()));
    feed.at_time += usize::from(at_time);
    let other = PATTERNS.iter().zip(in_title).any(|(p, h)| h && *p != " @ ");
    feed.at_time_only += usize::from(at_time && !other);
    feed.fixtures.push(Fixture {
        channel: p.channel,
        folded: fold(&title),
        plain: title,
        start,
        stop,
    });
}

/// Per cent of `n` in `of`, rounded.
fn pct(n: usize, of: usize) -> String {
    if of == 0 {
        "-".into()
    } else {
        format!("{:.0} %", n as f64 * 100.0 / of as f64)
    }
}

/// `xs`'s value at quantile `q` after sorting.
fn quantile(xs: &mut [i64], q: f64) -> i64 {
    if xs.is_empty() {
        return 0;
    }
    xs.sort_unstable();
    xs[((xs.len() - 1) as f64 * q).round() as usize]
}

fn print_feed(label: &str, head: &Head, feed: &Feed, now: i64, secs: f64) {
    let present = |b: bool| if b { "present" } else { "absent" };
    let tv = match feed.tv_date {
        None => "absent".into(),
        Some(None) => "present, not a time".into(),
        Some(Some(t)) => format!("present, {} min before now", (now - t) / 60),
    };
    println!(
        "{label}: read in {secs:.1} s; ETag {}, Last-Modified {}{}, <tv date> {tv}",
        present(head.etag.is_some()),
        present(head.last_modified.is_some()),
        head.last_modified
            .as_deref()
            .and_then(http_date)
            .map(|t| format!(" ({} min before now)", (now - t) / 60))
            .unwrap_or_default(),
    );
    let n = feed.programmes;
    let fixtures = feed.fixtures.len();
    let per = |c: [usize; PATTERNS.len()]| {
        PATTERNS
            .iter()
            .zip(c)
            .map(|(p, n)| format!("'{}' {n}", p.trim()))
            .collect::<Vec<_>>()
            .join(", ")
    };
    println!(
        "  programmes {n}; fixture-like titles {fixtures} ({}): {}",
        pct(fixtures, n),
        per(feed.title)
    );
    println!(
        "  sub-titles on {n2} programmes: {}; fixture-like there and not in the title {}",
        per(feed.sub_title),
        feed.only_sub_title,
        n2 = feed.with_sub_title
    );
    println!(
        "  descriptions: {}; fixture-like there and not in the title {}",
        per(feed.desc),
        feed.only_desc
    );
    println!(
        "  fixture titles: prefix before ':' or '|' {}, a clock time {}, a trailing bracketed tag {}, the word 'live' {}; '@' before a digit {}, fixture-like only that way {}",
        feed.prefixed, feed.timed, feed.tagged, feed.live, feed.at_time, feed.at_time_only
    );
    println!(
        "  categories: on {} programmes ({}), {} distinct; fixture titles with a sport-like one {} ({}); sport-like programmes without a fixture title {}",
        feed.with_category,
        pct(feed.with_category, n),
        feed.categories.len(),
        feed.fixture_sporty,
        pct(feed.fixture_sporty, fixtures),
        feed.sporty_not_fixture
    );

    let groups = |key: fn(&Fixture) -> &str| {
        let mut by: HashMap<(&str, i64), HashSet<&str>> = HashMap::new();
        for f in &feed.fixtures {
            by.entry((key(f), f.start)).or_default().insert(&f.channel);
        }
        by
    };
    let plain = groups(|f| &f.plain);
    let folded = groups(|f| &f.folded);
    let multi =
        |g: &HashMap<(&str, i64), HashSet<&str>>| g.values().filter(|c| c.len() > 1).count();
    let most = folded.values().map(HashSet::len).max().unwrap_or(0);
    let wide = folded.values().filter(|c| c.len() >= 10).count();
    println!(
        "  duplicates: {} rows from {fixtures} fixtures; {} on 2+ channels by title, {} once 'v' and 'vs' are alike; {wide} on 10+ channels, at most {most} for one",
        folded.len(),
        multi(&plain),
        multi(&folded)
    );

    let (mut days, mut live) = ([0usize; 9], 0);
    let mut rows = HashSet::new();
    for f in &feed.fixtures {
        let (start, stop) = (f.start, f.stop);
        if !rows.insert((&f.folded, start)) {
            continue;
        }
        if stop <= now {
            days[0] += 1;
        } else if start <= now {
            live += 1;
        } else {
            days[(1 + (start - now) / 86_400).min(8) as usize] += 1;
        }
    }
    println!(
        "  rows by start: ended {}, live {live}, next 24 h {}, then per day {}, later {}",
        days[0],
        days[1],
        days[2..8]
            .iter()
            .map(usize::to_string)
            .collect::<Vec<_>>()
            .join(" "),
        days[8]
    );
    let mut lengths: Vec<i64> = feed
        .fixtures
        .iter()
        .map(|f| (f.stop - f.start) / 60)
        .collect();
    let mut all = feed.lengths.clone();
    println!(
        "  length, min: fixtures median {}, 10th-90th {}-{}; all programmes median {}",
        quantile(&mut lengths, 0.5),
        quantile(&mut lengths, 0.1),
        quantile(&mut lengths, 0.9),
        quantile(&mut all, 0.5)
    );
}

/// An IMF-fixdate (`Sun, 06 Nov 1994 08:49:37 GMT`) as Unix seconds.
fn http_date(s: &str) -> Option<i64> {
    let p: Vec<&str> = s.split_whitespace().collect();
    let [_, d, mon, y, hms, "GMT"] = p[..] else {
        return None;
    };
    const MONTHS: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    let m = MONTHS.iter().position(|m| *m == mon)? as i64 + 1;
    let t: Vec<i64> = hms
        .split(':')
        .map(|n| n.parse().ok())
        .collect::<Option<_>>()?;
    let [h, mi, se] = t[..] else {
        return None;
    };
    let days = crate::import::days_from_civil(y.parse().ok()?, m, d.parse().ok()?);
    Some(days * 86_400 + h * 3600 + mi * 60 + se)
}

/// `t` as `HH:MM` UTC.
fn clock(t: i64) -> String {
    let s = t.rem_euclid(86_400);
    format!("{:02}:{:02}", s / 3600, s % 3600 / 60)
}

/// What one change did to the fixtures: new, gone before they ended, gone
/// after, and moved to another start on the same channel.
#[derive(Debug, PartialEq)]
struct Change {
    added: usize,
    dropped: usize,
    ended: usize,
    retimed: usize,
}

fn diff(old: &[Fixture], new: &[Fixture], now: i64) -> Change {
    let key = |f: &Fixture| (f.channel.clone(), f.folded.clone(), f.start);
    let olds: HashMap<_, i64> = old.iter().map(|f| (key(f), f.stop)).collect();
    let news: HashSet<_> = new.iter().map(key).collect();
    // Per channel and title: starts added, and starts dropped before
    // they ended. Each added one pairs with a dropped one as a retime.
    let mut moves: HashMap<(&str, &str), (usize, usize)> = HashMap::new();
    let mut ended = 0;
    for (c, t, _) in news.iter().filter(|k| !olds.contains_key(*k)) {
        moves.entry((c, t)).or_default().0 += 1;
    }
    for ((c, t, _), &stop) in olds.iter().filter(|(k, _)| !news.contains(*k)) {
        if stop <= now {
            ended += 1;
        } else {
            moves.entry((c, t)).or_default().1 += 1;
        }
    }
    let retimed = moves.values().map(|&(a, d)| a.min(d)).sum::<usize>();
    let (added, dropped) = moves
        .values()
        .fold((0, 0), |(a, d), &(x, y)| (a + x, d + y));
    Change {
        added: added - retimed,
        dropped: dropped - retimed,
        ended,
        retimed,
    }
}

/// Fetches each feed `polls` times, `every` apart, and prints one line per
/// fetch. `seen` is each feed's first fetch, if it worked.
async fn poll(
    feeds: Vec<(String, Url)>,
    mut seen: Vec<Option<(Head, Box<Feed>, i64)>>,
    every: Duration,
    polls: usize,
) {
    // The time each feed was last seen to change.
    let mut changed: Vec<Option<i64>> = vec![None; feeds.len()];
    println!(
        "polling every {} min, {polls} times; times are UTC",
        every.as_secs() / 60
    );
    for _ in 0..polls {
        tokio::time::sleep(every).await;
        for (i, (label, url)) in feeds.iter().enumerate() {
            let now = unix_now();
            let since = seen[i].as_ref().map(|(h, _, _)| h);
            let line = match fetch(url.clone(), since).await {
                Err(e) => redact(&e),
                Ok(Fetched::NotModified) => "not modified (304)".into(),
                Ok(Fetched::Body(head, feed)) => {
                    let line = describe(seen[i].as_ref(), &head, &feed, changed[i], now);
                    if seen[i].as_ref().is_none_or(|(_, f, _)| f.hash != feed.hash) {
                        changed[i] = Some(now);
                    }
                    seen[i] = Some((head, feed, now));
                    line
                }
            };
            println!("{} {label}: {line}", clock(now));
        }
    }
}

/// One poll's line for a body that came back whole.
fn describe(
    before: Option<&(Head, Box<Feed>, i64)>,
    head: &Head,
    feed: &Feed,
    last_change: Option<i64>,
    now: i64,
) -> String {
    let Some((_, old, _)) = before else {
        return format!("first body, {} fixtures", feed.fixtures.len());
    };
    if old.hash == feed.hash {
        return "same body (200)".into();
    }
    let since = |t: Option<i64>| t.map_or("-".into(), |t| format!("{:+} min", (t - now) / 60));
    let c = diff(&old.fixtures, &feed.fixtures, now);
    format!(
        "changed; previous change {}; Last-Modified {}, <tv date> {}; fixtures {} now, {} added, {} dropped before ending, {} ended, {} retimed",
        since(last_change),
        since(head.last_modified.as_deref().and_then(http_date)),
        since(feed.tv_date.flatten()),
        feed.fixtures.len(),
        c.added,
        c.dropped,
        c.ended,
        c.retimed
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fake_xtream::{FakeXtream, Reply, xmltv_stamp};
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};

    fn feed(progs: &[(&str, i64, i64, &str)]) -> String {
        let mut s = String::from(r#"<?xml version="1.0"?><tv date="20261205">"#);
        for (ch, a, b, title) in progs {
            s += &format!(
                r#"<programme start="{}" stop="{}" channel="{ch}"><title>{title}</title></programme>"#,
                xmltv_stamp(*a, 0),
                xmltv_stamp(*b, 0)
            );
        }
        s + "</tv>"
    }

    #[test]
    fn scan_counts_patterns_shapes_and_categories() {
        let now = 1_800_000_000;
        let xml = format!(
            r#"<tv>
            <programme start="{a}" stop="{b}" channel="one"><title>Coast League: Harbour v Summit (Live)</title><category>Sports</category><category>Football</category></programme>
            <programme start="{a}" stop="{b}" channel="two"><title>Coast League: Harbour  vs Summit (Live)</title><category>Football</category></programme>
            <programme start="{a}" stop="{b}" channel="three"><title>Redwood vs. Bluefin 19:45</title></programme>
            <programme start="{a}" stop="{b}" channel="three"><title>Cascade @ Willow</title><category>Sport</category></programme>
            <programme start="{a}" stop="{b}" channel="five"><title>Coast Darts @ 19:45</title></programme>
            <programme start="{a}" stop="{b}" channel="four"><title>Matchday</title><sub-title>Quarry v Lodestar</sub-title><desc>Pinnacle vs Vantage</desc><category>Sport</category></programme>
            <programme start="{a}" stop="{b}" channel="four"><title>News &amp; Weather</title><desc>Live from the coast v the hills</desc></programme>
            <programme start="{a}" stop="{a}" channel="four"><title>Broken v Times</title></programme>
            </tv>"#,
            a = xmltv_stamp(now + 3600, 0),
            b = xmltv_stamp(now + 3 * 3600, 0)
        );
        let f = scan(xml.as_bytes()).unwrap();
        assert_eq!(f.programmes, 7);
        assert_eq!(f.title, [1, 1, 1, 2]);
        assert_eq!(f.fixtures.len(), 5);
        assert_eq!((f.with_sub_title, f.sub_title), (1, [1, 0, 0, 0]));
        assert_eq!((f.only_sub_title, f.only_desc), (1, 2));
        assert_eq!((f.prefixed, f.timed, f.tagged, f.live), (2, 2, 2, 2));
        assert_eq!((f.at_time, f.at_time_only), (1, 1));
        assert_eq!((f.with_category, f.categories.len()), (4, 3));
        assert_eq!((f.fixture_sporty, f.sporty_not_fixture), (3, 1));
        assert_eq!(f.fixtures[0].folded, f.fixtures[1].folded);
        assert_ne!(f.fixtures[0].plain, f.fixtures[1].plain);
        assert_eq!(f.tv_date, None);
        assert!(scan(&xml.as_bytes()[..xml.len() - 6]).is_err());
    }

    #[test]
    fn helpers() {
        assert!(has_time("a v b 19:45") && has_time("7.30pm a v b") && !has_time("a v b 2026"));
        assert_eq!(
            http_date("Sun, 06 Nov 1994 08:49:37 GMT"),
            Some(784_111_777)
        );
        assert_eq!(tv_date("20261205"), xmltv_time("202612050000"));
        assert_eq!(clock(784_111_777), "08:49");
    }

    #[test]
    fn diff_tells_added_dropped_ended_and_retimed() {
        let f = |c: &str, t: &str, start: i64| Fixture {
            channel: c.into(),
            plain: t.into(),
            folded: t.into(),
            start,
            stop: start + 100,
        };
        let old = [
            f("a", "x v y", 0),
            f("a", "p v q", 1000),
            f("b", "x v y", 1000),
            f("b", "m v n", 1000),
        ];
        let new = [
            f("a", "p v q", 1000),
            f("b", "x v y", 1200),
            f("c", "new v one", 2000),
        ];
        let c = diff(&old, &new, 500);
        assert_eq!(
            c,
            Change {
                added: 1,
                dropped: 1,
                ended: 1,
                retimed: 1
            }
        );
    }

    #[test]
    fn the_hash_ignores_how_the_body_is_chunked() {
        /// Reads one byte at a time.
        struct Trickle<'a>(&'a [u8]);
        impl Read for Trickle<'_> {
            fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
                let Some((&b, rest)) = self.0.split_first() else {
                    return Ok(0);
                };
                (buf[0], self.0) = (b, rest);
                Ok(1)
            }
        }
        let body = feed(&[("one", 0, 60, "Harbour v Summit")]);
        let whole = scan(body.as_bytes()).unwrap().hash;
        assert_eq!(scan(Trickle(body.as_bytes())).unwrap().hash, whole);
        let other = feed(&[("one", 0, 60, "Harbour v Willow")]);
        assert_ne!(scan(other.as_bytes()).unwrap().hash, whole);
    }

    #[test]
    fn a_dropped_replay_is_not_a_retime() {
        let f = |start: i64| Fixture {
            channel: "a".into(),
            plain: "x v y".into(),
            folded: "x v y".into(),
            start,
            stop: start + 100,
        };
        // The same match twice on one channel; the later showing goes.
        let c = diff(&[f(1000), f(5000)], &[f(1000)], 0);
        assert_eq!((c.dropped, c.retimed, c.added), (1, 0, 0));
        // Both move: two retimes.
        let c = diff(&[f(1000), f(5000)], &[f(1100), f(5100)], 0);
        assert_eq!((c.dropped, c.retimed, c.added), (0, 2, 0));
    }

    #[tokio::test]
    async fn a_failed_fetch_names_no_credentials() {
        // Nothing listens on port 9; the URL holds Xtream-style credentials.
        for url in [
            "http://127.0.0.1:9/xmltv.php?username=alice&password=hunter2",
            "http://alice:hunter2@127.0.0.1:9/live/alice/hunter2/guide.xml",
        ] {
            let e = match fetch(Url::parse(url).unwrap(), None).await {
                Err(e) => redact(&e),
                Ok(_) => panic!("fetched"),
            };
            assert!(!e.contains("alice") && !e.contains("hunter2"), "{e}");
        }
    }

    #[tokio::test]
    async fn poll_sends_validators_and_sees_changes() {
        let now = unix_now();
        let hits = Arc::new(AtomicUsize::new(0));
        let conditional = Arc::new(AtomicUsize::new(0));
        let (h, c) = (hits.clone(), conditional.clone());
        let server = FakeXtream::start_head(move |head| {
            let n = h.fetch_add(1, Ordering::SeqCst);
            if head.to_ascii_lowercase().contains("if-none-match: \"v1\"") {
                c.fetch_add(1, Ordering::SeqCst);
                if n == 1 {
                    return (reply(304, ""), String::new());
                }
            }
            let body = if n == 0 {
                feed(&[("one", now + 60, now + 3600, "Harbour v Summit")])
            } else {
                feed(&[("one", now + 120, now + 3600, "Harbour v Summit")])
            };
            (reply(200, &body), "ETag: \"v1\"\r\n".into())
        })
        .await;
        let url = Url::parse(&format!("{}/guide.xml?password=hunter2", server.url())).unwrap();
        let Fetched::Body(head, first) = fetch(url.clone(), None).await.unwrap() else {
            panic!("no body");
        };
        assert!(head.etag.is_some() && head.last_modified.is_none());
        assert_eq!(first.tv_date, Some(tv_date("20261205")));
        poll(
            vec![("feed 1".into(), url)],
            vec![Some((head, first, now))],
            Duration::from_millis(10),
            2,
        )
        .await;
        assert_eq!(hits.load(Ordering::SeqCst), 3);
        assert_eq!(conditional.load(Ordering::SeqCst), 2);
    }

    fn reply(status: u16, body: &str) -> Reply {
        Reply {
            status,
            body: body.as_bytes().to_vec(),
            delay: Duration::ZERO,
        }
    }
}
