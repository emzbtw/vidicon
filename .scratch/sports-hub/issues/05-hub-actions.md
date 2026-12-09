# 05: Other channels, record and catch-up in the hub

Status: done. Blocked by: 04 (done).

## Goal

From a fixture's row: choose another channel carrying it, record it,
or watch it from the archive.

## Context

`docs/milestones/sports-hub.md`, "Requirements" ("Actions"). SPEC 8.3
(`R`, `S`, `o`), 9.5 (scheduled recordings), the catch-up milestone's
rules for when an archive applies. Ticket 04's screen.

## Scope

- **Other channels:** a key (`o`, as for alternates, proposed) lists
  every channel carrying the fixture, best first, in the detail panel
  or a picker as alternates do; Enter plays the chosen one.
- **Record:** `R` records the fixture's programme on the best channel
  (9.5), or cancels it, as in the guide grid. Unchanged rules.
- **Catch-up:** where the provider has an archive and the channel
  keeps one, a live or ended fixture plays from its start (`S`, as in
  the grid). Hidden on providers without catch-up, M3U included.
- Work either needs to fit the hub goes in this ticket; a change to the
  recording or catch-up rules themselves does not.
- Mouse: the same actions from the row's context, as the grid offers
  them. Keys panel and SPEC 8.3.

## Tests

- The other-channels list: order, a hidden channel left out, Enter
  plays the chosen one.
- `R` on a row schedules the right programme; again cancels it.
- Catch-up shown and hidden by provider and channel.

## Acceptance

- [x] Tests above pass; `cargo test` and `cargo clippy` clean.
- [x] `code-review` of the ticket's diff; findings fixed.

## Out of scope

New recording or catch-up behaviour.
