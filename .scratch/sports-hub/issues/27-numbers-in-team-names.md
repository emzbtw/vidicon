# 27: Team names with numbers in them

Status: done. Blocked by: none. Started from `6dd31e4`.

## Goal

A team with a number in its name matches its listed event wherever the
number is, on either side of the title, and its name shows whole in the
hub.

## Context

The user's report (2026-12-25): a listed basketball match was on the
hub with the Xtream provider and missing with the M3U one, whose guide
had it on about 30 channels.

`sides` (`src/fixture.rs`) ends a side at any word starting with a
digit, to keep dates, times and scores out. `side_key` reads listed
names through the same rule. So, with invented names:

| Name | As the home side | As the away side |
|---|---|---|
| `Harbor 88ers` | empty | `harbor` |
| `88ers` | empty | empty |
| `Northwind 04` | empty | `northwind` |
| `Coastal 1999` | empty | `coastal` |
| `Juniper 04 Vale` | `vale` | `juniper` |
| `1. FC Juniper` | `juniper` | empty |
| `1899 Juniper` | `juniper` | empty |

- **Empty in the guide:** the whole title becomes the key, which
  matches only if the text on the other side of ` v ` happens to be
  exactly a team. That is how the Xtream provider's row appeared, with
  two of its airings.
- **Empty in the listing:** the side has no keys, so the event can only
  match on its other team. On 2026-12-25 this was 8 of about 220 events
  from ESPN: 5 of basketball, 2 of American football, 1 of football.
  Other football names lose one spelling and keep a shorter one.
- **` @ ` before a digit** is read as a time by `has_pattern` and
  `sides`, so `Juniper @ 88ers` is not a fixture at all.

Distinct fixture titles over 8 days, about 4,000 and 2,300 on the two
providers, by where the number is (rough patterns, 2026-12-25):

| Shape | Xtream | M3U | What the number is |
|---|---|---|---|
| home ends in digits and letters | 33 | 15 | mostly teams |
| away starts with digits and letters | 11 | 9 | teams, and times, decades and engine power |
| later in the away side, digits and letters | 31 | 24 | mostly `1st`, `2nd`, `3rd`; a few teams |
| home ends in a bare number | 12 | 7 | teams, ages, a year |
| away starts with a bare number | 8 | 2 | mixed |
| a bare number inside the home side | 14 | 3 | mixed |
| a bare number inside the away side | 3 | 3 | mixed |

## Scope

- **Digits then letters (`88ers`) are part of the name**, on both sides
  and after ` @ `, unless the word is a time (`7pm`, `10h`, `19h45`),
  an ordinal (`1st`, `2nd`, `3rd`, `5th`), a quality (`4k`, `8k`,
  `1080p`) or a length (`45min`). Those still end a side.
- **A bare number next to the pattern** (`Northwind 04 vs.`, `vs. 1. FC
  Juniper`, `vs. 1899 Juniper`) is passed over, as a bracket there is,
  and is not in the key, so `Northwind 04` and `Northwind` are one team
  whichever side they are on.
- **A bare number inside a name** (`Juniper 04 Vale`) gives one key on
  both sides. A date, score, match day or year inside a title must
  still end a side (`Juniper 2 - 1 Northwind`, `Juniper Dec 8 19:45`,
  `MD 6`). If no rule separates the two in the counts, take listed
  names whole in `side_key` and leave guide titles as they are; write
  down which.
- **` @ ` before a bare number or a time** stays a time.
- **Names shown** (`fixture::name`, ticket 12) keep the number:
  `Northwind 04`, `Harbor 88ers`.
- **Stored data:**
  - The guide is keyed again by the next migration. `rekey_fixtures`
    reads only rows already marked, so titles newly fixtures by ` @ `
    need `fill_fixtures`, or a pass over unmarked ` @ ` titles. A row
    newly marked also needs its kick-off (`fill_kickoffs`). Time it on
    a copy of the user's database.
  - `listed_event` holds keys only, not the names they came from, so
    the migration cannot rebuild them. Clear `listed_fetch`, which
    makes every request due; the stored events stay until each answer.
  - A scheduled recording stores its match's key
    (`recording.fixture`): check that one made before the migration
    still follows its match.
- SPEC 3 (Fixtures), 6.1, 7.1 where they give the digit rule.

## Tests

Invented names only.

- Each row of the first table: the same key on both sides, with `v`,
  `vs`, `vs.` and `@`, and `side_key` equal to the title's side.
- `Juniper @ 88ers` is a fixture; `Cup Show @ 19:45`, `@ 7pm` and
  `@ 8` are not.
- Times, ordinals, qualities, lengths, dates, scores, match days and
  years after a side still end it. The existing `fixture.rs` tests pass
  unchanged.
- `fixture::name` keeps the number.
- `match_listed`: an event whose home, away or both teams have numbers
  matches its airings, both sides named.
- The migration: a stored title is keyed again, a `Juniper @ 88ers` row
  becomes a fixture with its kick-off, `listed_fetch` is empty and
  `listed_event` is not.

## Acceptance

- [x] Tests above pass; `cargo test` and `cargo clippy` clean.
- [x] Counted before and after on both providers: listed events with an
  empty side (none left from ESPN), airings matched
  (`--probe-listed`), and every distinct title whose key changed read
  for wrong ones. Rounded counts only in the repo.
- [x] The migration's time on a copy of the user's database written
  here: 8.4 s, release build.
- [x] Checked by the user: a match of a team with a number in its name
  is on the hub with both providers (one match, 2026-12-25; no other was
  listed then).
- [x] `security-audit` (guidance mode) of the diff, as it parses
  untrusted titles (panics on slicing, running time); findings fixed.
- [x] `code-review` of the ticket's diff; findings fixed.

## Outcome (2026-12-25)

**Numbers inside a name.** Inside a home side, all but the zero-led ones
were the competition's (`Week 15 Northwind`, `SF 1 Northwind`). So only
`01` to `09` after a word of the name is passed over, unless that word
counts something (`Round`, `Court`, a month). Listed names are read by
the same rule, not whole, so that they equal the guide's sides.

**Counted on a copy of the user's database, both runs at the same
moment:**

| | Xtream before | after | M3U before | after |
|---|---|---|---|---|
| hub airings | about 2,370 | about 2,390 | about 2,810 | about 2,940 |
| hub rows | 20 | 20 | 25 | 27 |
| airings of the last 24 h | 80 | 99 | about 310 | about 430 |

- 8 listed events from ESPN had an empty side, none after. The names
  were not fetched again: the keys of those 8 were filled in by hand on
  the copy, as `side_key` gives them.
- No listed event lost its match; 4 gained one, over both providers.
- About 120 distinct titles changed key or name. Each was read: the odd
  ones are car shows and news programmes, which no listed event names.

**Security:** slices are at pattern or whole-word boundaries, and the
time is linear: a title of 1.6 MB takes about 60 ms. No findings.

**Not covered:**

- Any other bare number inside a name (`TSV 1860 Juniper`) still gives
  `juniper` as the home side and `tsv` as the away side.
- The name shown loses a number at a side's outer end when it may be a
  year or a date: `1899 Juniper v`, `v Coastal 1999`. The key is right.
- A year right before the pattern is now a team's, not a past match's
  (`Coastal 1999 v` was a replay), so `Northwind 2019 v Juniper` is a
  fixture. It shows only if it airs at a listed event's time.

## Out of scope

- Titles with ` at `, ` - ` or another separator: ticket 28.
- Nicknames and abbreviations the schedule source does not give.
