# 06: Filter the hub

Status: done. Blocked by: 04 (done).

## Goal

Type to narrow about 40k rows to a team, competition or channel.

## Context

`docs/milestones/sports-hub.md`, "Requirements" ("Filter"). SPEC 8.5
(search), and how the guide grid reuses it (8.2). `src/search.rs`.

## Scope

- `/` filters the hub's rows on title (so team), competition and the
  channels carrying the row, using the main screen's search matching;
  Enter keeps the filter, Esc clears, as elsewhere. The title is the
  provider's, not the row's shorter name (ticket 12), so a word left
  out of the name still finds the row.
- Per keystroke time within SPEC 10's 16 ms at about 40k rows,
  recorded in `docs/perf/sports-hub.md`.
- SPEC 8.2, 8.3, 8.5 and the keys panel.

## Tests

- Matching on a team, a competition, a channel that is not the best
  one; clearing; keeping.
- The timing at about 40k rows.

## Acceptance

- [x] Tests above pass; `cargo test` and `cargo clippy` clean.
- [x] `code-review` of the ticket's diff; findings fixed.

## Out of scope

Followed teams (milestone "Later").
