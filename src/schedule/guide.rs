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

/// An airing whose title lacks `live` joins a session when it starts
/// this long after the session's start or less: most channels list the
/// live coverage without the word (2026-12-14, the user's guide).
const JOIN: i64 = 15 * 60;

/// The sessions of `sport` (a [`crate::fixture::SPORTS`] name) in
/// `programmes` (ticket 17, SPEC 6.5): those whose title has the sport's
/// words alone, with no replay or highlight word (ticket 09). An event
/// channel's run ([`RUN`]) is left out unless its title gives the start,
/// which is then the airing's. Airings that say `live` (superscript
/// letters folded) and whose times overlap or touch are one session, at
/// the start most of them give (the earliest of a tie); one without
/// `live` joins a session it starts from 0 to [`JOIN`] after, and makes
/// none alone (replays start together on many channels). A session is
/// titled as most of its `live` airings are, without `Live`.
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
    /// A session being built: its start and title from its `live`
    /// airings, then the airings without `live` that join it.
    struct Group<'a> {
        start: i64,
        title: String,
        airings: Vec<&'a Airing<'a>>,
    }
    let mut groups: Vec<Group> = Vec::new();
    let mut i = 0;
    while i < live.len() {
        let mut stop = live[i].stop;
        let mut j = i + 1;
        while j < live.len() && live[j].start <= stop {
            stop = stop.max(live[j].stop);
            j += 1;
        }
        let group = &live[i..j];
        let start = most(group.iter().map(|a| a.start)).unwrap_or(group[0].start);
        let title = most(group.iter().map(|a| without_live(&a.p.title))).unwrap_or_default();
        groups.push(Group {
            start,
            title,
            airings: group.iter().collect(),
        });
        i = j;
    }
    for a in &unflagged {
        if let Some(g) = groups
            .iter_mut()
            .find(|g| (g.start..=g.start + JOIN).contains(&a.start))
        {
            g.airings.push(a);
        }
    }
    groups
        .into_iter()
        .map(|mut g| {
            g.airings
                .sort_by(|a, b| (a.start, &a.p.channel).cmp(&(b.start, &b.p.channel)));
            Session {
                start: g.start,
                title: g.title,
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
fn most<T: Ord + Clone>(items: impl Iterator<Item = T>) -> Option<T> {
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
        }
    }

    #[test]
    fn a_session_on_two_channels_is_one() {
        let ps = [
            p("arena", DAY0 + 19 * H, 4, "Live: Harbour Darts Masters"),
            p("one", DAY0 + 19 * H, 4, "Live Harbour Darts Masters"),
            // A build-up running into it joins it.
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
        assert_eq!(s[0].airings.len(), 3);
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

    /// Most channels list the live coverage without `live` (2026-12-14):
    /// one starting at a session's start, or up to 15 min after, airs it;
    /// before it (a build-up) or on its own (replays) it does not.
    #[test]
    fn airings_without_live_join_a_session() {
        let ps = [
            p(
                "arena",
                DAY0 + 19 * H,
                4,
                "Harbour Darts Masters: Day 4 ᴸᶦᵛᵉ",
            ),
            p("one", DAY0 + 19 * H, 4, "Harbour Darts Masters"),
            p("two", DAY0 + 19 * H + H / 12, 4, "Darts: Hafen-Masters"),
            // 15 min after is the last start that joins.
            p("six", DAY0 + 19 * H + H / 4, 4, "Darts"),
            p("three", DAY0 + 18 * H + 3 * H / 4, 1, "Darts Report"),
            p(
                "four",
                DAY0 + 19 * H + H / 4 + 60,
                2,
                "Harbour Darts Masters",
            ),
            p("five", DAY0 + 19 * H, 1, "Harbour Darts Masters Hlts"),
            // Replays at one time on many channels make no session.
            p("one", DAY0 + 3 * H, 2, "Harbour Darts Masters"),
            p("two", DAY0 + 3 * H, 2, "Darts: Hafen-Masters"),
            p("four", DAY0 + 3 * H, 2, "Harbour Darts Masters"),
        ];
        let s = sessions("darts", &ps);
        assert_eq!(s.len(), 1, "{s:?}");
        assert_eq!(s[0].start, DAY0 + 19 * H);
        let channels: Vec<&str> = s[0].airings.iter().map(|(c, _)| c.as_str()).collect();
        assert_eq!(channels, ["arena", "one", "two", "six"]);
        assert_eq!(s[0].title, "Harbour Darts Masters: Day 4");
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
