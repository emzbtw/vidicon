# 04: The sports hub screen

Status: done. Blocked by: 03 (done).

## Goal

A screen of its own listing fixtures live now and starting in the next
48 h, in start order, where Enter plays one.

## Context

`docs/milestones/sports-hub.md`, "Requirements". SPEC 8.2 (layout,
the guide grid as the model of a screen with its own key), 8.3 (keys),
8.4 (mouse). `CONTEXT.md` ("Fixture", "Sports hub"). Ticket 03's
storage. `ui/app.slint`, `src/ui.rs`.

## Scope

- **Key:** a free one (`b`, `u`, `x`, `y`, `z` are free globally;
  pick and say why), toggling the hub and back to the list, as `t`
  does for the grid. The active provider only.
- **Rows:** start time, or `LIVE` with minutes played; the title; the
  competition when 03 found one; the best channel's name, and `+2` when
  two more carry it. A row leaves when its programme ends; the minute
  refresh moves `LIVE` rows on.
- **Best channel:** a favourite first, then the provider's order.
  Channels hidden by category rules, overrides, channel rules or kept
  tags are left out; a fixture with none left is not shown.
- **Size:** about 40k rows on the M3U provider, so a `ListView` used
  directly and paged queries (ADR 0003, 0005).
- Enter plays the best channel. `j`/`k`, arrows, page keys, `g`/`G`
  move; Esc, the key again or `q` as the grid does; the Player keys
  work.
- Full mouse support: a click selects, a double click plays, the wheel
  scrolls.
- **Demo:** the provider in `tools/demo/` gets invented fixtures in
  its guide (the shapes `/epg/fixtures.xml` has), so the hub shows rows
  there; its README says so.
- Keys panel (`?`), SPEC 8.2 and 8.3, `CONTEXT.md` if a term changes.
- **From 03:** `store::fixtures` and `FixtureRow` are a first read,
  written to measure the budget, and can change: they group by
  `(start, fixture)`, show `min(title)`, `max(stop)` and any one row's
  competition, and page after `(start, fixture)`. Remove their
  `expect(dead_code)` once called. The key keeps the competition and
  its separator, so `League: A v B` and `League | A v B`, or the same
  match without the prefix, are separate rows; check on the real
  provider whether that splits rows that should be one.

## Tests

- The window query: live and 48 h, ended rows out, hidden channels
  out, start order, the best channel a favourite.
- A row's text: `LIVE` and minutes, competition, `+N`.
- `--keys` against the demo: the key opens the hub, `j j` and Enter
  play the third row's channel (with `--play` and the fake mpv).
- The budget in `docs/perf/sports-hub.md`: first frame of the hub and
  scrolling at about 40k rows.

## Acceptance

- [x] Tests above pass; `cargo test` and `cargo clippy` clean. The
  `--keys` run was by hand: `b jj<Enter>` with `--play` loaded the third
  row's channel.
- [x] Checked visually against the demo with `--screenshot`. After
  that check the user asked for a redesign: three layouts were mocked up
  in the app, and the user chose a list with a detail panel, plus the
  description, a countdown and length, and real logos.
- [x] `code-review` of the ticket's diff; findings fixed (run again
  after the redesign).

## Out of scope

Other channels for a fixture, record and catch-up (05), the filter
(06), event channels (07).
