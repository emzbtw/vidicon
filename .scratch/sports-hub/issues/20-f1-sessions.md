# 20: F1 sessions in the schedule-first hub

Status: open. Blocked by: 17 (done), and the first 2027 F1 weekend.

## Goal

F1 practice, qualifying, sprint and race are hub rows at Jolpica-F1's
listed times, with the airings at them.

## Context

Split from ticket 17 on 2026-12-13 (the user's call): ticket 15 found
no F1 session in the guide's span (the 2026 season ended on 6
December), and ticket 17 said to measure the first 2027 weekend before
building the F1 match. Darts and snooker went ahead in ticket 17 on
the session shape (`listed_programme`, the `guide` source) this plugs
into. Ticket 08 does not wait for this one.

## Scope

- **Measured first:** `--probe-followed` on the first 2027 weekend,
  with Jolpica-F1's sessions in the list file: where the live airings
  fall against each session's start, and how many F1-worded programmes
  sit at a session's time on a channel whose guide names the sport.
- A Jolpica-F1 module (`schedule::Source`) returning sessions (Grand
  Prix, session name, start): no key, a custom User-Agent, 4 requests
  a second and 500 an hour, CC BY-NC-SA 4.0
  (`research/fixtures-sources.md`).
- **Match:** an airing on a channel whose guide names the sport,
  starting within the session's window as measured; later airings are
  reruns. Replay and highlight words keep a programme out.
- **Rows:** `F1: Qualifying` with the Grand Prix as the competition,
  in the motorsport section; `S`, `R` and the panel as on a match.
- SPEC 6.1, 7.1, 8.2.

## Tests

- An F1 weekend's practice, qualifying and race: one row each at the
  listed time; a replay and highlights make none.
- Two channels airing one session: one row, two airings.
- A `Grand Prix` in another sport is not an F1 session.

## Acceptance

- [ ] Tests above pass; `cargo test` and `cargo clippy` clean.
- [ ] Checked by the user on an F1 weekend.
- [ ] `security-audit` (guidance mode) of the Jolpica fetch; findings
  fixed.
- [ ] `code-review` of the ticket's diff; findings fixed.

## Out of scope

- Live timing, results, other motorsport series.
