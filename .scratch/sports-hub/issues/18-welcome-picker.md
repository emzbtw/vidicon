# 18: Pick followed competitions from the hub

Status: done (2026-12-14). Blocked by: 16 (done).

## Goal

With no competition followed, the hub offers to pick some at once, so a
new user reaches the schedule-first hub without finding Settings › Sports.

## Context

The user's idea (2026-12-13, during ticket 16). Ticket 16 built the
catalogue per source (`schedule::Source::catalogue`), the `follow` key and
Settings › Sports' switches that save it. This is a second way into the
same list, not a second list.

## Scope

- With `follow` empty, opening the hub shows a panel over it: the
  sources' catalogues grouped by sport, `j`/`k` to move, Enter or a click
  to follow or unfollow (saved as Settings › Sports saves), `Done` to
  close; Esc skips it and shows the guide-first hub.
- Shown until dismissed: the dismissal is kept (`app_state`), so it does
  not come back each `b`. Settings › Sports stays the place to change it
  later; the guide-first hub's header says so.
- A config that is managed (SPEC 4.2): the panel says why nothing saves,
  as Settings does.
- Full mouse support; keys panel (`?`); SPEC 8.2, 8.3, 8.4.

## Tests

- Nothing followed, not dismissed: `b` shows the panel; Esc hides it for
  good.
- Following one from the panel saves `follow` and the hub turns
  schedule-first once its events are stored.
- Something followed: no panel.

## Acceptance

- [x] Tests above pass; `cargo test` and `cargo clippy` clean.
- [x] Screenshot against the demo; checked by the user.
- [x] `code-review` of the ticket's diff; findings fixed.

## Out of scope

- Sources or competitions beyond ticket 16's catalogue.
