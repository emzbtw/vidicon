# 25: The followed-only hub

Status: done. Blocked by: none. Started from `49f3e18`.

## Goal

The hub lists followed competitions' matches only. The guide-first hub
(every match), its Tab toggle and the sport category marks go.

## Context

The user's call (2026-12-15, during ticket 08): followed is the default,
the every-match list goes unused, and sports still missing will be
followed as they come. Sport category marks (ticket 10, Ctrl+S in the
category editor) only ever applied to the guide-first hub.

The user's choices (the probe one narrowed below):

- Probes that only served the guide-first hub go: `--probe-runs` (event
  channel runs, the guide-first hub's rows) and `--probe-fixtures-list`
  (guide-first rows against an outside list, ticket 11's research).
  Their findings stay in SPEC 6.1.
- A migration drops `category_sport` and its marks.

Adding sports and competitions later must stay as easy as asking for
it (the user, 2026-12-15): only the unused hub goes. So the probes for
that stay. `--probe-followed` measures a sport with no schedule source
against the guide (ticket 20, F1, starts with it); `--probe-listed`
checks a competition's matching (airings against the listed start,
sides named); `--probe-fixtures` checks a provider's or feed's fixture
titles.

## Scope

- Remove the guide-first hub: Tab and Shift-Tab in the hub, the header's
  `· Tab: every match` / `· Tab: followed only`, `hub_mode`, and the
  `listed` branches in `ui.rs` that pick a query family. The hub always
  reads the listed queries (`store/listed.rs`).
- Remove the guide-first queries in `store.rs` (`fixtures`,
  `fixture_count`, `fixture_channels`, `fixture_texts`, `hub_from`,
  `in_sport`, `MARKED`, `any_sport`, `toggle_sport`) and whatever only
  they used. Keep anything the listed queries share. For example,
  `listed_channels` returns `FixtureChannel`, and `MATCH_STOP` and
  `airing()` stay.
- Keep everything the listed hub needs: marking fixtures on import, the
  teams key, runs and kick-offs, airings, sport icons, `o`, `R`, `S`,
  `/`, the NOW PLAYING card and the follow picker.
- Empty states, in place of falling back to every match:
  - Nothing followed: the follow picker on `b`, once (ticket 18, as
    now). Once it is dismissed, the hub says to follow competitions in
    Settings › Sports.
  - Followed, but no events stored yet: `Fetching schedules`. With a
    fetch failed, `No schedules` with the reason (the header's failure
    line, as now).
  - Events stored, none live or in the next 48 h: the existing "no
    rows" message.
- Remove sport category marks: the Sport pill in the category editor,
  Ctrl+S, the keys panel row and `category_sport` (a migration drops
  it; bump the schema version as the schema-check ticket expects).
- Remove `--probe-runs` and `--probe-fixtures-list` and their AGENTS.md
  paragraphs. Move what `--probe-followed` borrows from them
  (`fixtures_list::{GENERIC, Side, candidates, pct, side_level, utc,
  words}`, `runs::mask`) into it, or into `probe.rs` if two probes
  share it.
- Keep `--probe-followed` and `--probe-listed`, dropping only their
  guide-first parts: `--probe-followed`'s "hub rows by how they match"
  section (it reads `store::fixtures`), `--probe-listed`'s split by
  marked categories (`any_sport` and `store/listed.rs`'s sport-category
  check). Their sessions, matching and start counts stay; AGENTS.md
  updated to match.
- `docs/adding-sports.md`: how to add each kind, for a future request.
  - A competition a schedule source lists: a catalogue entry
    (`schedule/espn.rs` `CATALOGUE`), or a `follow` entry by hand.
    Check with `--probe-listed` on a match day.
  - A sport the guide's titles name but no source lists: the `guide`
    source (`schedule/guide.rs`) and its words (`fixture::SPORTS`),
    as darts and snooker (ticket 17). Measure first with
    `--probe-followed`.
  - A new source: a `schedule::Source` module (ESPN's as the model,
    Jolpica-F1 in ticket 20), rate limits and a `security-audit`.
  - An icon: `ui/icons/sport-*.svg` (Material Symbols) and the sport's
    row in `fixture::SPORTS`.
  Linked from AGENTS.md.
- Tests: delete those that only test removed code. Keep or port those
  whose rule still holds in the listed hub (hidden channels, ended
  airings, best channel order).
- Docs: SPEC 4.2, 5 (sport categories), 6.1 where it describes the
  hub's behaviour (measurements stay), 7, 8.2 ("Sports hub" and
  "Schedule-first hub" become one), 8.3 keys, 8.4 mouse; CONTEXT.md
  ("Sport category", "Schedule-first hub"); `docs/milestones/sports-hub.md`
  (a dated note that guide-first was dropped); `tools/demo/README.md`
  (the hub's demo rows, the screenshot keys); `docs/perf/sports-hub.md`
  (a note that the guide-first budgets no longer apply).
- Ticket 08's lines that name every match: the README's "What it does"
  bullet (`or every fixture in the guide`; the website's card reads the
  bullet, so its `starts` in `Features.astro` must still match) and
  SPEC 2's sports hub line (`fixtures from the guide and listed
  events`).
- Retake `docs/screenshots/sports-hub.png`: its header shows
  `Tab: every match`. Same keys (`tools/demo/README.md`).

## Tests

- The hub header has no Tab hint, and Tab in the hub does nothing.
- Nothing followed, picker dismissed: no rows, and the message points
  to Settings › Sports.
- Followed with no events stored: `Fetching schedules`, no rows.
- A database with `category_sport` migrates and the table is gone.

## Acceptance

- [x] Tests above pass; `cargo test` and `cargo clippy` clean.
- [x] `--probe-followed` and `--probe-listed` run on the user's data
  after the change.
- [x] Screenshot retaken.
- [x] `code-review` of the ticket's diff; findings fixed.
- [x] Checked by the user.

