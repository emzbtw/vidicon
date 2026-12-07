# 07: Check event channels against the hub

Status: open. Blocked by: 04.

## Goal

Decide, with numbers, whether channels named after fixtures (event and
PPV channels) need to be a second source.

## Context

`docs/milestones/sports-hub.md`, "Carried into the hub tickets". SPEC
6.1, "Fixtures in the guide": every fixture programme is exactly 2 h,
and one title airs on about 200 channels, which looks like placeholder
guide entries on event channels already.

## Scope

- A count, from the database alone (as `--probe-alternates` does), for
  each provider: channels whose name looks like a fixture (the 03
  patterns, or a date and time); how many of those have a fixture in
  the guide now; how many fixtures in the window sit only on such
  channels; and the rows on 10+ channels, by whether their channels
  are event-like. Counts only.
- Run by the user on both providers; findings rounded in SPEC 6.1
  beside the fixtures note.
- From them: either event channels are left out (the guide covers
  them), or a follow-up ticket is written to add them as a source.

## Acceptance

- [ ] Run by the user; numbers recorded.
- [ ] Decision recorded in the milestone; a follow-up ticket if needed.
- [ ] `code-review` of the ticket's diff; findings fixed.

## Out of scope

Building the second source.
