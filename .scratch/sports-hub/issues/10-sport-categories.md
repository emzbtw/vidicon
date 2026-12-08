# 10: Sport categories

Status: done. Blocked by: 09 (done).

## Goal

The hub lists matches only from channels in the categories the user
marks as sport, so court shows, films, game shows and news whose titles
have ` vs ` stay out.

## Context

Ticket 09's sample (2026-12-08): of 40 upcoming hub rows on ordinary
channels with no title kick-off, the user marked 10 as not a match
(court shows, a film, game shows, news, a car show), 3 as reruns and 27
as unknowable from the guide. Every one of the 10 was on a channel whose
name and category have no sport word. A fixed word list would also drop
real matches (a club's own channel, a regional league, high school
sports), so the user chose a setting (2026-12-08): they pick the sport
categories per provider. About 30 and 24 shown live categories name a
sport (SPEC 6.1, ticket 01).

## Scope

- **Measure first** (counts only): hub rows by whether their channels'
  categories name a sport, by kind (event channel, title kick-off,
  ordinary with none), on both providers.
- **The setting:** per provider, a set of live categories marked sport,
  stored by `category_id` (beside `category_override`, or a column on
  it), kept across imports as overrides are. A migration adds it.
- **Where it is set:** proposed: manage mode on Live, a key (`s`) and a
  click on a row's pill toggles `Sport`, and the hub's empty or header
  text points there. To settle with the user before building.
- **The hub:** with any category marked, a row needs a channel in a
  marked category; with none marked, it lists as now. Paging, the count
  and `G` keep 04's budgets (`docs/perf/sports-hub.md`); an index if
  the read needs one.
- SPEC 5, 8.2 and the hub's text.

## Open questions

- Where the setting lives (above), and whether the hub offers to mark
  categories the first time it opens with none marked.
- Whether event channels outside marked categories still count: they
  carry title kick-offs and are almost all sport.

## Measured and decided (2026-12-08)

`--probe-runs` (ticket 10 section), Xtream then M3U: about 1,040 and 1,080
rows. Every channel in a category with a sport word about 220 and 64, some
53 and 280, none about 770 and 740. Of the none: event channels with a title
kick-off about 420 (all but one) and 290 (all), without 67 and 130, ordinary
channels 290 and 320. They sit on 41 and 42 categories without a sport
word, 8 and 10 of them holding 80 %. Shown live categories with
channels: about 200 and 160, 33 and 34 with a sport word.

Decided with the user:

- **Where:** manage mode on Live. Ctrl+S toggles the selected
  category's mark (plain `s` types into the filter there), and a click
  on a `Sport` pill on the row. Not on Movies or Series.
- **Event channels:** no exception. With any category marked, a row
  needs a channel in a marked one; the user marks event categories too.
- **None marked:** the hub lists as now, with a hint line in its
  header pointing to manage mode. Gone once one is marked.

## Tests

- No category marked: the hub lists as before.
- Categories marked: a fixture on a channel outside them has no row;
  one on two channels, one inside, keeps its row with that channel only.
- The marks survive an import that renames or reorders categories.
- The count and paging over the filtered rows.

## Acceptance

- [x] Measured on both providers; numbers in SPEC 6.1.
- [x] Tests above pass; `cargo test` and `cargo clippy` clean.
- [x] Budgets met in `docs/perf/sports-hub.md`: count and `G` met; with
  categories marked the first page of 100 is 17.4 to 17.7 ms on the
  Xtream provider (16 ms budget), accepted by the user (2026-12-08).
- [x] Checked on both providers by the user (2026-12-08).
- [x] `code-review` of the ticket's diff; findings fixed (2026-12-08): an
  earlier airing on an unmarked channel hid the marked one's row (about
  50 and 25 matches lost), so the earlier-airing lookup now checks the
  marks too, with a test; a gone category's mark no longer admits
  channels (`MARKED` joins `category` for both checks); the hub hint
  says `in the list` (`e` does nothing in the hub); SPEC 6.1's "every
  such row" was all but one of about 420; the 8.2 sentence on marked categories
  reworded; `repoint_category_overrides` is `repoint_category_marks`;
  the probe's kind match is `Run::kind`. Left: `toggle_sport` runs two
  statements without a transaction (one writer, each atomic); the
  migration tests' `DROP TABLE` list grows with each table; an earlier
  airing on a hidden channel still hides a row, as before this ticket;
  with every marked category hidden the hub is empty, not every
  category.
