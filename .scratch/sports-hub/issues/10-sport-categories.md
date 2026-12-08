# 10: Sport categories

Status: open. Blocked by: 09.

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

## Tests

- No category marked: the hub lists as before.
- Categories marked: a fixture on a channel outside them has no row;
  one on two channels, one inside, keeps its row with that channel only.
- The marks survive an import that renames or reorders categories.
- The count and paging over the filtered rows.

## Acceptance

- [ ] Measured on both providers; numbers in SPEC 6.1.
- [ ] Tests above pass; `cargo test` and `cargo clippy` clean.
- [ ] Budgets met in `docs/perf/sports-hub.md`.
- [ ] Checked on both providers by the user.
- [ ] `code-review` of the ticket's diff; findings fixed.
