# 14: Record a run's match from its kick-off

Status: done. Blocked by: 05 (done).

## Goal

`R` on a hub row whose best channel is an event channel's run records
the match itself: from the title's kick-off for the airing's 2 h, not
the run's last slot.

## Context

Ticket 05 (2026-12-09): `R` records the best channel's programme for
the match, `FixtureChannel::slot`, which on a run is its last slot
(SPEC 8.2). A run repeats the match's title in every slot until it
starts, so the last slot can start before the kick-off and end before
the match does: the recording stops early. `S` plays the same
programme, so it starts at the slot, before the kick-off. Kept that way
in 05 because a recording off the guide's programme times changes the
recording rules, which 05 left alone (milestone, "Actions": work either
needs to fit the hub goes in its own ticket).

What stands in the way, in the recorder as it is (SPEC 9.5):

- `follow_schedules` (`store.rs`) moves each unstarted schedule after a
  guide import to the programme on its channel with the same title
  starting nearest its start, within 3 h. On a run every slot has that
  title, so a schedule at the kick-off would be pulled to a slot.
- Run titles hold the time and change across feed updates (ticket 01,
  "Titles are not stable"), so following by title misses anyway; the
  fixture key and kick-off are what stay.
- The grid's record marks and `active_recording` key on a programme's
  start; a schedule at the kick-off matches no programme there.

## Decision

2026-12-09, from the numbers in SPEC 6.1: build it. The grid marks a
kick-off schedule on the slots it overlaps. `S` stays as it is.

## Scope

- **Measure first** (counts only, a `--probe-runs` section, both
  providers): hub rows whose best channel is a run with a title
  kick-off; of those, how many have the last slot ending before the
  kick-off plus 2 h, and by how much (the minutes a slot recording
  loses), and how often the kick-off is not the slot's start. Numbers
  in SPEC 6.1. The user decides from them whether to build.
- **If built:**
  - `R` on such a row schedules the airing: the kick-off to 2 h after,
    padded as usual, titled as the slot. Ordinary channels and runs
    without a title kick-off keep the programme, as now.
  - Such a schedule follows the match, not a title: by fixture key and
    kick-off on its channel (a column or a kind on `recording`,
    migration), and `follow_schedules` leaves it to that. A match gone
    from the guide leaves the schedule where it is.
  - The hub's mark and `R` again find it by its kick-off; the grid
    shows it on the slot it overlaps, or not at all (decide with the
    user).
  - `S` on the same row plays from the kick-off, if the user wants it
    alike (decide with the user).
  - SPEC 8.2, 9.5.

## Tests

- A run with a title kick-off: `R` schedules kick-off to 2 h after;
  again cancels it. An ordinary channel's programme is unchanged.
- A guide import that moves the run's slots and rewrites its titles
  leaves the schedule on the kick-off; one that moves the kick-off
  moves it; an ordinary schedule follows its programme as before.
- The hub's mark shows on the row.

## Acceptance

- [x] Measured on both providers; numbers in SPEC 6.1; the user's
  decision recorded here.
- [x] If built: tests above pass; `cargo test` and `cargo clippy`
  clean.
- [x] If built: a scheduled recording of a run's match checked on the
  user's provider.
- [x] `code-review` of the ticket's diff; findings fixed.

## Out of scope

Recording from the kick-off outside the hub (grid, list). Catch-up's
own rules.
