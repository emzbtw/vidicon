# 19: Sport sections and competition badges in the schedule-first hub

Status: done (2026-12-13). Blocked by: 16 (done).

## Goal

With several sports and competitions followed, the schedule-first hub
reads at a glance: rows are grouped under a heading per sport, and each
row has a short badge naming its competition.

## Context

The user's check on ticket 16 (2026-12-13): with several sports
followed, the hub is busy and only the row's sport icon tells one sport
from another, and nothing short tells a Premier League match from a
Champions League one, or the NBA from college basketball.

Grouping was turned down for the guide-first hub (tickets 01 and 13,
`docs/milestones/sports-hub.md`): words tell the sport on about 60 % of
its rows, and groups break the kick-off order. Neither holds for
listed rows: every one has a sport from its competition's catalogue
entry, and the user chose sections over one kick-off order.

Picked by the user from a mockup (variant B3,
`prototypes/hub-sections/` in `refs/archive/prototype/hub-sections`,
local only: `git show` or `git worktree add` it, open `index.html`, ←
and → switch variants). Settled with the user:

- Sections per sport, not per competition.
- Sections ordered by their earliest kick-off, so a sport with a live
  match comes first; within a section, kick-off order as now.
- Live matches stay in their sport's section, no `Live now` section.
- The section heading (variant B): the sport's icon, its name in Inter
  Display, `8 matches`, and the next kick-off on the right (`Live now`,
  `Next 22:15`, `Next 00:30 tomorrow`).
- Rows drop their sport icon, which repeats the heading's; its slot
  holds the competition badge (variant B3): a short code (`PL`, `UCL`,
  `NBA`, `NCAAB`) on a tinted tile, the full competition name staying
  on the line below.

## Scope

- **Short codes:** each catalogue entry gets one (`schedule::Competition`,
  ESPN's 32 checked against its `leagues[].abbreviation`). An entry no
  catalogue has (hand-added to `follow`) takes the abbreviation its
  answer gives, else the first letters of its name, at most 5.
- **A section's sport** is its competition's catalogue sport; a
  hand-added entry's is told from its id's first segment (`soccer`,
  `basketball`), else it goes in `Other`, ordered like any section.
- **Ordering in SQL,** so paging, the count and `G` stay cheap: the
  sport stored where the listed rows' query can read it (a migration,
  on `followed` or `listed_event`), and rows ordered by their section's
  first start, the sport, then start and key, as one row value the
  pages seek after. Budgets as ticket 16's: a page of 100 rows under
  16 ms on the stress guide (`docs/perf/sports-hub.md`, a ticket 19
  section).
- **Headings in the list:** items of the hub's `ListView` model (used
  directly, ADR 0005), so the list stays virtualised. `j`/`k`, page
  keys, `g`/`G` and the mouse skip them: the selection is always a
  match. The count in the header stays matches only. With a filter
  (`/`), a section with no match left has no heading. A click on a
  heading does nothing.
- **Badge colours:** one tint per competition within its section, from
  a small fixed set derived from the theme's accent so it follows the
  theme; readable on every built-in theme (built-in themes milestone).
- **The guide-first hub is unchanged:** one kick-off order, sport icons.
- **Screenshot:** the demo has no schedule source, so the hub's
  screenshot needs listed events. Settle with the user before building:
  a demo source module (devtools) pointed at the demo server, or rows
  seeded into the screenshot's database.
- SPEC 8.2 (the hub), 8.4 (mouse); the milestone doc's grouping entry.

## Tests

- Rows of three sports: sections ordered by first kick-off; a live match
  puts its sport first; kick-off order within each.
- Paging across a section boundary: no row twice or lost, headings not
  counted.
- `j` from a section's last row selects the next section's first row;
  `k` back; `g` and `G` land on matches.
- A filter that leaves one sport: one heading.
- Short codes: a catalogue entry's; a hand-added entry's from its
  answer, else from its name.
- The guide-first hub's rows are as before.

## Acceptance

- [x] Tests above pass; `cargo test` and `cargo clippy` clean.
- [x] Page budget met on the stress guide; recorded.
- [x] Screenshot against the demo; checked by the user.
- [x] `code-review` of the ticket's diff; findings fixed.

## Out of scope

- Sections or badges in the guide-first hub.
- Collapsing sections, or a filter by sport.
- Sessions (F1, darts, snooker): ticket 17, which lands in these
  sections once both are done.
