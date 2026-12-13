# 17: Sessions in the schedule-first hub (darts, snooker)

Status: open. Blocked by: 16 (done).

## Goal

Followed competitions played as sessions (a darts or snooker
tournament's sessions) are hub rows, with the airings at them.

## Context

A session has no two sides, so the guide's `A v B` detection never
sees it. Ticket 15 picked no schedule source for darts and snooker:
the guide's words and slot times alone. Ticket 16 builds the sources,
settings, fetch and hub rows this plugs into; ticket 19 the sections
it lands in.

F1 was split out to ticket 20 on 2026-12-13 (the user's call): no F1
session is in the guide's span until the first 2027 weekend, which is
measured before the F1 match is built.

The guide on 2026-12-13 (`--probe-followed`, a day back to 48 h
ahead, Xtream then M3U): darts about 470 and 490 programmes, 26 and 66 saying
`live`; snooker about 230 and 54, 6 and 16 `live`. Xtream's `live` darts sit
at the World Championship's 12:30 and 19:00 UTC sessions; M3U's are
event channels' slots every 2 h.

## Scope

- **A `guide` source** (`schedule::Source`) with no requests: its
  catalogue is `guide:darts` (`PDC`) and `guide:snooker` (`WST`),
  picked in Settings as any competition.
- **Match** (decided with the user, 2026-12-13: build the `live` rule,
  then count the unflagged ones against the user's check on a World
  Championship day): a programme from a day back to 3 days ahead whose
  title has the word `live` and the sport's words (ticket 13's), and
  no replay or highlight word (ticket 09's). No check that the channel
  airs the sport: on 2026-12-13 a channel with 5 or more of the
  sport's programmes (ticket 15's bar) left out most of the main
  channels' `live` airings, which list 1 to 3, and `live` with the
  sport's words had no stray hits. An event channel's run
  (the same title on 3 or more slots back to back) is left out unless
  its title gives the start. Airings of one sport whose times overlap
  or touch are one session, at the start most of them give.
- **Rows:** the session's title without `Live`, in its sport's section
  (ticket 19) with the competition's badge; the sport's icon (darts
  and snooker icons added). `S`, `R` and the panel work as on a match.
- Stored per provider: sessions in `listed_event`, their programmes in
  a `listed_programme` table (migration), rebuilt on each rematch.
- SPEC 6.1, 7.1, 8.2.

## Tests

- A darts session and a snooker session, each one row.
- Two channels airing one session: one row, two airings.
- A replay and highlights make none; nor does an event channel's run.

## Acceptance

- [x] Tests above pass; `cargo test` and `cargo clippy` clean.
- [ ] Checked by the user on a darts or snooker day; the unflagged
  programmes at the sessions' hours counted against it.
- [x] `code-review` of the ticket's diff; findings fixed (2026-12-13,
  since `2444f09`). Fixed: with only guide sports followed and no
  session today the header said `Fetching schedules` for good (a read
  guide entry now counts as stored); Settings summed a session over
  providers (counted once per start); the session SQL shared by the
  rows and the filter's texts; the count wording in one place;
  `follow_unfetched` takes a `Competition`; this ticket's window and
  the dropped channel check written down. Left: a titled run's `R`
  records its slot, not from the title's start as a match's does
  (left for the user's check); a session's id is its
  provider and start, so it changes if the start most airings give
  moves (the selection moves to the row after it); `Guide` implements
  `Source` with no requests (so Settings, `follow` and the badges need
  nothing new).

No new fetch: the `guide` source reads the stored guide only, so no
`security-audit` box.

## Out of scope

- F1: ticket 20.
- Live timing, results, other motorsport series.
