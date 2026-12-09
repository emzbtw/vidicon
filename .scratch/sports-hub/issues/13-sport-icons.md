# 13: Sport icons in the hub's rows

Status: done. Blocked by: 10 (done).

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

## Measured and decided (2026-12-08)

`--probe-runs` (ticket 13 section), Xtream then M3U: about 1k and 1.4k
rows. Told in order: 60 % on both, first by the category about 90 and
180, the competition 130 and 240, the channel 300 and 170, the title 65
and 260. Told by none: 40 % on both, nearly all team names alone on
general categories, so more words will not reach 80 %. Numbers in
SPEC 6.1.

Decided with the user: below the bar, so not built now and the row
keeps the channel logo. The ticket stays open to be revisited (for
example once more categories are marked sport); the bar may be lowered
then.

Revisited 2026-12-09: the user wants the icons at the measured 60 %;
build it. About 40 % of rows show the neutral icon.

Built 2026-12-09: `fixture::sport` (the word list moved from the
probe, looked up by first word), the best channel's category read in
`store::fixture_channels`, `SportTile` in the row with Material Symbols
icons (Apache 2.0) for the eleven sports above and a neutral trophy.
Recounted as built: told 48 % (Xtream, about 800 rows today) and 65 %
(M3U); the old and new matching agree on every row. The demo's
competitions now name rugby and ice hockey.

## Tests

- The word list: a category, a competition, a channel name and a title
  each tell the sport; the first source in order wins; none gives the
  neutral icon.
- A row and its panel: icon in the row, channel logos in the panel.

## Acceptance

- [x] Measured on both providers; numbers in SPEC 6.1; the user's
  decision recorded here.
- [x] If built: tests above pass; `cargo test` and `cargo clippy`
  clean; the page budget met in `docs/perf/sports-hub.md`.
- [x] `code-review` of the build (2026-12-09); findings fixed: the
  `HubItem` comment still named the row's logo, user-data row counts
  rounded in the perf file, SPEC 8.2's neutral share counts the sports
  without an icon (about 55 and 35 %), `Told`'s unused derives dropped,
  a model test for the row's category and the panel's channels. Left:
  the four sources are built in three places (row, bench, probe, which
  needs them one by one); the icon order lives in `SPORT_ICONS` and in
  `SportTile`, which a test cannot compare; `hockey` tells ice hockey.
- [x] If built: screenshot against `tools/demo/` checked by the user.
- [x] If built: checked on both providers by the user.
- [x] `code-review` of the ticket's measure (2026-12-08); findings
  fixed: two broadcaster names out of the word list, numbers rounded,
  per-sport counts and the row naming two sports in SPEC 6.1,
  percentages rounded rather than cut, `tell` returns a `Told` enum.
  Left: the probe reads every channel's category into memory (devtools
  only); the court shows among the hub's rows belong to ticket 10's
  marks, not this ticket. A build, if it comes, gets its own review.

## Out of scope

Grouping or filtering the hub by sport (not in this milestone).
