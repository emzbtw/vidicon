# 13: Sport icons in the hub's rows

Status: open. Blocked by: 10.

## Goal

A hub row shows its sport's icon where it shows the best channel's logo
now, when the sport can be told for most rows. The detail panel keeps
the channel logos.

## Context

The user's idea (2026-12-08, after ticket 12): the row's logo repeats
the panel's, and many rows share one logo (`4K:` and `UK:` copies); the
sport is what a list of matches is scanned for.

The guide does not say a match's sport. `<category>` was on about 230
fixtures of 67k (SPEC 6.1, ticket 01); the title's prefix names the
competition, and is often the event channel's name. Words named a
sport for 13 to 40 % of rows after ticket 04 (`docs/milestones/
sports-hub.md`, "Grouping by sport"), which planned a recount on
ticket 09's rows and a ticket of its own if the numbers support it.
This is that ticket. Ticket 10's sport categories add a source: about
30 and 24 shown live categories name a sport.

Decided with the user (2026-12-08): measure first; build only if the
coverage clears a bar the user sets after the numbers (80 % proposed).
Otherwise the logo stays and this ticket closes with the numbers.

## Scope

- **Measure first** (counts only, a `--probe-runs` section or a probe
  of its own, both providers): hub rows (one per match, no replays,
  sport categories as ticket 10 left them) whose sport a word list can
  tell, from each source alone and in order: the best channel's
  category name, the competition prefix, the channel's name, the title.
  Rows by sport, rows told by more than one source that disagree, and
  rows told by none. Numbers in SPEC 6.1. The user decides from them.
- **If built:**
  - The sport: one function in `fixture.rs`, from the sources above in
    the order the counts favour, a small word list per sport (football,
    basketball, American football, ice hockey, baseball, tennis,
    cricket, rugby, motorsport, combat, golf, others as the counts
    show). Computed when the row is shown, as the name is (ticket 12),
    unless the page budget says store it.
  - The icons: 24 px SVGs in `ui/icons/`, drawn in the style of the
    ones there, or from a GPL-compatible set with its licence noted.
    One neutral icon for a row whose sport is not told: not the logo,
    so the column does not mix the two.
  - The row's logo tile becomes the icon; the panel's channel list
    keeps its logos and initials.
  - SPEC 8.2, the demo (`tools/demo/`, competitions or channels that
    name invented-data sports) and the hub screenshot (ticket 08).

## Tests

- The word list: a category, a competition, a channel name and a title
  each tell the sport; the first source in order wins; none gives the
  neutral icon.
- A row and its panel: icon in the row, channel logos in the panel.

## Acceptance

- [ ] Measured on both providers; numbers in SPEC 6.1; the user's
  decision recorded here.
- [ ] If built: tests above pass; `cargo test` and `cargo clippy`
  clean; the page budget met in `docs/perf/sports-hub.md`.
- [ ] If built: screenshot against `tools/demo/` checked by the user.
- [ ] If built: checked on both providers by the user.
- [ ] `code-review` of the ticket's diff; findings fixed.

## Out of scope

Grouping or filtering the hub by sport (not in this milestone).
