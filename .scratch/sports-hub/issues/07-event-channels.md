# 07: One hub row per match

Status: done. Blocked by: 04 (done).

## Goal

The hub lists each match once, at the time it is played, instead of
once for every 2 h placeholder slot an event channel's guide fills
with it.

## Context

SPEC 6.1, "Fixtures in the hub window" (counted 2026-12-08, after
ticket 04): about 22k hub rows are about 2.6k matches on the Xtream
provider, and about 21k rows are 2.9k matches on the M3U provider.
Over 90 % of rows come from matches listed at 5 or more starts, nearly
all back to back on one channel: event channels repeat `A vs B` in
every slot until the event. Ticket 04 keys a row on `(start,
fixture)`, so each slot is a row. A slot that airs now shows `LIVE`
hours before the match. `docs/milestones/sports-hub.md`, "Carried into
the hub tickets". SPEC 6.1, "Fixtures in the guide": about 85 % of
fixture titles carry a clock time, every fixture programme is 2 h.

This replaces the earlier scope of this ticket (event channels as a
second source): the counts show the guide already lists them, too
often rather than too rarely.

## Scope

- **Measure first**, counts only, on both providers (a `--probe-*`
  flag or a read-only script, as ticket 01 did): of the runs (one
  channel, one fixture, back to back), how many have a clock time in
  the title; how that time compares with the run's slots (inside the
  last slot, the first, none) and in which time zone (UTC, local, the
  provider's offset, SPEC 6.1); how many runs have no time; how long
  runs are. Findings rounded in SPEC 6.1.
- **A match's start:** from those numbers, the title's time when it
  has one, read in the zone the counts show; otherwise the start of
  the run's last slot or first slot, whichever the counts favour.
  Stored by the import beside `fixture` (ticket 03) if reading it at
  query time breaks the hub's budgets (`docs/perf/sports-hub.md`).
- **One row per match:** a channel's back-to-back run of one fixture
  is one programme for the hub, at the match's start, 2 h long unless
  the run says otherwise. Rows stay keyed across channels as in 04,
  so the same match on two event channels is one row with `+1`.
- **LIVE** only from the match's start to its end, not while a
  placeholder slot airs. A run whose match has ended leaves the hub.
- The panel's times, status and progress follow the match, not the
  slot. Paging, the count and `G` keep 04's budgets at the new row
  count (about 3k rows, plus fixtures off event channels).
- SPEC 8.2 and 6.1.

## Tests

- A run of five slots with `19:45` in the title: one row at 19:45,
  LIVE only from 19:45, gone after the match ends.
- A run without a time: one row at the chosen fallback.
- The same match on two event channels: one row, `+1`.
- A fixture on an ordinary channel (one slot): unchanged from 04.
- The count and paging over collapsed runs.

## Acceptance

- [x] Measured on both providers; numbers in SPEC 6.1 (`--probe-runs`).
- [x] Tests above pass; `cargo test` and `cargo clippy` clean.
- [x] Budgets re-measured in `docs/perf/sports-hub.md`: met on the
  user's data; over at the 38k-row stress case, recorded there.
- [x] Checked on both providers by the user: one row per match
  (2026-12-08). Runs are one row; the duplicates left are airings and
  title wording, moved to ticket 09.
- [x] `code-review` of the ticket's diff; findings fixed (a1fb227,
  5d8cbf3; the `d/m` zone noted in SPEC 6.1).

## Out of scope

Grouping by sport or competition: counted again on the collapsed rows
after this ticket, then a ticket of its own if the numbers support it
(milestone, "Grouping by sport"). Event channels whose guide has no
fixture at all.
