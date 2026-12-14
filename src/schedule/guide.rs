//! Sessions from the provider's guide (sports hub ticket 17): darts and
//! snooker have no schedule source (ticket 15), so a followed
//! `guide:<sport>` entry fetches nothing. Its sessions are built from each
//! provider's stored guide on every rematch ([`crate::store::match_sessions`]).

use super::espn::c;
use super::{Competition, Listing, Request, Source};
use std::ops::Range;

pub struct Guide;

/// The source's name in `config.toml`: a followed entry is `guide:<sport>`.
pub const NAME: &str = "guide";

/// Whether `entry`, a `follow` entry, is one of this source's.
pub fn is_entry(entry: &str) -> bool {
    entry.split_once(':').is_some_and(|(s, _)| s == NAME)
}

/// A count of a section's or a competition's rows: `1 match`,
/// `3 sessions`.
pub fn count(n: usize, sessions: bool) -> String {
    match (n, sessions) {
        (1, false) => "1 match".into(),
        (n, false) => format!("{n} matches"),
        (1, true) => "1 session".into(),
        (n, true) => format!("{n} sessions"),
    }
}

/// The sports played as sessions; each id is its [`crate::fixture::SPORTS`]
/// name, whose words find its programmes.
const CATALOGUE: [Competition; 2] = [
    c("darts", "PDC", "Darts", "Darts"),
    c("snooker", "WST", "Snooker", "Snooker"),
];

/// Whether `sport` (a section's) is played as sessions: the hub counts
/// its rows as sessions, not matches.
pub fn plays_sessions(sport: &str) -> bool {
    CATALOGUE.iter().any(|c| c.sport == sport)
}

impl Source for Guide {
    fn name(&self) -> &'static str {
        NAME
    }

    fn label(&self) -> &'static str {
        "Guide"
    }

    fn catalogue(&self) -> &'static [Competition] {
        &CATALOGUE
    }

    fn requests(&self, _competition: &str, _days: Range<i64>) -> Vec<Request> {
        Vec::new()
    }

    fn parse(&self, _body: &[u8]) -> Result<Listing, String> {
        Err("the guide source fetches nothing".into())
    }
}

/// A guide programme with a sport's words.
#[derive(Clone, Debug)]
pub struct Programme {
    pub channel: String,
    pub start: i64,
    pub stop: i64,
    pub title: String,
    /// The listed channels whose guide channel this is: a session's
    /// title counts each of them (ticket 23).
    pub listed_channels: usize,
}

/// A session built from the guide: its start, its title, and the
/// programmes that air it, `(channel, programme start)`.
#[derive(Debug, PartialEq)]
pub struct Session {
    pub start: i64,
    pub title: String,
    pub airings: Vec<(String, i64)>,
}

/// An event channel's run: this many slots or more of one title back to
/// back on a channel, a placeholder repeated until the event, not its
/// times (sports hub ticket 17).
const RUN: usize = 3;

/// An airing whose title lacks `live` joins a session it overlaps when it
/// starts from this long before the `live` airings' start
/// ([`JOIN_AFTER`] after at most): most channels list the live coverage
/// without the word (ticket 17), some an hour early (ticket 23). Further
/// out are placeholders running for days and the night's replays.
const JOIN_BEFORE: i64 = 3600;

/// See [`JOIN_BEFORE`]: a later start is a replay inside a session that
/// one long `live` programme stretches past midnight (2026-12-14).
const JOIN_AFTER: i64 = 3 * 3600;

/// The sessions of `sport` (a [`crate::fixture::SPORTS`] name) in
/// `programmes` (tickets 17 and 23, SPEC 6.5): those whose title has the
/// sport's words alone, with no replay or highlight word (ticket 09). An
/// event channel's run ([`RUN`]) is left out unless its title gives the
/// start, which is then the airing's. Airings that say `live`
/// (superscript letters folded) and whose times overlap or touch are one
/// session; one without `live` joins a session it overlaps and starts
/// from [`JOIN_BEFORE`] before to [`JOIN_AFTER`] after the `live`
/// airings' start, and makes none alone (replays start together on many
/// channels). A session starts where most of its guide channels first
/// air it, the earliest of a tie. Counting listed channels instead let
/// one guide channel carried by many, joining for the last hour, move
/// the start (2026-12-14). Each of a session's titles, without `Live`,
/// scores the listed channels that give it, summed over all of
/// `sport`'s sessions; a session takes its best-scored title, so
/// sessions of one event read alike, and the shortest of a tie, as a
/// feed's tags only add to a title.
pub fn sessions(sport: &str, programmes: &[Programme]) -> Vec<Session> {
    let folded: Vec<Programme> = programmes
        .iter()
        .map(|p| Programme {
            title: fold(&p.title),
            ..p.clone()
        })
        .collect();
    let mut ps: Vec<&Programme> = folded
        .iter()
        .filter(|p| {
            matches!(crate::fixture::tell(&p.title), Some(crate::fixture::Told::One(s)) if s == sport)
                && !crate::fixture::replay(&p.title.to_lowercase(), p.start)
        })
        .collect();
    ps.sort_by(|a, b| (&a.channel, a.start).cmp(&(&b.channel, b.start)));
    /// A kept programme, `start` to `stop` the time it airs the session
    /// (from the title's start for a run).
    struct Airing<'a> {
        start: i64,
        stop: i64,
        p: &'a Programme,
    }
    let mut airings: Vec<Airing> = Vec::new();
    let mut i = 0;
    while i < ps.len() {
        let mut j = i + 1;
        while j < ps.len()
            && ps[j].channel == ps[i].channel
            && ps[j].start == ps[j - 1].stop
            && ps[j].title == ps[i].title
        {
            j += 1;
        }
        let chain = &ps[i..j];
        if chain.len() < RUN {
            airings.extend(chain.iter().map(|p| Airing {
                start: p.start,
                stop: p.stop,
                p,
            }));
        } else if let Some(k) = crate::fixture::kickoff(&chain[0].title, chain[0].start) {
            // The slot the start falls in, else the last before it.
            let slot = chain
                .iter()
                .rev()
                .find(|p| p.start <= k)
                .unwrap_or(&chain[0]);
            airings.push(Airing {
                start: k,
                stop: slot.stop.max(k),
                p: slot,
            });
        }
        i = j;
    }
    let (mut live, unflagged): (Vec<Airing>, Vec<Airing>) = airings
        .into_iter()
        .partition(|a| crate::fixture::has_word(&a.p.title.to_lowercase(), "live"));
    live.sort_by_key(|a| (a.start, a.stop));
    /// A session being built: the span and start of its `live` airings,
    /// then the airings without `live` that join it.
    struct Group<'a> {
        live_from: i64,
        live_to: i64,
        start: i64,
        airings: Vec<&'a Airing<'a>>,
    }
    let mut groups: Vec<Group> = Vec::new();
    let mut i = 0;
    while i < live.len() {
        let mut to = live[i].stop;
        let mut j = i + 1;
        while j < live.len() && live[j].start <= to {
            to = to.max(live[j].stop);
            j += 1;
        }
        let airings: Vec<&Airing> = live[i..j].iter().collect();
        groups.push(Group {
            live_from: live[i].start,
            live_to: to,
            start: most(first_airings(&airings).map(|a| a.start)).unwrap_or(live[i].start),
            airings,
        });
        i = j;
    }
    for a in &unflagged {
        if let Some(g) = groups.iter_mut().find(|g| {
            a.start < g.live_to
                && a.stop > g.live_from
                && (g.start - JOIN_BEFORE..g.start + JOIN_AFTER).contains(&a.start)
        }) {
            g.airings.push(a);
        }
    }
    /// Each guide channel's first airing in `airings`, counted once.
    fn first_airings<'a>(airings: &[&'a Airing<'a>]) -> impl Iterator<Item = &'a Airing<'a>> {
        let mut first: std::collections::BTreeMap<&str, &Airing> = Default::default();
        for a in airings {
            first
                .entry(&a.p.channel)
                .and_modify(|f| {
                    if a.start < f.start {
                        *f = a;
                    }
                })
                .or_insert(a);
        }
        first.into_values()
    }
    /// Each guide channel's titles in `airings` without `Live`, each
    /// counted once with the channel's listed channels.
    fn titles(airings: &[&Airing]) -> std::collections::BTreeMap<String, usize> {
        let mut seen: std::collections::BTreeSet<(&str, String)> = Default::default();
        let mut out: std::collections::BTreeMap<String, usize> = Default::default();
        for a in airings {
            let t = without_live(&a.p.title);
            if seen.insert((&a.p.channel, t.clone())) {
                *out.entry(t).or_default() += a.p.listed_channels;
            }
        }
        out
    }
    let mut rank: std::collections::BTreeMap<String, usize> = Default::default();
    for g in &groups {
        for (t, n) in titles(&g.airings) {
            *rank.entry(t).or_default() += n;
        }
    }
    groups
        .into_iter()
        .map(|mut g| {
            g.airings
                .sort_by(|a, b| (a.start, &a.p.channel).cmp(&(b.start, &b.p.channel)));
            let start = most(first_airings(&g.airings).map(|a| a.start)).unwrap_or(g.start);
            let title = titles(&g.airings)
                .into_keys()
                .min_by(|a, b| {
                    rank[b]
                        .cmp(&rank[a])
                        .then(a.chars().count().cmp(&b.chars().count()))
                        .then(a.cmp(b))
                })
                .unwrap_or_default();
            Session {
                start,
                title,
                airings: g
                    .airings
                    .iter()
                    .map(|a| (a.p.channel.clone(), a.p.start))
                    .collect(),
            }
        })
        .collect()
}

/// `title` with superscript and modifier Latin letters as plain ones:
/// providers write `ᴸᶦᵛᵉ` for `Live` (2026-12-14).
fn fold(title: &str) -> String {
    const FROM: &str = "ᴬᴮᴰᴱᴳᴴᴵᴶᴷᴸᴹᴺᴼᴾᴿᵀᵁⱽᵂᵃᵇᶜᵈᵉᶠᵍʰⁱʲᵏˡᵐⁿᵒᵖʳˢᵗᵘᵛʷˣʸᶻᶦᶫᶰᶸ";
    const TO: &str = "ABDEGHIJKLMNOPRTUVWabcdefghijklmnoprstuvwxyzilnu";
    title
        .chars()
        .map(|c| {
            FROM.chars()
                .position(|f| f == c)
                .map_or(c, |i| TO.as_bytes()[i] as char)
        })
        .collect()
}

/// The value most of `items` give, the least of a tie.
fn most<T: Ord>(items: impl Iterator<Item = T>) -> Option<T> {
    let mut counts: std::collections::BTreeMap<T, usize> = Default::default();
    for t in items {
        *counts.entry(t).or_default() += 1;
    }
    let top = counts.values().copied().max()?;
    counts.into_iter().find(|(_, n)| *n == top).map(|(t, _)| t)
}

/// A title without its `Live` word and the marks around it: `Live: X`,
/// `LIVE | X`, `X - Live` are `X`.
fn without_live(title: &str) -> String {
    let words: Vec<&str> = title
        .split_whitespace()
        .filter(|w| {
            !w.trim_matches(|c: char| !c.is_alphanumeric())
                .eq_ignore_ascii_case("live")
        })
        .collect();
    let joined = words.join(" ");
    let marks = |c: char| c.is_whitespace() || matches!(c, ':' | '|' | '-' | '!' | '–');
    let t = joined.trim_matches(marks);
    if t.is_empty() {
        title.trim().to_owned()
    } else {
        t.to_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 2026-12-14 00:00 UTC.
    const DAY0: i64 = 1_797_206_400;
    const H: i64 = 3600;

    fn p(channel: &str, start: i64, hours: i64, title: &str) -> Programme {
        Programme {
            channel: channel.into(),
            start,
            stop: start + hours * H,
            title: title.into(),
            listed_channels: 1,
        }
    }

    #[test]
    fn a_session_on_two_channels_is_one() {
        let ps = [
            p("arena", DAY0 + 19 * H, 4, "Live: Harbour Darts Masters"),
            p("one", DAY0 + 19 * H, 4, "Live Harbour Darts Masters"),
            p("tv", DAY0 + 19 * H, 4, "Harbour Darts Masters - Live"),
            // A build-up running into it joins it; its start is the
            // channel's, so a third channel keeps the session at 19:00.
            Programme {
                stop: DAY0 + 19 * H,
                ..p(
                    "one",
                    DAY0 + 19 * H - H / 2,
                    0,
                    "Harbour Darts Masters Live",
                )
            },
            // Not live, a replay, highlights, another sport.
            p("arena", DAY0 + 10 * H, 2, "Harbour Darts Masters"),
            p("two", DAY0 + 19 * H, 2, "Live Darts Replay"),
            p("two", DAY0 + 21 * H, 1, "Live Darts Highlights"),
            p("three", DAY0 + 19 * H, 2, "Live Snooker"),
        ];
        let s = sessions("darts", &ps);
        assert_eq!(s.len(), 1, "{s:?}");
        assert_eq!(s[0].start, DAY0 + 19 * H);
        assert_eq!(s[0].title, "Harbour Darts Masters");
        assert_eq!(s[0].airings.len(), 4);
        let snooker = sessions("snooker", &ps);
        assert_eq!(snooker.len(), 1);
        assert_eq!(snooker[0].title, "Snooker");
    }

    /// A day's afternoon and evening sessions are two; a programme
    /// running on from one (touching it) joins it.
    #[test]
    fn sessions_are_split_by_a_gap() {
        let ps = [
            p("arena", DAY0 + 13 * H, 4, "Live: Coast Snooker Open"),
            p("one", DAY0 + 13 * H, 2, "Live Snooker: Coast Open"),
            p("one", DAY0 + 15 * H, 2, "Live Snooker: Coast Open"),
            p("arena", DAY0 + 19 * H, 4, "Live: Coast Snooker Open"),
        ];
        let s = sessions("snooker", &ps);
        let starts: Vec<i64> = s.iter().map(|s| s.start).collect();
        assert_eq!(starts, [DAY0 + 13 * H, DAY0 + 19 * H]);
        assert_eq!(s[0].airings.len(), 3);
    }

    /// An event channel's run of one title is no session; with the start
    /// in the title it is one airing at that start.
    #[test]
    fn an_event_channels_run_is_left_out() {
        let run = |ch: &str, title: &str| -> Vec<Programme> {
            (0..4).map(|i| p(ch, DAY0 + i * 6 * H, 6, title)).collect()
        };
        assert!(sessions("darts", &run("event", "Live | Darts | Day 1")).is_empty());
        let titled = run("event", "LIVE | Darts Masters | (2026-12-14 14:00:00)");
        let s = sessions("darts", &titled);
        assert_eq!(s.len(), 1, "{s:?}");
        // US Eastern, as event channels' stamps are.
        assert_eq!(s[0].start, DAY0 + 19 * H);
        assert_eq!(s[0].airings, [("event".to_owned(), DAY0 + 18 * H)]);
    }

    /// Most channels list the live coverage without `live` (tickets 17
    /// and 23): one overlapping a session and starting from 1 h before
    /// its start to under 3 h after airs it; further out, or on its own
    /// (replays), it does not.
    #[test]
    fn airings_without_live_join_a_session() {
        let ps = [
            p(
                "arena",
                DAY0 + 19 * H,
                4,
                "Harbour Darts Masters: Day 4 ᴸᶦᵛᵉ",
            ),
            p("one", DAY0 + 18 * H, 2, "Harbour Darts Masters"),
            p("two", DAY0 + 19 * H + H / 12, 4, "Darts: Hafen-Masters"),
            p("three", DAY0 + 22 * H - 60, 1, "Darts"),
            // An hour and a minute early, 3 h late: not this session.
            p("four", DAY0 + 18 * H - 60, 2, "Harbour Darts Masters"),
            p("five", DAY0 + 22 * H, 1, "Harbour Darts Masters"),
            p("six", DAY0 + 19 * H, 1, "Harbour Darts Masters Hlts"),
            // Replays at one time on many channels, after the session,
            // make no session.
            p("one", DAY0 + 27 * H, 2, "Harbour Darts Masters"),
            p("two", DAY0 + 27 * H, 2, "Darts: Hafen-Masters"),
            p("four", DAY0 + 27 * H, 2, "Harbour Darts Masters"),
        ];
        let s = sessions("darts", &ps);
        assert_eq!(s.len(), 1, "{s:?}");
        let channels: Vec<&str> = s[0].airings.iter().map(|(c, _)| c.as_str()).collect();
        assert_eq!(channels, ["one", "arena", "two", "three"]);
    }

    /// One long `live` programme stretches an evening session past
    /// midnight; the night's replays inside it, 3 h or more after its
    /// start, do not join it (2026-12-14).
    #[test]
    fn replays_inside_a_stretched_session_do_not_join() {
        let mut ps = vec![
            p("one", DAY0 + 19 * H, 4, "Live Snooker: Coast Open"),
            p("long", DAY0 + 19 * H, 7, "Coast Open Snooker Live"),
            p("two", DAY0 + 19 * H, 4, "Snooker: Coast Open"),
        ];
        for ch in ["three", "four", "five", "six"] {
            ps.push(p(ch, DAY0 + 24 * H + H / 2, 2, "Snooker: Coast Open"));
        }
        let s = sessions("snooker", &ps);
        assert_eq!(s.len(), 1, "{s:?}");
        let channels: Vec<&str> = s[0].airings.iter().map(|(c, _)| c.as_str()).collect();
        assert_eq!(channels, ["long", "one", "two"]);
    }

    /// The darts row of 2026-12-14: an event channel's run, its title
    /// tagged with its start and service, is the one `live` airing; three
    /// channels air it later without `live` under the event's name.
    #[test]
    fn a_tagged_feed_takes_the_title_and_start_most_channels_give() {
        let mut ps: Vec<Programme> = (0..4)
            .map(|i| {
                p(
                    "event",
                    DAY0 + 9 * H + i * 3 * H,
                    3,
                    "LIVE | HARBOUR DARTS MASTERS (ROUND 1) | (2026-12-14 08:00:00) | UHD | PPV 1",
                )
            })
            .collect();
        for ch in ["one", "two", "three"] {
            ps.push(p(ch, DAY0 + 14 * H + H / 2, 2, "Harbour Darts Masters"));
        }
        let s = sessions("darts", &ps);
        assert_eq!(s.len(), 1, "{s:?}");
        assert_eq!(s[0].title, "Harbour Darts Masters");
        assert_eq!(s[0].start, DAY0 + 14 * H + H / 2);
        assert_eq!(s[0].airings.len(), 4);
    }

    /// A tie of titles goes to the shortest, as a feed's tags only add to
    /// a title.
    #[test]
    fn the_shortest_of_tied_titles() {
        let ps = [
            p(
                "table",
                DAY0 + 10 * H,
                2,
                "Coast Snooker Open: Round 1 - Table 1 Live",
            ),
            p("one", DAY0 + 9 * H, 3, "Snooker: Coast Open"),
            p("two", DAY0 + 9 * H, 3, "Snooker: Coast Open - Day 1"),
            p("three", DAY0 + 9 * H, 3, "Snooker: Küstenoffen, Tag 1"),
        ];
        let s = sessions("snooker", &ps);
        assert_eq!(s.len(), 1, "{s:?}");
        assert_eq!(s[0].title, "Snooker: Coast Open");
        assert_eq!(s[0].start, DAY0 + 9 * H);
        assert_eq!(s[0].airings.len(), 4);
    }

    /// The start counts guide channels, each once at its first airing: a
    /// guide channel carried by many listed channels that joins for the
    /// last hour does not move it, nor does a build-up (2026-12-14). The
    /// title counts listed channels across the sport's sessions, so one
    /// event's rows read alike.
    #[test]
    fn guide_channels_set_the_start_and_listed_channels_the_title() {
        let ps = [
            p("a", DAY0 + 13 * H, 3, "Live: Harbour Darts Day 3 Tags"),
            p("b", DAY0 + 13 * H, 3, "Live Darts"),
            p("c", DAY0 + 13 * H, 3, "Harbour Darts Day 3"),
            Programme {
                listed_channels: 38,
                ..p("main", DAY0 + 15 * H, 1, "Harbour Darts Live")
            },
            // The evening: the main channel's title beside shorter ones,
            // and its build-up running into it.
            p("a", DAY0 + 19 * H, 4, "Live: Darts"),
            p("b", DAY0 + 19 * H, 4, "Live Darts"),
            Programme {
                listed_channels: 38,
                ..p("main", DAY0 + 18 * H + H / 2, 1, "Harbour Darts: Build-up")
            },
            Programme {
                listed_channels: 38,
                ..p("main", DAY0 + 19 * H, 4, "Harbour Darts")
            },
        ];
        let s = sessions("darts", &ps);
        let rows: Vec<(i64, &str, usize)> = s
            .iter()
            .map(|s| (s.start, s.title.as_str(), s.airings.len()))
            .collect();
        assert_eq!(
            rows,
            [
                (DAY0 + 13 * H, "Harbour Darts", 4),
                (DAY0 + 19 * H, "Harbour Darts", 4)
            ]
        );
    }

    #[test]
    fn superscript_letters_are_folded() {
        assert_eq!(fold("Darts ᴸᶦᵛᵉ"), "Darts Live");
        assert_eq!(fold("Darts"), "Darts");
    }

    #[test]
    fn titles_lose_live() {
        assert_eq!(without_live("Live: Darts"), "Darts");
        assert_eq!(without_live("LIVE | Darts | Day 1"), "Darts | Day 1");
        assert_eq!(without_live("Darts Live - Final"), "Darts - Final");
        assert_eq!(without_live("Live!"), "Live!");
    }
}
