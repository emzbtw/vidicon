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
