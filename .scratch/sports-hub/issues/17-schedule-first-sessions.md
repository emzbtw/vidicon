# 17: Sessions in the schedule-first hub (darts, snooker)

Status: done (2026-12-14). Blocked by: 16 (done).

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
  Championship day; widened 2026-12-14, see Unflagged airings): a
  programme from a day back to 3 days ahead whose title has the word
  `live` and the sport's words (ticket 13's), and
  no replay or highlight word (ticket 09's). No check that the channel
  airs the sport: on 2026-12-13 a channel with 5 or more of the
  sport's programmes (ticket 15's bar) left out most of the main
  channels' `live` airings, which list 1 to 3, and `live` with the
  sport's words had no stray hits. An event channel's run
  (the same title on 3 or more slots back to back) is left out unless
  its title gives the start. Airings of one sport whose times overlap
  or touch are one session, at the start most of them give.
- **Unflagged airings** (counted 2026-12-14, the user's call to change
  the rule; supersedes `live` alone in the Match bullet): with darts
  sessions put at 12:30 and 19:00 UTC from 13 to 16 December, programmes
  with the darts words but no `live` starting 30 min before to 15 min
  after a session outnumbered the `live` ones on both providers, about
  45 to 30 on Xtream and 35 to 10 on M3U. Most were the main broadcast
  in other countries' languages; M3U's `live` was in superscript
  letters (`ᴸᶦᵛᵉ`), which the word check missed, and highlights were
  written `Hlts`. So a programme with the sport's words and no `live`
  joins a session it starts 0 to 15 min after; superscript letters are
  folded; `hlts` is a highlight word. It makes no session alone:
  snooker replays start together on 25 to 60 channels with up to 10
  titles each night. A session is titled from its `live` airings. On a
  copy of the user's database the 14 December evening darts session
  has about 60 airings on Xtream. Still missed: a session no airing
  calls `live` (Xtream's afternoon one on 14 December).
- **Rows:** the session's title without `Live`, in its sport's section
  (ticket 19) with the competition's badge; the sport's icon (darts
  and snooker icons added). `S`, `R` and the panel work as on a match.
- Stored per provider: sessions in `listed_event`, their programmes in
  a `listed_programme` table (migration), rebuilt on each rematch.
- SPEC 6.1, 6.5, 7.1, 8.2.

## Tests

- A darts session and a snooker session, each one row.
- Two channels airing one session: one row, two airings.
- A replay and highlights make none; nor does an event channel's run.
- Airings without `live` at the session's start or up to 15 min after
  join it; a build-up before it and replays on their own make none;
  `ᴸᶦᵛᵉ` reads as `Live`.

## Acceptance

- [x] Tests above pass; `cargo test` and `cargo clippy` clean.
- [x] Checked by the user on a darts or snooker day; the unflagged
  programmes at the sessions' hours counted against it (counted
  2026-12-14, rule changed; checked by the user in the app during a
  live darts session, 2026-12-14, with ticket 23's rule).
- [x] `code-review` of the ticket's diff; findings fixed (2026-12-13,
  since `3d6c537`). Fixed: with only guide sports followed and no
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
  nothing new). Again 2026-12-14 for the unflagged rule, since
  `653d3bf`: provider titles in a test and exact counts here replaced
  by invented and rounded ones; the 15 min edge tested; the session
  being built is a named struct. Left: `fold` keeps its letters in two
  parallel strings, and clones each programme to fold its title.

No new fetch: the `guide` source reads the stored guide only, so no
`security-audit` box.

## Out of scope

- F1: ticket 20.
- Live timing, results, other motorsport series.
