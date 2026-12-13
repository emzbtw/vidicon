# 17: Sessions in the schedule-first hub (F1, darts, snooker)

Status: open. Blocked by: 16 (done).

## Goal

Followed competitions played as sessions (F1 practice, qualifying,
sprint and race; a darts or snooker tournament's sessions) are hub
rows from their listed times, with the airings at them.

## Context

A session has no two sides, so the guide's `A v B` detection never
sees it: motorsport was told on 1 and 0 hub rows (2026-12-13). Ticket
15 measures whether the competition's words in a title, category or
channel name and the listed time find the live airing, and picks the
sources; ticket 16 builds the sources, settings, fetch and hub rows
this plugs into.

## Scope

- A Jolpica-F1 module returning sessions (Grand Prix, session name,
  start). Darts and snooker have no source (ticket 15): a `guide`
  entry whose sessions are programmes with the sport's words.
- **F1, measured first:** ticket 15 found no session in the guide's
  span (the 2026 season had ended). Run `--probe-followed` on the
  first 2027 weekend before building the F1 match.
- **Match:** for F1, an airing on a channel whose guide names the
  sport, starting within the session's window as measured; later
  airings are reruns. For darts and snooker, a programme saying `live`
  on a channel that airs the sport (ticket 15: about 100 and 44 darts
  programmes); how many unflagged ones at the same hours are live is
  counted against the user's check first. Replay and highlight
  words keep a programme out, as for matches.
- **Rows:** `F1: Qualifying` with the Grand Prix as the competition;
  a darts or snooker session by its tournament and session; the sport's
  icon (ticket 13; darts and snooker icons added if missing). `S`, `R`
  and the panel work as on a match.
- SPEC 6.1, 7.1, 8.2.

## Tests

- An F1 weekend's practice, qualifying and race: one row each at the
  listed time; a replay and highlights make none.
- Two channels airing one session: one row, two airings.
- A `Grand Prix` in another sport is not an F1 session.
- A darts session and a snooker session, each one row.

## Acceptance

- [ ] Tests above pass; `cargo test` and `cargo clippy` clean.
- [ ] Checked by the user on an F1 weekend and a darts or snooker day.
- [ ] `security-audit` (guidance mode) of any new fetch; findings
  fixed.
- [ ] `code-review` of the ticket's diff; findings fixed.

## Out of scope

- Live timing, results, other motorsport series.
