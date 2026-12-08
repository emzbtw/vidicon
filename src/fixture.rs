//! Fixtures in the guide (sports hub ticket 03, SPEC 6.1): a programme
//! whose title names a match, found by title alone with the patterns
//! ticket 01 measured. The import marks each as it writes programmes
//! (`store::insert_programme`), so the hub reads only those rows.

/// What a fixture's title gives.
#[derive(Debug, PartialEq, Eq)]
pub struct Fixture {
    /// The title lowercased, spaces collapsed, ` vs ` and ` vs. ` as
    /// ` v `: with the start, one row per fixture across channels.
    pub key: String,
    /// The prefix before the first `:` or `|`, when that comes before the
    /// pattern, trimmed.
    pub competition: Option<String>,
}

/// The fixture `title` names, if it has ` v `, ` vs `, ` vs. ` or ` @ `
/// in any case and spacing. ` @ ` before a digit is a time (`@ 19:45`),
/// not a fixture.
pub fn detect(title: &str) -> Option<Fixture> {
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
    if !has_pattern(&plain) {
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
        key: plain.replace(" vs. ", " v ").replace(" vs ", " v "),
        competition,
    })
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

/// Days since 1970-01-01 of a proleptic Gregorian date.
fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * (m + if m > 2 { -3 } else { 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// The year of a day counted as [`days_from_civil`] does.
fn civil_year(days: i64) -> i64 {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    yoe + era * 400 + i64::from(mp >= 10)
}

/// `plain`, lowercased with spaces collapsed, has a fixture pattern.
fn has_pattern(plain: &str) -> bool {
    [" v ", " vs ", " vs. "].iter().any(|p| plain.contains(p))
        || plain
            .match_indices(" @ ")
            .any(|(i, _)| !plain[i + 3..].starts_with(|c: char| c.is_ascii_digit()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(title: &str) -> Option<String> {
        detect(title).map(|f| f.key)
    }

    fn competition(title: &str) -> Option<String> {
        detect(title).unwrap().competition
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
                Some("northwind v harbour town"),
                "{title}"
            );
        }
        // ` @ ` is not folded: the ticket folds only `vs` and `vs.`.
        assert_eq!(
            key("Northwind @ Harbour Town").as_deref(),
            Some("northwind @ harbour town")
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
            assert_eq!(detect(title), None, "{title}");
        }
    }

    #[test]
    fn at_before_a_digit_is_a_time() {
        assert_eq!(detect("Cup Highlights @ 19:45"), None);
        assert_eq!(detect("Cup Highlights @ 7pm"), None);
        // Another pattern, or another ` @ `, still makes it one.
        assert_eq!(
            key("Northwind v Juniper @ 19:45").as_deref(),
            Some("northwind v juniper @ 19:45")
        );
        assert_eq!(
            key("Northwind @ Juniper @ 19:45").as_deref(),
            Some("northwind @ juniper @ 19:45")
        );
    }

    #[test]
    fn spacing_and_case_fold() {
        let k = key("  NORTHWIND\t VS.  harbour\u{a0}Town  (HD) ");
        assert_eq!(k.as_deref(), Some("northwind v harbour town (hd)"));
        assert_eq!(key("Northwind VS Juniper"), key("northwind v juniper"));
        // The clock time and the bracketed tag stay in the key.
        assert_ne!(
            key("Northwind v Juniper 19:45"),
            key("Northwind v Juniper 20:00")
        );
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
        for title in ["@", " @ ", "v", ":", "|", " vs. ", "ß v İ: x", "\u{0}"] {
            let _ = detect(title);
        }
        assert_eq!(
            competition("İstanbul Kupası: A v B").as_deref(),
            Some("İstanbul Kupası")
        );
    }
}
