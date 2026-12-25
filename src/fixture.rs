//! Fixtures in the guide (sports hub ticket 03, SPEC 6.1): a programme
//! whose title names a match, found by title alone with the patterns
//! ticket 01 measured. The import marks each as it writes programmes
//! (`store::insert_programme`), so the hub reads only those rows.

use crate::import::days_from_civil;
use std::borrow::Cow;
use std::ops::Range;

/// What a fixture's title gives.
#[derive(Debug, PartialEq, Eq)]
pub struct Fixture {
    /// The match: its [`teams`] (ticket 09), or when a side is empty the
    /// title lowercased, spaces collapsed, ` vs ` and ` vs. ` as ` v `.
    pub key: String,
    /// The prefix before the first `:` or `|`, when that comes before the
    /// pattern, trimmed.
    pub competition: Option<String>,
}

/// The fixture `title` names, if it has ` v `, ` vs `, ` vs. ` or ` @ `
/// in any case and spacing. ` @ ` before a digit is a time (`@ 19:45`),
/// not a fixture, unless it starts a [`numbered_name`]. Nor is a
/// [`replay`] of one, judged by the year of `start`, when the programme
/// airs.
pub fn detect(title: &str, start: i64) -> Option<Fixture> {
    // Every pattern starts with a space before `v` or `@`: most titles
    // have none, and are passed over before the allocations below.
    let maybe = title
        .chars()
        .zip(title.chars().skip(1))
        .any(|(a, b)| a.is_whitespace() && matches!(b, 'v' | 'V' | '@'));
    if !maybe {
        return None;
    }
    let spaced = title.split_whitespace().collect::<Vec<_>>().join(" ");
    let plain = spaced.to_lowercase();
    if !has_pattern(&plain) || replay(&plain, start) {
        return None;
    }
    // A `:` between digits is a clock time (`19:45`), not a separator.
    let b = spaced.as_bytes();
    let sep = (0..b.len()).find(|&i| {
        b[i] == b'|'
            || b[i] == b':'
                && !(i > 0
                    && b[i - 1].is_ascii_digit()
                    && b.get(i + 1).is_some_and(u8::is_ascii_digit))
    });
    let competition = sep
        .map(|i| spaced[..i].trim())
        .filter(|head| !head.is_empty() && !has_pattern(&head.to_lowercase()))
        .map(str::to_owned);
    Some(Fixture {
        key: teams(&plain).unwrap_or_else(|| {
            unaccented(&plain)
                .replace(" vs. ", " v ")
                .replace(" vs ", " v ")
        }),
        competition,
    })
}

/// Whether a fixture's title, lowercased, is a replay, highlights or
/// another show about the match rather than the match (ticket 09, SPEC
/// 6.1): it has one of the words the counts found, or a year before the
/// teams that is before the year of `start`, when it airs, or a season
/// (`2024/25`, `2024-25`, `16/17`) before the one under way then, which
/// starts in July.
pub(crate) fn replay(lower: &str, start: i64) -> bool {
    const WORDS: [&str; 18] = [
        "replay",
        "highlights",
        "hl",
        "hls",
        "hlts",
        "90 in 30",
        "classic",
        "classics",
        "condensed",
        "mini match",
        "reloaded",
        "rewind",
        "recap",
        "review",
        "best of",
        "legendás",
        "preview",
        "post-game",
    ];
    let (year, month) = civil(start.div_euclid(86_400));
    let season = if month >= 7 { year } else { year - 1 };
    WORDS.iter().any(|w| has_word(lower, w))
        || year_before_teams(lower).is_some_and(
            |(y, is_season)| {
                if is_season { y < season } else { y < year }
            },
        )
        || short_season_before_teams(lower).is_some_and(|y| y < season)
}

/// The first season in two-digit form (`16/17`, the second the first plus
/// one) before a fixture's ` v `, ` vs ` or ` @ ` in `lower`, as the year
/// it starts (2016). Only with `/`: `16-17` may be a score. A day and
/// month such as `11/12` reads as one too; it would have to be a past
/// season to count.
fn short_season_before_teams(lower: &str) -> Option<i64> {
    let end = [" v ", " vs ", " vs. ", " @ "]
        .iter()
        .filter_map(|p| lower.find(p))
        .min()?;
    let b = &lower.as_bytes()[..end];
    let digit = |i: usize| b.get(i).is_some_and(u8::is_ascii_digit);
    (0..b.len()).find_map(|i| {
        let shape = digit(i)
            && digit(i + 1)
            && b.get(i + 2) == Some(&b'/')
            && digit(i + 3)
            && digit(i + 4)
            && !digit(i + 5)
            && !(i > 0 && (digit(i - 1) || b[i - 1] == b'/'))
            && b.get(i + 5) != Some(&b'/');
        if !shape {
            return None;
        }
        let first: i64 = lower[i..i + 2].parse().ok()?;
        let second: i64 = lower[i + 3..i + 5].parse().ok()?;
        (second == (first + 1) % 100).then_some(2000 + first)
    })
}

/// `lower` has `w` with no letter or digit either side.
pub(crate) fn has_word(lower: &str, w: &str) -> bool {
    lower.match_indices(w).any(|(i, _)| {
        let before = lower[..i].chars().next_back();
        let after = lower[i + w.len()..].chars().next();
        !before.is_some_and(char::is_alphanumeric) && !after.is_some_and(char::is_alphanumeric)
    })
}

/// The first year (1950 to 2100) before a fixture's ` v `, ` vs ` or
/// ` @ ` in `lower`, and whether it starts a season (`2024/25`,
/// `2024-25`). A date (`2024-12-08`) is not one, nor a year right before
/// the pattern, a team's (ticket 27).
pub(crate) fn year_before_teams(lower: &str) -> Option<(i64, bool)> {
    let end = [" v ", " vs ", " vs. ", " @ "]
        .iter()
        .filter_map(|p| lower.find(p))
        .min()?;
    let b = lower.as_bytes();
    let digit = |i: usize| b.get(i).is_some_and(u8::is_ascii_digit);
    (0..end).find_map(|i| {
        if !(digit(i) && digit(i + 1) && digit(i + 2) && digit(i + 3))
            || digit(i + 4)
            || (i > 0 && digit(i - 1))
        {
            return None;
        }
        // Next to the pattern it is the home team's (`Coastal 1999 v`).
        if i > 0 && i + 4 == end {
            return None;
        }
        let y: i64 = lower[i..i + 4].parse().ok()?;
        if !(1950..=2100).contains(&y) {
            return None;
        }
        if matches!(b.get(i + 4), Some(b'/' | b'-')) && digit(i + 5) && digit(i + 6) {
            return (b.get(i + 7) != Some(&b'-')).then_some((y, true));
        }
        Some((y, false))
    })
}

/// The teams a fixture's title names, lowercased and folded, as `home v
/// away` (sports hub ticket 09): its [`sides`], accents folded and filler
/// words such as `de` and club tags such as `FC` dropped, as titles of one
/// match differ there (ticket 09, the user's check), the two in order.
/// None when a side is left empty.
pub fn teams(title: &str) -> Option<String> {
    let spaced = spaced(title);
    let words = words(&spaced);
    let (home, away) = sides(&words)?;
    let (home, away) = (fold(&words[home]), fold(&words[away]));
    let (a, b) = if home <= away {
        (home, away)
    } else {
        (away, home)
    };
    Some(format!("{a} v {b}"))
}

/// The [`teams`] key of a title that is no fixture, with one of its words
/// ` at `, ` x `, ` / ` or a dash read as ` v ` (sports hub ticket 28): the
/// first that `listed` takes, as a dash also splits a competition or a
/// label off. Alone they say little, so `listed` is to take only a key
/// whose sides are both one listed event's. None for a title [`detect`]
/// reads or a [`replay`].
pub fn split_teams(
    title: &str,
    start: i64,
    mut listed: impl FnMut(&str) -> bool,
) -> Option<String> {
    // A real title has a few. Each is a pass over the title, so a hostile
    // one of only dashes must not get one per word.
    const SPLITS: usize = 8;
    let separator =
        |w: &str| matches!(w, "-" | "–" | "—" | "/" | "x" | "X") || w.eq_ignore_ascii_case("at");
    // Most titles have none, and are passed over before any allocation.
    if !title.split_whitespace().any(separator) {
        return None;
    }
    let mut words: Vec<&str> = title.split_whitespace().collect();
    let at: Vec<usize> = (0..words.len())
        .filter(|&i| separator(words[i]))
        .take(SPLITS)
        .collect();
    let key = at.into_iter().find_map(|i| {
        let word = std::mem::replace(&mut words[i], "v");
        let key = teams(&words.join(" ")).filter(|k| listed(k));
        // Left in for the year or season before the teams.
        if key.is_none() {
            words[i] = word;
        }
        key
    })?;
    // Last, as almost no title gets here.
    let detected = has_pattern(
        &title
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
            .to_lowercase(),
    );
    (!detected && !replay(&words.join(" ").to_lowercase(), start)).then_some(key)
}

/// A side's words lowercased, accents folded, filler words and club tags
/// dropped: one half of a [`teams`] key.
/// Bare numbers go too (ticket 27): titles of one team differ there
/// (`Northwind 04`, `Northwind`).
fn fold(side: &[&str]) -> String {
    let lower: Vec<String> = side
        .iter()
        .filter(|w| !bare_number(w))
        .map(|w| unaccented(&w.to_lowercase()).into_owned())
        .collect();
    let lower: Vec<&str> = lower.iter().map(String::as_str).collect();
    // Fillers first, so `The FC Coast` and `FC Coast` lose the tag alike.
    unclubbed(&unfilled(&lower)).join(" ")
}

/// A team's name as one side of a [`teams`] key (sports hub ticket 16):
/// the name read as a title's home side would be, so a listed name and a
/// guide title's side compare equal when they spell the team alike. None
/// when nothing of the name is left.
pub fn side_key(name: &str) -> Option<String> {
    let title = format!("{name} v x");
    let spaced = spaced(&title);
    let words = words(&spaced);
    let (home, _) = sides(&words)?;
    Some(fold(&words[home])).filter(|k| !k.is_empty())
}

/// Whether a word of a team's name tells the team (sports hub ticket 29):
/// not one several listed teams have (`City`), nor a women's or age side's
/// mark (`U21`).
fn tells_team(w: &str) -> bool {
    const SHARED: [&str; 9] = [
        "city", "united", "utd", "town", "real", "new", "los", "women", "ladies",
    ];
    !SHARED.contains(&w) && !w.strip_prefix('u').is_some_and(bare_number)
}

/// Whether `side`, one side of a [`teams`] key, looks like the team of
/// `names`, its [`side_key`]s (sports hub ticket 29): a word of it is a
/// word of theirs or the start of one (`Jun` for `Juniper`), its part
/// before an apostrophe if it has one (`Junip'r`), 3 letters or more. Only
/// words that tell the team count ([`tells_team`]).
pub fn looks_like(side: &str, names: &[String]) -> bool {
    side.split([' ', '-']).any(|w| {
        let w = w.split(['\'', '’']).next().unwrap_or(w);
        let w = w.trim_end_matches('.');
        w.chars().count() >= 3
            && tells_team(w)
            && names
                .iter()
                .flat_map(|n| n.split([' ', '-']))
                .any(|n| tells_team(n) && n.starts_with(w))
    })
}

/// Whether `title` has one of `names`, a team's [`side_key`]s, as whole
/// words anywhere but in `named`, the key's side that is the other team
/// (sports hub ticket 29): `HAR - HERONS VS JUN - ANCHORS` has `anchors`,
/// though its key's side is `jun`. A name of no word that tells the team
/// ([`tells_team`]) does not count.
pub fn title_has_team(title: &str, named: &str, names: &[String]) -> bool {
    // Less what [`fold`] drops, as the names are.
    let folded_words = |s: &str| -> Vec<String> {
        unaccented(&s.to_lowercase())
            .split(|c: char| !c.is_alphanumeric())
            .filter(|w| !w.is_empty() && !FILLER.contains(w) && !bare_number(w))
            .map(str::to_owned)
            .collect()
    };
    let mut title = folded_words(title);
    let named = folded_words(named);
    if !named.is_empty() {
        for i in 0..(title.len() + 1).saturating_sub(named.len()) {
            if title[i..].starts_with(&named) {
                title[i..i + named.len()].fill(String::new());
            }
        }
    }
    names.iter().any(|n| {
        let n = folded_words(n);
        n.iter().any(|w| tells_team(w)) && title.windows(n.len()).any(|t| t == n)
    })
}

/// The match a fixture's title names, for the sports hub (ticket 12, SPEC
/// 8.2): its [`sides`] as the title spells them, in its order, home and
/// away, for the hub to join by ` v `. Club tags and filler words stay.
/// Sides with no lowercase letter between them are in [`title_case`].
/// None when a side is left empty.
pub fn name(title: &str) -> Option<(String, String)> {
    let spaced = spaced(title);
    let words = words(&spaced);
    let (home, away) = sides(&words)?;
    let (home, away) = (words[home].join(" "), words[away].join(" "));
    if home.chars().chain(away.chars()).any(char::is_lowercase) {
        return Some((home, away));
    }
    Some((title_case(&home), title_case(&away)))
}

/// A side in capitals (`NORTHWIND CITY FC`) in title case (`Northwind City
/// FC`), as the hub shows it (ticket 12). A side of words of 3 letters or
/// fewer is a code (`NWC`, `ST JUN`) and stays. Words of 2 letters and
/// club tags stay in capitals (`AC`, `CF`), filler words after the first
/// go lowercase (`de`), and each part of a hyphenated word is capitalised.
fn title_case(side: &str) -> String {
    let letters = |w: &str| w.chars().filter(|c| c.is_alphabetic()).count();
    if side.split(' ').all(|w| letters(w) <= 3) {
        return side.to_owned();
    }
    let capital = |part: &str| {
        let mut c = part.chars();
        c.next().map_or_else(String::new, |f| {
            f.to_uppercase()
                .chain(c.flat_map(char::to_lowercase))
                .collect()
        })
    };
    side.split(' ')
        .enumerate()
        .map(|(i, w)| {
            let lower = w.to_lowercase();
            if i > 0 && FILLER.contains(&lower.as_str()) {
                lower
            } else if letters(w) <= 2 || CLUB.contains(&lower.trim_end_matches('.')) {
                w.to_owned()
            } else {
                w.split('-').map(capital).collect::<Vec<_>>().join("-")
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// `title` with a space either side of each separator (`:`, `|`, `,`, a
/// dash) as ` | `, and each bracket's words left out, the bracket kept as
/// ` () `. A `:` between digits is a clock time, not a separator.
fn spaced(title: &str) -> String {
    let b = title.as_bytes();
    let mut spaced = String::with_capacity(title.len() + 8);
    let mut depth = 0u32;
    for (i, c) in title.char_indices() {
        match c {
            '(' | '[' | '{' => {
                if depth == 0 {
                    spaced.push_str(" () ");
                }
                depth += 1;
            }
            ')' | ']' | '}' => depth = depth.saturating_sub(1),
            _ if depth > 0 => {}
            '|' | ',' | '–' | '—' | '•' | '·' => spaced.push_str(" | "),
            ':' if !(i > 0
                && b[i - 1].is_ascii_digit()
                && b.get(i + 1).is_some_and(u8::is_ascii_digit)) =>
            {
                spaced.push_str(" | ")
            }
            _ => spaced.push(c),
        }
    }
    spaced
}

/// The words of a [`spaced`] title, less ranks: `#5` is not part of the
/// team's name.
fn words(spaced: &str) -> Vec<&str> {
    spaced
        .split_whitespace()
        .filter(|w| {
            !(w.len() > 1 && w.starts_with('#') && w[1..].bytes().all(|c| c.is_ascii_digit()))
        })
        .collect()
}

/// Where the two sides of a fixture are in its [`words`] (tickets 09 and
/// 12): the words either side of the first ` v `, ` vs `, ` vs. ` or
/// ` @ `, in any case, up to a separator (`:`, `|`, ` - `, `,`, a
/// bracket) or a word starting with a digit, less clock, zone, day and
/// label words at the outer ends. So the competition prefix, stamps,
/// dates, times and labels such as ` - MD 6` or `(HD)` are out. None when
/// a side is left empty or has only a number.
///
/// Numbers that are a team's (ticket 27) stay in: a [`numbered_name`], a
/// bare number next to the pattern (`Northwind 04 vs.`, `vs. 1. FC
/// Juniper`), and one of two digits starting with 0 after a word of the
/// name (`Juniper 04 Vale`). So is one with a full stop before a club tag
/// (`1. FC Juniper v`), for the name shown. Other bare numbers inside a home side were
/// all the competition's when counted (`Week 15 Northwind`, `SF 1
/// Northwind`), so they end it.
fn sides(words: &[&str]) -> Option<(Range<usize>, Range<usize>)> {
    // The rules read lowercase and unaccented (`déc.` is a month); most
    // words are already.
    let words: Vec<Cow<str>> = words
        .iter()
        .map(|w| {
            if w.is_ascii() && !w.bytes().any(|c| c.is_ascii_uppercase()) {
                Cow::Borrowed(*w)
            } else {
                unaccented(&w.to_lowercase()).into_owned().into()
            }
        })
        .collect();
    let words: Vec<&str> = words.iter().map(|w| w.as_ref()).collect();
    // A superscript tag (`ᴸᶦᵛᵉ`, `ᴴᴰ`) or a dash stuck to a word
    // (`-Cup`) ends a side, as a separator does.
    let stop = |w: &str| {
        matches!(w, "|" | "-" | "@" | "()")
            || other_number(w)
            || w.len() > 1 && w.starts_with('-')
            || w.chars().any(superscript)
    };
    let pattern = |i: usize| match words[i] {
        "v" | "vs" | "vs." => true,
        "@" => !words.get(i + 1).is_some_and(|w| other_number(w)),
        _ => false,
    };
    // A word a team's number can follow: not `Week 15`, `Dec 08`, `HD 04`.
    let takes_number = |w: &str| !stop(w) && !label(w) && !dated_word(w) && !counted(w);
    // `04` in `Juniper 04 Vale`, or at the end of `Juniper 04`.
    let inside = |i: usize| {
        let b = words[i].as_bytes();
        matches!(b, [b'0', b'1'..=b'9'])
            && i > 0
            && !pattern(i - 1)
            && takes_number(words[i - 1])
            && words.get(i + 1).is_none_or(|w| {
                pattern(i + 1)
                    || matches!(*w, "|" | "-" | "()")
                    || !stop(w) && !label(w) && !day_or_month(w)
            })
    };
    let ends = |i: usize| stop(words[i]) && !inside(i);
    let at = (1..words.len().saturating_sub(1)).find(|&i| pattern(i))?;
    // A bracket between the home side and the pattern (`Viking (Nor) vs.`)
    // is passed over.
    let inner = words[..at]
        .iter()
        .rposition(|w| *w != "()")
        .map_or(0, |i| i + 1);
    // A number between a side's name and the pattern is passed over too.
    let near = if inner > 1 && bare_number(words[inner - 1]) && takes_number(words[inner - 2]) {
        inner - 1
    } else {
        inner
    };
    let mut home = (0..near).rev().find(|&i| ends(i)).map_or(0, |i| i + 1)..inner;
    let far = if words[at] != "@"
        && bare_number(words[at + 1])
        && words.get(at + 2).is_some_and(|w| !day_or_month(w))
    {
        at + 2
    } else {
        at + 1
    };
    let mut away = at + 1
        ..(far..words.len())
            .find(|&i| ends(i) || pattern(i))
            .unwrap_or(words.len());
    // Beyond a side's outer end, past separators and labels: whether a
    // date or time comes next, so a short day or month word, `at` or `on`
    // at that end is not the team's.
    let skip = |w: &&str| matches!(*w, "|" | "-") || label(w);
    let dated = |w: Option<&&str>| {
        w.is_some_and(|w| w.starts_with(|c: char| c.is_ascii_digit()) || day_or_month(w))
    };
    while !home.is_empty()
        && (label(words[home.start])
            || dated_word(words[home.start])
                && dated(words[..home.start].iter().rev().find(|w| !skip(w))))
    {
        home.start += 1;
    }
    while !away.is_empty()
        && (label(words[away.end - 1])
            || dated_word(words[away.end - 1])
                && dated(words[away.end..].iter().find(|w| !skip(w))))
    {
        away.end -= 1;
    }
    // `1. FC Juniper`: the number is the club's, not a list's.
    if home.start > 0
        && !home.is_empty()
        && words[home.start - 1].ends_with('.')
        && bare_number(words[home.start - 1])
        && CLUB.contains(&words[home.start])
    {
        home.start -= 1;
    }
    let named = |side: &Range<usize>| words[side.clone()].iter().any(|w| !bare_number(w));
    (named(&home) && named(&away)).then_some((home, away))
}

/// A number alone, or with a full stop (`04`, `1.`).
fn bare_number(w: &str) -> bool {
    let w = w.strip_suffix('.').unwrap_or(w);
    !w.is_empty() && w.bytes().all(|c| c.is_ascii_digit())
}

/// A lowercased word of digits then two letters or more, a team's name
/// (`88ers`, ticket 27), unless it is a time (`7pm`), an ordinal (`2nd`)
/// or a length (`45min`). One letter is a time, a quality or a decade
/// (`10h`, `4k`, `80s`).
fn numbered_name(w: &str) -> bool {
    const UNITS: [&str; 18] = [
        "am", "pm", "st", "nd", "rd", "th", "min", "mins", "minute", "minutes", "hr", "hrs",
        "hour", "hours", "sec", "secs", "fps", "hp",
    ];
    let w = w.trim_end_matches(|c: char| !c.is_alphanumeric());
    let letters = w.trim_start_matches(|c: char| c.is_ascii_digit());
    letters.len() < w.len()
        && letters.chars().count() > 1
        && letters
            .chars()
            .all(|c| c.is_alphabetic() && !superscript(c))
        && !UNITS.contains(&letters)
}

/// `w` starts with a digit and is no [`numbered_name`]: a time, date or
/// score, which ends a side, and makes ` @ ` before it a time.
fn other_number(w: &str) -> bool {
    w.starts_with(|c: char| c.is_ascii_digit()) && !numbered_name(w)
}

/// A word whose number counts the competition's parts (`Round 9`).
fn counted(w: &str) -> bool {
    const WORDS: [&str; 25] = [
        "round", "week", "day", "matchday", "md", "game", "match", "event", "part", "episode",
        "ep", "stage", "group", "race", "no", "player", "court", "session", "season", "leg",
        "heat", "channel", "test", "sf", "qf",
    ];
    WORDS.contains(&w.trim_end_matches('.'))
}

const CLUB: [&str; 12] = [
    "fc", "fk", "afc", "cf", "sc", "ac", "as", "sk", "bk", "cd", "sv", "if",
];

const FILLER: [&str; 12] = [
    "de", "del", "des", "der", "da", "do", "di", "du", "the", "of", "and", "&",
];

/// A side less a club tag (`FC`, `FK`, `AS`) at either end, as titles of
/// one match differ there (ticket 09, the user's check), unless that
/// leaves nothing.
fn unclubbed<'a>(side: &'a [&'a str]) -> &'a [&'a str] {
    let club = |w: &&str| CLUB.contains(&w.trim_end_matches('.'));
    let mut s = side;
    if let [first, tail @ ..] = s
        && club(first)
        && !tail.is_empty()
    {
        s = tail;
    }
    if let [head @ .., last] = s
        && club(last)
        && !head.is_empty()
    {
        s = head;
    }
    s
}

/// A side less filler words (`de`, `the`), unless that leaves nothing:
/// `Atlético de Coast` and `Atletico Coast` are one team.
fn unfilled<'a>(side: &[&'a str]) -> Vec<&'a str> {
    let kept: Vec<&str> = side
        .iter()
        .copied()
        .filter(|w| !FILLER.contains(w))
        .collect();
    if kept.is_empty() { side.to_vec() } else { kept }
}

/// `lower` decomposed (NFD) with the combining marks off, so `é` is `e`,
/// and the letters that do not decompose (`ø`, `ß`) spelled in ASCII.
/// Most titles are ASCII, and are passed over.
fn unaccented(lower: &str) -> std::borrow::Cow<'_, str> {
    use unicode_normalization::UnicodeNormalization;
    if lower.is_ascii() {
        return lower.into();
    }
    let mut out = String::with_capacity(lower.len());
    for c in lower.nfd() {
        match c {
            _ if unicode_normalization::char::is_combining_mark(c) => {}
            'ø' => out.push('o'),
            'ł' => out.push('l'),
            'đ' => out.push('d'),
            'ı' => out.push('i'),
            'ß' => out.push_str("ss"),
            'æ' => out.push_str("ae"),
            'œ' => out.push_str("oe"),
            _ => out.push(c),
        }
    }
    out.into()
}

/// A superscript or modifier letter, as providers' tags use (`ᴸᶦᵛᵉ`).
fn superscript(c: char) -> bool {
    matches!(c, '\u{02B0}'..='\u{02FF}' | '\u{1D00}'..='\u{1DBF}' | '\u{2070}'..='\u{209F}')
}

/// A word that is a clock, zone, day or label word, not a team's: left
/// off either end of [`teams`].
fn label(w: &str) -> bool {
    const WORDS: [&str; 28] = [
        "live", "et", "est", "edt", "ct", "cst", "cdt", "pt", "pst", "pdt", "gmt", "bst", "uk",
        "utc", "cet", "cest", "hd", "fhd", "uhd", "sd", "4k", "am", "pm", "a.m", "p.m", "today",
        "tonight", "tomorrow",
    ];
    let w = w.trim_end_matches('.');
    WORDS.contains(&w) || w.len() > 5 && day_or_month(w)
}

/// A word that is a label at a side's outer end only when a date or time
/// follows (ticket 09 review): a day or month name of 5 letters or fewer
/// (`Wed`, `Mar`, `June`) or `at` or `on`, which may be a team's.
fn dated_word(w: &str) -> bool {
    let w = w.trim_end_matches('.');
    matches!(w, "at" | "on") || day_or_month(w)
}

/// A day or month name, or the start of one of 3 letters or more.
fn day_or_month(w: &str) -> bool {
    const DAYS: [&str; 7] = [
        "monday",
        "tuesday",
        "wednesday",
        "thursday",
        "friday",
        "saturday",
        "sunday",
    ];
    const MONTHS: [&str; 12] = [
        "january",
        "february",
        "march",
        "april",
        "may",
        "june",
        "july",
        "august",
        "september",
        "october",
        "november",
        "december",
    ];
    let w = w.trim_end_matches('.');
    w.len() >= 3 && DAYS.iter().chain(&MONTHS).any(|d| d.starts_with(w))
}

/// When the match a fixture's title names starts, as Unix time, when the
/// title gives a day and a clock time (sports hub ticket 07, SPEC 6.1):
/// a `(2026-12-08 19:45:00)` stamp, or a `2026-12-08`, `Dec 8` or `8/12`
/// date (day first) beside `7:45 PM` or `19:45`. The time is US Eastern, as the
/// measured titles are. A date without a year is the one nearest `near`.
/// A clock without a day gives none: its day could not be told.
pub fn kickoff(title: &str, near: i64) -> Option<i64> {
    let wall = stamp(title).or_else(|| {
        let minutes = i64::from(twelve_hour(title).or_else(|| clock(title))?);
        if let Some(days) = iso_date(title) {
            return Some(days * 86_400 + minutes * 60);
        }
        let (month, day) = month_day(title).or_else(|| day_slash_month(title))?;
        let year = 1970 + near.div_euclid(31_556_952);
        (year - 1..=year + 1)
            .map(|y| days_from_civil(y, month, day) * 86_400 + minutes * 60)
            .min_by_key(|w| (w - near).abs())
    })?;
    Some(eastern_to_utc(wall))
}

/// A wall time in US Eastern, written as if it were UTC, as UTC: 4 h
/// ahead from the second Sunday of March to the first of November at
/// 02:00, 5 h otherwise.
fn eastern_to_utc(wall: i64) -> i64 {
    let year = civil_year(wall.div_euclid(86_400));
    // 1 March and 1 November's weekdays; day 0 was a Thursday.
    let sunday_on_or_after = |d: i64| d + (3 - d).rem_euclid(7);
    let summer = sunday_on_or_after(days_from_civil(year, 3, 1)) + 7;
    let winter = sunday_on_or_after(days_from_civil(year, 11, 1));
    let dst = (summer * 86_400 + 7200..winter * 86_400 + 7200).contains(&wall);
    wall + if dst { 4 } else { 5 } * 3600
}

/// `(YYYY-MM-DD HH:MM` anywhere in `title`, as wall seconds.
pub(crate) fn stamp(title: &str) -> Option<i64> {
    let b = title.as_bytes();
    (0..b.len().saturating_sub(15)).find_map(|i| {
        let t = b.get(i..i + 16)?;
        let shape = t.iter().enumerate().all(|(k, c)| match k {
            4 | 7 => *c == b'-',
            10 => *c == b' ',
            13 => *c == b':',
            _ => c.is_ascii_digit(),
        });
        if !shape
            || (i > 0 && b[i - 1].is_ascii_digit())
            || b.get(i + 16).is_some_and(u8::is_ascii_digit)
        {
            return None;
        }
        let n = |at: usize, len: usize| title[i + at..i + at + len].parse::<i64>().ok();
        let (month, day, hour, minute) = (n(5, 2)?, n(8, 2)?, n(11, 2)?, n(14, 2)?);
        if !(1..=12).contains(&month) || !(1..=31).contains(&day) || hour > 23 || minute > 59 {
            return None;
        }
        Some(days_from_civil(n(0, 4)?, month, day) * 86_400 + hour * 3600 + minute * 60)
    })
}

/// A `YYYY-MM-DD` date anywhere in `title`, as days since 1970.
pub(crate) fn iso_date(title: &str) -> Option<i64> {
    let b = title.as_bytes();
    (0..b.len().saturating_sub(9)).find_map(|i| {
        let t = b.get(i..i + 10)?;
        let shape = t.iter().enumerate().all(|(k, c)| match k {
            4 | 7 => *c == b'-',
            _ => c.is_ascii_digit(),
        });
        if !shape
            || (i > 0 && b[i - 1].is_ascii_digit())
            || b.get(i + 10).is_some_and(u8::is_ascii_digit)
        {
            return None;
        }
        let n = |at: usize, len: usize| title[i + at..i + at + len].parse::<i64>().ok();
        let (year, month, day) = (n(0, 4)?, n(5, 2)?, n(8, 2)?);
        ((1..=12).contains(&month) && (1..=31).contains(&day))
            .then(|| days_from_civil(year, month, day))
    })
}

/// A month word with a day number either side of it: `Dec 8`, `8th
/// December`.
pub(crate) fn month_day(title: &str) -> Option<(i64, i64)> {
    const MONTHS: [&str; 12] = [
        "january",
        "february",
        "march",
        "april",
        "may",
        "june",
        "july",
        "august",
        "september",
        "october",
        "november",
        "december",
    ];
    let lower = title.to_lowercase();
    // A clock time stays one word, so `Dec 8 19:45` is not the 19th.
    let words: Vec<&str> = lower
        .split(|c: char| !c.is_ascii_alphanumeric() && c != ':')
        .filter(|w| !w.is_empty())
        .collect();
    let day = |w: &str| {
        let n = w.trim_end_matches(['s', 't', 'n', 'd', 'r', 'h']);
        n.parse::<i64>()
            .ok()
            .filter(|d| (1..=31).contains(d) && n.len() <= 2)
    };
    words.iter().enumerate().find_map(|(i, w)| {
        let month = MONTHS
            .iter()
            .position(|m| w.len() >= 3 && m.starts_with(w))?;
        let d = words
            .get(i + 1)
            .and_then(|w| day(w))
            .or_else(|| i.checked_sub(1).and_then(|j| day(words[j])))?;
        Some((month as i64 + 1, d))
    })
}

/// A `d/m` date: one or two digits each side of a `/`, no digit around.
pub(crate) fn day_slash_month(title: &str) -> Option<(i64, i64)> {
    let b = title.as_bytes();
    let digit = |i: usize| b.get(i).is_some_and(u8::is_ascii_digit);
    (1..b.len()).find_map(|i| {
        if b[i] != b'/' || !digit(i - 1) || !digit(i + 1) {
            return None;
        }
        let s = if i >= 2 && digit(i - 2) { i - 2 } else { i - 1 };
        let e = if digit(i + 2) { i + 3 } else { i + 2 };
        if (s > 0 && digit(s - 1))
            || digit(e)
            || (s > 0 && b[s - 1] == b'/')
            || b.get(e) == Some(&b'/')
        {
            return None;
        }
        let day: i64 = title[s..i].parse().ok()?;
        let month: i64 = title[i + 1..e].parse().ok()?;
        ((1..=31).contains(&day) && (1..=12).contains(&month)).then_some((month, day))
    })
}

/// The first `7:30 PM`, `7pm` or `7:30p` in `title`, as minutes after
/// midnight.
pub(crate) fn twelve_hour(title: &str) -> Option<u32> {
    let lower = title.to_lowercase();
    let b = lower.as_bytes();
    let digit = |i: usize| b.get(i).is_some_and(u8::is_ascii_digit);
    (0..b.len()).find_map(|i| {
        if !digit(i) || (i > 0 && (digit(i - 1) || b[i - 1] == b':')) {
            return None;
        }
        let mut j = i;
        while digit(j) {
            j += 1;
        }
        let hour: u32 = lower[i..j].parse().ok()?;
        let mut minute = None;
        if b.get(j) == Some(&b':') && digit(j + 1) && digit(j + 2) && !digit(j + 3) {
            minute = Some(lower[j + 1..j + 3].parse().ok()?);
            j += 3;
        }
        if b.get(j) == Some(&b' ') {
            j += 1;
        }
        let pm = match b.get(j) {
            Some(b'p') => true,
            Some(b'a') => false,
            _ => return None,
        };
        // `pm` or `p.m.`, or `p` alone after minutes (`7:30p`), not a
        // word such as `at` or `pts`, nor `Round 9 A`.
        let rest = &b[j + 1..];
        let word = rest.first() == Some(&b'm') || rest.starts_with(b".m");
        let tail = if word {
            &rest[if rest[0] == b'm' { 1 } else { 2 }..]
        } else {
            rest
        };
        if tail.first().is_some_and(u8::is_ascii_alphanumeric) || !word && minute.is_none() {
            return None;
        }
        let minute = minute.unwrap_or(0);
        if !(1..=12).contains(&hour) || minute > 59 {
            return None;
        }
        Some((hour % 12 + if pm { 12 } else { 0 }) * 60 + minute)
    })
}

/// The first clock time in `title` (`19:45`, `7:05`), as minutes after
/// midnight: one or two digits, `:`, two digits, no digit either side.
pub(crate) fn clock(title: &str) -> Option<u32> {
    let b = title.as_bytes();
    let digit = |i: usize| b.get(i).is_some_and(u8::is_ascii_digit);
    (1..b.len()).find_map(|i| {
        if b[i] != b':' || !digit(i - 1) || !digit(i + 1) || !digit(i + 2) || digit(i + 3) {
            return None;
        }
        let h0 = if i >= 2 && digit(i - 2) { i - 2 } else { i - 1 };
        if h0 > 0 && digit(h0 - 1) {
            return None;
        }
        let hour: u32 = title[h0..i].parse().ok()?;
        let minute: u32 = title[i + 1..i + 3].parse().ok()?;
        (hour < 24 && minute < 60).then_some(hour * 60 + minute)
    })
}

/// The year of a day counted as [`days_from_civil`] does.
fn civil_year(days: i64) -> i64 {
    civil(days).0
}

/// The year and month (1 to 12) of a day counted from 1970-01-01.
fn civil(days: i64) -> (i64, i64) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + i64::from(mp >= 10), month)
}

/// `plain`, lowercased with spaces collapsed, has a fixture pattern.
fn has_pattern(plain: &str) -> bool {
    [" v ", " vs ", " vs. "].iter().any(|p| plain.contains(p))
        || plain
            .match_indices(" @ ")
            .any(|(i, _)| !other_number(plain[i + 3..].split(' ').next().unwrap_or_default()))
}

/// Sports and their words, lowercased, matched as whole words (sports
/// hub ticket 13). Sport and league words only, no provider data.
pub(crate) const SPORTS: [(&str, &[&str]); 21] = [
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
pub(crate) enum Told {
    One(&'static str),
    Several,
}

/// [`SPORTS`]' words by their first word, each with its sport: a text's
/// words are looked up rather than every sport word searched for, which
/// took 1.9 ms for 100 rows (ticket 13).
static BY_FIRST_WORD: std::sync::LazyLock<std::collections::HashMap<&str, Vec<(&str, &str)>>> =
    std::sync::LazyLock::new(|| {
        let mut map: std::collections::HashMap<&str, Vec<(&str, &str)>> = Default::default();
        for (sport, ws) in SPORTS {
            for w in ws {
                let first = w.split(' ').next().unwrap_or(w);
                map.entry(first).or_default().push((w, sport));
            }
        }
        map
    });

/// What `text` tells, `None` with no sport word. American football's
/// words win over football's, so `college football` is the first.
pub(crate) fn tell(text: &str) -> Option<Told> {
    // Lowercased, words split by anything not a letter or digit, joined
    // by single spaces and ending in one.
    let mut words = String::with_capacity(text.len() + 1);
    for c in text.chars().flat_map(char::to_lowercase) {
        if c.is_alphanumeric() {
            words.push(c);
        } else if !words.is_empty() && !words.ends_with(' ') {
            words.push(' ');
        }
    }
    if !words.ends_with(' ') {
        words.push(' ');
    }
    let mut found: Vec<&str> = Vec::new();
    let mut at = 0;
    while at < words.len() {
        let rest = &words[at..];
        let end = rest.find(' ').unwrap_or(rest.len());
        for &(w, sport) in BY_FIRST_WORD.get(&rest[..end]).into_iter().flatten() {
            if rest.starts_with(w) && rest[w.len()..].starts_with(' ') && !found.contains(&sport) {
                found.push(sport);
            }
        }
        at += end + 1;
    }
    if found.contains(&"american football") {
        found.retain(|s| *s != "football");
    }
    match found.as_slice() {
        [] => None,
        [one] => Some(Told::One(one)),
        _ => Some(Told::Several),
    }
}

/// A hub row's sport (ticket 13): the first of its sources that
/// [`tell`]s exactly one, in the order the counts favoured: the best
/// channel's category, the competition, the best channel's name, the
/// title. `None` when none does.
pub fn sport(sources: [&str; 4]) -> Option<&'static str> {
    sources.iter().find_map(|s| match tell(s) {
        Some(Told::One(sport)) => Some(sport),
        _ => None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Sports hub ticket 28: each ` at `, dash, ` x ` or ` / ` is tried as the
    /// one between the teams.
    #[test]
    fn at_and_dashes_split_teams() {
        let at = days_from_civil(2026, 12, 25) * 86_400;
        // Every key tried, and whether one would be taken.
        let split = |t: &str| {
            let mut tried = Vec::new();
            split_teams(t, at, |k| {
                tried.push(k.to_owned());
                false
            });
            tried
        };
        let taken = |t: &str| split_teams(t, at, |k| k == "juniper v northwind");
        assert_eq!(split("Northwind at Juniper"), ["juniper v northwind"]);
        assert_eq!(split("Northwind AT  Juniper"), ["juniper v northwind"]);
        assert_eq!(
            split("Coastal Cup - Juniper – Northwind — Live"),
            ["coastal cup v juniper", "juniper v northwind"]
        );
        assert_eq!(split("Juniper x Northwind"), ["juniper v northwind"]);
        assert_eq!(split("Juniper / Northwind"), ["juniper v northwind"]);
        assert_eq!(
            split("1. FC Juniper - Harbor 88ers"),
            ["harbor 88ers v juniper"]
        );
        assert!(taken("Cup - Juniper - Northwind").is_some());
        for none in [
            "Northwind v Juniper - Live",
            "Replay: Northwind at Juniper",
            "Northwind - Juniper (Highlights)",
            "Legendás: Juniper - Northwind",
            "2019 Final: Northwind - Juniper",
        ] {
            assert_eq!(taken(none), None, "{none}");
        }
        for none in [
            "Northwind v Juniper",
            "Northwind-Juniper",
            "Live at Juniper",
            "News at 7pm",
            "at",
            "- - -",
            "",
        ] {
            assert_eq!(split(none), Vec::<String>::new(), "{none}");
        }
        // Untrusted titles: no split per dash.
        assert!(split(&"a - ".repeat(100_000)).len() <= 8);
    }

    /// 2026-12-01 00:00 UTC.
    const DEC_2026: i64 = 1_796_083_200;

    fn key(title: &str) -> Option<String> {
        detect(title, DEC_2026).map(|f| f.key)
    }

    fn competition(title: &str) -> Option<String> {
        detect(title, DEC_2026).unwrap().competition
    }

    /// Each source alone tells its sport; the first that tells one
    /// wins, a source naming two is passed over, and none tells nothing
    /// (sports hub ticket 13).
    #[test]
    fn sport_from_its_sources_in_order() {
        let none = "Harbour v Summit";
        assert_eq!(sport(["Ice Hockey", "", "", none]), Some("ice hockey"));
        assert_eq!(sport(["", "NBA", "", none]), Some("basketball"));
        assert_eq!(
            sport(["", "", "UK: Northwind Cricket ᴴᴰ", none]),
            Some("cricket")
        );
        assert_eq!(
            sport(["", "", "", "Coast Rugby: Harbour v Summit"]),
            Some("rugby")
        );
        // The category before the title.
        assert_eq!(
            sport(["Ice Hockey", "", "", "NBA: Harbour v Summit"]),
            Some("ice hockey")
        );
        // Two sports in one source tell none; the next source decides.
        assert_eq!(
            sport(["Football & Rugby", "", "", "Tennis: A v B"]),
            Some("tennis")
        );
        // American football's words win over football's.
        assert_eq!(
            sport(["", "College Football", "", none]),
            Some("american football")
        );
        // Whole words only: `nbatv` is not `nba`, `golfer` not `golf`.
        assert_eq!(sport(["NBATV", "", "Golfer Weekly", none]), None);
        assert_eq!(sport(["Events", "Coast League", "Northwind 1", none]), None);
    }

    #[test]
    fn each_pattern_alone_is_a_fixture() {
        for title in [
            "Northwind v Harbour Town",
            "Northwind vs Harbour Town",
            "Northwind vs. Harbour Town",
        ] {
            assert_eq!(
                key(title).as_deref(),
                Some("harbour town v northwind"),
                "{title}"
            );
        }
        // The key is the teams (ticket 09), so ` @ ` reads as ` v ` too.
        assert_eq!(
            key("Northwind @ Harbour Town").as_deref(),
            Some("harbour town v northwind")
        );
    }

    #[test]
    fn titles_without_a_pattern_are_not() {
        for title in [
            "",
            "Evening News",
            "Northwind-v-Harbour",
            "Juniper vsHarbour",
            "Story of Vs",
            "Juniper v",
            "email@example",
            "Quiz Night @",
        ] {
            assert_eq!(detect(title, DEC_2026), None, "{title}");
        }
    }

    #[test]
    fn at_before_a_digit_is_a_time() {
        assert_eq!(detect("Cup Show @ 19:45", DEC_2026), None);
        assert_eq!(detect("Cup Show @ 7pm", DEC_2026), None);
        // Another pattern, or another ` @ `, still makes it one, and the
        // time is not a team's.
        assert_eq!(
            key("Northwind v Juniper @ 19:45").as_deref(),
            Some("juniper v northwind")
        );
        assert_eq!(
            key("Northwind @ Juniper @ 19:45").as_deref(),
            Some("juniper v northwind")
        );
    }

    /// A team with a number in its name has one key on both sides, the one
    /// [`side_key`] gives its listed name (sports hub ticket 27).
    #[test]
    fn numbers_in_team_names() {
        for (team, folded) in [
            ("Harbor 88ers", "harbor 88ers"),
            ("88ers", "88ers"),
            ("Northwind 04", "northwind"),
            ("Coastal 1999", "coastal"),
            ("Juniper 04 Vale", "juniper vale"),
            ("1. FC Juniper", "juniper"),
            ("1899 Juniper", "juniper"),
        ] {
            assert_eq!(side_key(team).as_deref(), Some(folded), "{team}");
            for pattern in ["v", "vs", "vs.", "@"] {
                // ` @ ` before a bare number stays a time.
                let mut titles = vec![format!("Cup: {team} {pattern} Summit (HD)")];
                if pattern != "@" || !team.starts_with('1') {
                    titles.push(format!("Cup - Summit {pattern} {team} | 19:45"));
                }
                for title in titles {
                    let mut sides = [folded, "summit"];
                    sides.sort_unstable();
                    assert_eq!(key(&title), Some(sides.join(" v ")), "{title}");
                }
            }
        }
        assert_eq!(
            key("Harbor 88ers v Northwind 04").as_deref(),
            Some("harbor 88ers v northwind")
        );
        assert_eq!(key("88ers @ 77ers").as_deref(), Some("77ers v 88ers"));
        // Not a team's: only numbers on a side, as before.
        assert_eq!(teams("Power Hour - 302 vs 305"), None);
    }

    /// Numbers that are not a team's still end a side (ticket 27).
    #[test]
    fn other_numbers_end_a_side() {
        for title in [
            "Northwind v Juniper 7pm",
            "Northwind v Juniper 10h",
            "Northwind v Juniper 19h45",
            "Northwind v Juniper 2nd Half",
            "Northwind v Juniper 3rd Test",
            "Northwind v Juniper 5th Round",
            "Northwind v Juniper 4k",
            "Northwind v Juniper 1080p",
            "Northwind v Juniper 45min",
            "Northwind v Juniper 2 - 1",
            "Northwind 2 v 1 Juniper",
            "Northwind v Juniper Dec 8 19:45",
            "Northwind v Juniper Dec 08",
            "Northwind v Juniper 08 Dec 19:45",
            "Northwind v Juniper MD 6",
            "Northwind v Juniper 2026",
            "Northwind v Juniper 2026/27 Cup",
            "1st Cup 2nd Northwind v Juniper",
            "Cup Round 9 Northwind v Juniper",
            "Cup Round 09 Northwind v Juniper",
            "Cup Week 15 Northwind v Juniper",
            "Court 01 Northwind v Juniper",
            "Cup SF 02 Northwind v Juniper",
            "Northwind v Juniper 90minutes",
            "Dec 08 Northwind v Juniper",
            "08 Dec 05 Northwind v Juniper",
        ] {
            let want = if title.contains("MD 6") {
                "juniper md v northwind"
            } else {
                "juniper v northwind"
            };
            assert_eq!(key(title).as_deref(), Some(want), "{title}");
        }
        for title in [
            "Cup Show @ 19:45",
            "Cup Show @ 7pm",
            "Cup Show @ 8",
            "Cup Show @ 5a",
        ] {
            assert_eq!(detect(title, DEC_2026), None, "{title}");
        }
        assert!(detect("Juniper @ 88ers", DEC_2026).is_some());
        // A side that is only a date is empty.
        assert_eq!(teams("Cup v 8 Dec 19:45"), None);
        assert_eq!(teams("Cup Dec 8 v Juniper"), None);
    }

    /// The hub's name keeps a team's number (ticket 27).
    #[test]
    fn the_name_keeps_a_teams_number() {
        let name = |t| super::name(t).map(|(h, a)| format!("{h} v {a}"));
        for (title, want) in [
            (
                "Cup: Northwind 04 vs. Harbor 88ers (HD)",
                "Northwind 04 v Harbor 88ers",
            ),
            (
                "Cup: Harbor 88ers @ Northwind 04",
                "Harbor 88ers v Northwind 04",
            ),
            (
                "Juniper 04 Vale v 1. FC Coast",
                "Juniper 04 Vale v 1. FC Coast",
            ),
            (
                "Cup | 1. FC Coast v Juniper 04 Vale",
                "1. FC Coast v Juniper 04 Vale",
            ),
        ] {
            assert_eq!(name(title).as_deref(), Some(want), "{title}");
        }
    }

    #[test]
    fn spacing_and_case_fold() {
        let k = key("  NORTHWIND\t VS.  harbour\u{a0}Town  (HD) ");
        assert_eq!(k.as_deref(), Some("harbour town v northwind"));
        assert_eq!(key("Northwind VS Juniper"), key("juniper v northwind"));
    }

    /// The hub's name for a match (ticket 12): the sides as the title
    /// spells them, in its order, whatever is around them.
    #[test]
    fn the_name_is_the_sides_in_the_titles_order() {
        let name = |t| super::name(t).map(|(h, a)| format!("{h} v {a}"));
        for title in [
            "Coastal League | Northwind @ Juniper Dec 8 7:30 PM ET",
            "(Event 1) | Coastal: Northwind vs. Juniper (2026-12-08 19:45:00)",
            "Northwind v Juniper (HD)",
            "Northwind v Juniper ᴸᶦᵛᵉ",
            "#5 Northwind v #12 Juniper",
            "Northwind VS Juniper 19:45",
        ] {
            assert_eq!(
                name(title).as_deref(),
                Some("Northwind v Juniper"),
                "{title}"
            );
        }
        assert_eq!(
            name("Juniper vs Northwind").as_deref(),
            Some("Juniper v Northwind")
        );
        // Club tags, filler words and accents stay: only the key drops them.
        assert_eq!(
            name("The FC Coast v Atlético de Harbour").as_deref(),
            Some("The FC Coast v Atlético de Harbour")
        );
        // A side left empty: no name, so the hub shows the title.
        assert_eq!(name("Northwind v 19:45"), None);
        assert_eq!(name("Highlights"), None);
    }

    /// Sides with no lowercase letter are in title case, but codes stay
    /// as given (ticket 12).
    #[test]
    fn capitals_are_title_cased_but_codes_stay() {
        let name = |t| super::name(t).map(|(h, a)| format!("{h} v {a}"));
        assert_eq!(
            name("COASTAL LEAGUE | NORTHWIND CITY FC VS. ATLETICO DE JUNIPER | Dec 08 7:30 PM ET")
                .as_deref(),
            Some("Northwind City FC v Atletico de Juniper")
        );
        assert_eq!(
            name("CUP: AC NORTH-WEST V THE ROVERS").as_deref(),
            Some("AC North-West v The Rovers")
        );
        // Codes of 3 letters or fewer stay, beside a name or not.
        assert_eq!(name("NWC vs. JUN").as_deref(), Some("NWC v JUN"));
        assert_eq!(
            name("COASTAL '26: NWC v JUNIPER").as_deref(),
            Some("NWC v Juniper")
        );
        // One side in lowercase: both as given.
        assert_eq!(
            name("NWC v Juniper City").as_deref(),
            Some("NWC v Juniper City")
        );
    }

    /// The key is the teams alone (ticket 09): one match whatever the
    /// competition, time, date or label around them.
    #[test]
    fn the_key_is_the_teams() {
        for title in [
            "Northwind v Juniper",
            "Cup Final: Northwind v Juniper",
            "Coastal Cup - Cup Final: Northwind v Juniper",
            "(Event 1) | Coastal: Northwind vs. Juniper (2026-12-08 19:45:00)",
            "Coastal League | Northwind @ Juniper Dec 8 7:30 PM ET",
            "Cup: Northwind v Juniper, 8th December 19:45",
            "19:45 Northwind v Juniper",
            "Live: Northwind v Juniper Sat, Dec 12 1pm",
            "Coastal League: Northwind v Juniper - MD 6",
            "Northwind v Juniper (HD)",
            "Northwind v Juniper [Live]",
            "Cup • #5 Northwind v #12 Juniper • Coastal Sport",
            "Northwind v Juniper at 7 p.m. EST",
            "Northwind v Juniper Tonight",
            "Cup (FR) Round 9 Northwind v Juniper - 24/10 20:00",
            "Northwind v Juniper déc. 8",
        ] {
            assert_eq!(
                key(title).as_deref(),
                Some("juniper v northwind"),
                "{title}"
            );
        }
        // Words inside a team's name stay, in order; the sides are sorted,
        // as `@` puts the away side first and US titles often do with `vs`.
        assert_eq!(
            key("Harbour Town FC v St. Juniper Rovers").as_deref(),
            Some("harbour town v st. juniper rovers")
        );
        assert_eq!(
            key("St. Juniper Rovers @ Harbour Town FC").as_deref(),
            Some("harbour town v st. juniper rovers")
        );
        // The user's duplicates (ticket 09): superscript tags, a bracket
        // right after the home side, a dash stuck to the next word.
        for title in [
            "Northwind v Juniper ᴸᶦᵛᵉ",
            "ᴺᵉʷ Northwind v Juniper",
            "Northwind (Nor) vs. Juniper (Ned)",
            "Northwind vs Juniper -Coastal Cup MD6",
        ] {
            assert_eq!(
                key(title).as_deref(),
                Some("juniper v northwind"),
                "{title}"
            );
        }
        // A club tag at either end of a side is left out; an age group
        // is another match and stays.
        for title in ["FC Northwind v Juniper FK", "AS Northwind vs. Juniper SC"] {
            assert_eq!(
                key(title).as_deref(),
                Some("juniper v northwind"),
                "{title}"
            );
        }
        // Accents and filler words, as one match's titles differ there.
        for title in [
            "Northwind Atlético de Coast v Vølund Juniper",
            "Northwind Atletico Coast vs Volund Juniper",
            "NORTHWIND ATLÉTICO DE COAST v VØLUND JUNIPER",
            "The Northwind Atletico of Coast v Volund Juniper",
        ] {
            assert_eq!(
                key(title).as_deref(),
                Some("northwind atletico coast v volund juniper"),
                "{title}"
            );
        }
        // Fillers go before club tags, so a tag behind one goes too.
        assert_eq!(key("The FC Coast v Juniper"), key("FC Coast v Juniper"));
        assert_eq!(
            key("FC Coast v Juniper").as_deref(),
            Some("coast v juniper")
        );
        // The title kept as the key when a side is empty is folded too.
        assert_eq!(key("Cup: v Jüniper 19:45"), key("Cup: v Juniper 19:45"));
        // A side of filler words alone stays.
        assert_eq!(key("The v Juniper").as_deref(), Some("juniper v the"));
        assert_eq!(
            key("Northwind U19 v Juniper U19").as_deref(),
            Some("juniper u19 v northwind u19")
        );
        // A short day or month word, `at` or `on`, at an outer end is a
        // team's word unless a date or time follows it.
        for (title, teams) in [
            ("Northwind v Juniper Wed", "juniper wed v northwind"),
            ("Northwind v Juniper Wed (HD)", "juniper wed v northwind"),
            ("Sun Valley v Juniper", "juniper v sun valley"),
            ("Northwind v Juniper Mar", "juniper mar v northwind"),
            ("Northwind v Juniper On", "juniper on v northwind"),
            ("Northwind v Juniper Wed 19:45", "juniper v northwind"),
            ("Northwind v Juniper Wednesday", "juniper v northwind"),
            ("Northwind v Juniper on Sat, Dec 12", "juniper v northwind"),
        ] {
            assert_eq!(key(title).as_deref(), Some(teams), "{title}");
        }
        // A side left empty: the folded title, as before ticket 09.
        assert_eq!(
            key("Cup: v Juniper 19:45 x").as_deref(),
            Some("cup: v juniper 19:45 x")
        );
        assert_eq!(teams("Northwind v 19:45"), None);
    }

    /// Replays, highlights and other shows about a match are not fixtures
    /// (ticket 09): the words the counts found, and a past year or season
    /// before the teams, judged by when the programme airs.
    #[test]
    fn replays_are_not_fixtures() {
        for title in [
            "Replay: Northwind v Juniper",
            "Full Match Replay - Northwind v Juniper",
            "Northwind v Juniper (Highlights)",
            "Cup HL: Northwind v Juniper",
            "Classic Matches: Northwind v Juniper",
            "Northwind v Juniper Rewind",
            "Northwind v Juniper Condensed",
            "Preview: Northwind v Juniper",
            "Northwind v Juniper Post-Game",
            "2022: Northwind v Juniper",
            "Cup Final 2019 Northwind v Juniper",
            "2023/24 Cup: Northwind v Juniper",
            "2024-25: Northwind v Juniper",
            // Ticket 09's sample: short highlights, a condensed show and
            // a past season in two-digit form.
            "Cup - Northwind v Juniper Hls",
            "Cup - Northwind v Juniper Ext. Hls",
            // Sports hub ticket 17's guide, 2026-12-14.
            "Cup Northwind v Juniper Hlts",
            "90 in 30 : Cup 2026-27: Northwind vs. Juniper",
            "Cup 16/17: Northwind v Juniper",
            // The season ended in the summer: by December 2026 it is
            // 2026/27's turn.
            "2025/26 Cup: Northwind v Juniper",
            "Cup 25/26: Northwind v Juniper",
        ] {
            assert_eq!(detect(title, DEC_2026), None, "{title}");
        }
        for title in [
            // This year, the season under way, and a date are not.
            "2026 Cup: Northwind v Juniper",
            "2026/27 Cup: Northwind v Juniper",
            "2026-12-08 Northwind v Juniper",
            // Nor a year after the teams, or a word inside another.
            "Northwind v Juniper 2022",
            "Northwind v Juniper Highlands",
            "Dahlia Cup: Northwind v Juniper",
            // The season under way in two-digit form, a score, a date.
            "Cup 26/27: Northwind v Juniper",
            "Cup 16-17: Northwind v Juniper",
            "8/12 Northwind v Juniper",
        ] {
            assert!(detect(title, DEC_2026).is_some(), "{title}");
        }
        // A past year by when it airs: in 2023 a 2023 match is live.
        let jan_2023 = 1_672_531_200;
        assert!(detect("2023: Northwind v Juniper", jan_2023).is_some());
        assert_eq!(detect("2022: Northwind v Juniper", jan_2023), None);
        // Until July the season that started last year is under way.
        let june_2026 = 1_780_272_000;
        assert!(detect("2025/26 Cup: Northwind v Juniper", june_2026).is_some());
        assert!(detect("Cup 25/26: Northwind v Juniper", june_2026).is_some());
        assert_eq!(detect("2024/25 Cup: Northwind v Juniper", june_2026), None);
    }

    #[test]
    fn competition_is_the_prefix_before_the_pattern() {
        assert_eq!(
            competition("Coastal League: Northwind v Juniper").as_deref(),
            Some("Coastal League")
        );
        assert_eq!(
            competition("  Coastal   Cup |Northwind vs Juniper").as_deref(),
            Some("Coastal Cup")
        );
        // The first of `:` and `|`.
        assert_eq!(
            competition("Cup | Round 2: Northwind v Juniper").as_deref(),
            Some("Cup")
        );
        assert_eq!(competition("Northwind v Juniper"), None);
        assert_eq!(competition(": Northwind v Juniper"), None);
        // A clock time's `:` is not a separator.
        assert_eq!(competition("19:45 Northwind v Juniper"), None);
        assert_eq!(
            competition("Cup 19:45: Northwind v Juniper").as_deref(),
            Some("Cup 19:45")
        );
        // A `:` after the pattern is not a prefix: a time, or a note.
        assert_eq!(competition("Northwind v Juniper 19:45"), None);
        assert_eq!(competition("Northwind v Juniper: Live"), None);
        // ` @ ` before a digit is not the pattern, so the prefix includes it.
        assert_eq!(
            competition("Cup @ 7pm | Northwind v Juniper").as_deref(),
            Some("Cup @ 7pm")
        );
    }

    /// Kick-off times (ticket 07): read in New York's time, with its
    /// daylight saving, and a date without a year nearest the programme.
    #[test]
    fn kickoff_from_the_title() {
        // 2026-12-01 00:00 UTC.
        let near = days_from_civil(2026, 12, 1) * 86_400;
        let utc =
            |y, m, d, h: i64, min: i64| days_from_civil(y, m, d) * 86_400 + h * 3600 + min * 60;
        let k = |title| kickoff(title, near);
        // The stamp, in winter (UTC-5) and summer (UTC-4).
        assert_eq!(
            k("(Event 1) | Coastal: Northwind v Juniper (2026-12-08 19:45:00)"),
            Some(utc(2026, 12, 9, 0, 45))
        );
        assert_eq!(
            k("A v B (2026-07-04 19:00:00)"),
            Some(utc(2026, 7, 4, 23, 0))
        );
        // Clocks go forward at 02:00 on 8 March 2026 and back at 02:00 on
        // 1 November.
        assert_eq!(k("A v B 2026-03-08 01:30"), Some(utc(2026, 3, 8, 6, 30)));
        assert_eq!(k("A v B 2026-03-08 03:00"), Some(utc(2026, 3, 8, 7, 0)));
        assert_eq!(k("A v B 2026-10-31 23:00"), Some(utc(2026, 11, 1, 3, 0)));
        assert_eq!(k("A v B 2026-11-01 03:00"), Some(utc(2026, 11, 1, 8, 0)));
        // A month word and a clock, 12 h or 24 h.
        assert_eq!(
            k("Coastal League: A @ B Dec 8 7:30 PM ET"),
            Some(utc(2026, 12, 9, 0, 30))
        );
        assert_eq!(
            k("A v B, 8th December 19:45"),
            Some(utc(2026, 12, 9, 0, 45))
        );
        assert_eq!(k("A v B Sat, Dec 12 1pm"), Some(utc(2026, 12, 12, 18, 0)));
        assert_eq!(k("A v B Sept 12 7pm"), Some(utc(2026, 9, 12, 23, 0)));
        assert_eq!(
            k("Cup: A @ B Tue 2026-12-08 at 7:30pm EST"),
            Some(utc(2026, 12, 9, 0, 30))
        );
        // Day first.
        assert_eq!(
            k("Cup (FR) Round 9 A v B - 24/10 20:00"),
            Some(utc(2026, 10, 25, 0, 0))
        );
        // The year nearest the programme.
        let late = days_from_civil(2026, 12, 30) * 86_400;
        assert_eq!(
            kickoff("A v B Jan 2 7pm", late),
            Some(utc(2027, 1, 3, 0, 0))
        );
        assert_eq!(
            kickoff("A v B Nov 30 7pm", late),
            Some(utc(2026, 12, 1, 0, 0))
        );
        // No day, or no time: none.
        assert_eq!(k("A v B 19:45"), None);
        assert_eq!(k("A v B 7:30 PM ET"), None);
        assert_eq!(k("A v B Dec 8"), None);
        assert_eq!(k("Season 2025/26: A v B 19:45"), None);
        assert_eq!(k("A v B (2026-13-08 19:45:00)"), None);
        assert_eq!(k("Northwind v Juniper"), None);
    }

    #[test]
    fn clock_times() {
        assert_eq!(clock("A v B 19:45"), Some(19 * 60 + 45));
        assert_eq!(clock("7:05 A v B"), Some(7 * 60 + 5));
        assert_eq!(clock("A v B 2:1"), None);
        assert_eq!(clock("A v B 123:45"), None);
        assert_eq!(clock("A v B 25:00"), None);
        assert_eq!(twelve_hour("7:30 PM ET"), Some(19 * 60 + 30));
        assert_eq!(twelve_hour("12am"), Some(0));
        assert_eq!(twelve_hour("12:15p"), Some(12 * 60 + 15));
        assert_eq!(twelve_hour("A v B at 7 p.m."), Some(19 * 60));
        assert_eq!(twelve_hour("Round 2 at Harbour"), None);
        assert_eq!(twelve_hour("3 pts"), None);
        assert_eq!(twelve_hour("Round 9 A v B"), None);
        assert_eq!(twelve_hour("A v B 7:30p"), Some(19 * 60 + 30));
    }

    #[test]
    fn any_text_is_safe() {
        for title in [
            "@",
            " @ ",
            "v",
            ":",
            "|",
            " vs. ",
            "ß v İ: x",
            "\u{0}",
            "1 v 2",
            "@ 1é",
            "04 v 04 v 04",
            "é 04 v 1.",
            ". v .",
        ] {
            let _ = detect(title, DEC_2026);
        }
        assert_eq!(
            competition("İstanbul Kupası: A v B").as_deref(),
            Some("İstanbul Kupası")
        );
    }
}
