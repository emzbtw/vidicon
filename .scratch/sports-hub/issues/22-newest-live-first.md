# 22: Newest live matches first

Status: done (2026-12-14). Blocked by: none.

## Goal

The hub's top row is the match that kicked off last, of those live:
the one with the most left to watch.

## Context

The user's call (2026-12-14): a match that has just gone live should
be at the top of the hub. Today both hubs are in kick-off order (SPEC
8.2), so live rows come first, oldest first: a match 2 h in, nearly
over, sits above one that started 2 min ago. On the M3U provider an
event channel's long-live run can hold the top for hours.

Rows are read in pages that seek after the last row's position:
`store::fixtures` after `(kickoff, fixture)` in the guide-first hub,
`listed_query` after `(first, sport, start, key)` in the
schedule-first hub (ticket 19). The order lives in those queries, not
in a sort after them.

## Scope

- **Guide-first hub:** live rows (started, not ended) first, latest
  start first; then the rows to come, in kick-off order. Ties by key,
  as now (live ties in reverse key order: see Notes).
- **Schedule-first hub:** the same order within each sport's section.
  A section with a live row ranks by its latest live start, latest
  first; sections with none follow, by their next kick-off; ties by
  name. The heading's right side is unchanged (`Live now`, `Next
  22:15`).
- **Seek pages** on the new order: a row's position carries whether
  it is live, so a page boundary between the two blocks reads neither
  twice nor skips one. `now` is the query's, so a page read at one
  minute and the next at another stay one order; the minute tick
  reads again from the top, as it does now.
- **When a match goes live** at a minute tick it moves to the top;
  the selection stays on its match (as the tick already keeps it), and
  the list scrolls only to keep the selection in view.
- **The filter** keeps its best-match order (ticket 06), unchanged.
- **Sessions** (ticket 17) are rows like the others.
- SPEC 8.2; `docs/perf/sports-hub.md` with a page's time on the stress
  guide for both hubs (budget 16 ms, last 0.77 ms and 2.45 ms).

## Tests

- Guide-first: two live rows and two to come: the later-started live
  row first, then the other live, then the two to come by kick-off.
- Pages of 1 across the live and to-come blocks read every row once,
  in order.
- Schedule-first: a section whose live row started last comes before
  one whose live row started earlier; a section with nothing live comes
  after both; within a section, live latest first, then to come.
- A row that goes live between two reads moves to the top.

## Acceptance

- [x] Tests above pass; `cargo test` and `cargo clippy` clean.
- [x] A page within budget on the stress guide, both hubs; numbers in
  `docs/perf/sports-hub.md`.
- [x] Screenshot of the guide-first hub on the demo provider with two
  live rows, checked for order (not committed: ticket 08 takes the
  milestone's). Four live rows, 02:30, 02:00, 01:30 and 01:00, then
  `03:00 Today` (2026-12-14).
- [x] Checked by the user on a match day: a match just gone live is
  at the top.
- [x] `code-review` of the ticket's diff; findings fixed.

No new fetch or untrusted input: no `security-audit` box.

## Notes

- Live rows at one kick-off are in reverse key order in the guide-first
  hub, not in key order: so the live block reads `programme_fixture`
  backwards with no sort. In key order, each page sorted the whole live
  block, 35 to 74 ms a page with 7.4k rows live on the stress guide
  (`docs/perf/sports-hub.md`). The key is the teams' normalised names,
  an order the screen does not show. The schedule-first hub keeps ties
  by key.

## Out of scope

- Ordering by time left from a source's end time or live scores.
- Notifying when a followed match goes live.
