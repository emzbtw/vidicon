# Sports hub performance

The sports hub milestone (`docs/milestones/sports-hub.md`). Same machine
as `docs/perf/v1.md`. Release build, from the ignored tests in
`src/import.rs`, against a generated guide, not the demo.

Since sports hub ticket 25 (2026-12-15) the hub lists followed
competitions only. The guide-first hub's budgets below (`fixture_read_*`,
counting the window's rows, `G` from the top, sport categories) no
longer apply: their queries and tests are gone, and the numbers stay as
history. The schedule-first (listed) budgets, from ticket 16 on, are
the hub's. Marking fixtures on import (ticket 03) still applies.

## Ticket 03: marking fixtures on import

Measured 2026-12-07. The generated XMLTV file of SPEC 11 (`Xmltv` in the
import tests) for 15,000 channels, hour-long programmes, every ninth a
fixture (`League 4: Team 9 v Team 27 (HD)`, about 11 %, as SPEC 6.1 found),
each fixture on two channels. The import keeps about 1.11M programmes, of
which 120k are fixtures; the hub's window (live and 48 h) holds 75k
fixture programmes, 37,500 rows.

| Metric | Budget | Measured | |
|---|---|---|---|
| Import, added time | < 10 % (5 % proposed) | +7.6 % and +10.0 % in two sets of runs | met, at the line |
| A page of 100 hub rows | < 16 ms | median 0.77 ms, max 1.25 ms | met |
| All 37,500 rows, by pages | | 295 ms in 376 pages | |

### Import

`cargo test --release fixture_import_time -- --ignored --nocapture`: the
whole import, body to commit, three times into the same database. The
first run inserts only; the next two also delete the previous guide.
Before is the same test, generator with fixture titles included, on the
commit before the ticket, so both import the same feed. Each run's
times drift by about 0.3 s, so the two builds were run in turn: 12 runs
each, medians 11.05 s and 11.89 s (+0.84 s, +7.6 %). A second set of 9 each
gave 10.93 s and 12.02 s (+10.0 %).

Where the time goes, from variants of the same test:

- Detection: 120 ms for 1.11M titles. Most titles have no space before
  a `v`, `V` or `@` and are passed over without allocating; before that
  check it took 247 ms.
- The two columns on 120k rows: about 0.3 s.
- The partial index: about 0.7 s, though it holds only the 120k
  fixtures. With any secondary index on `programme`, SQLite has to look
  up each `INSERT OR REPLACE` row before writing it, where before it
  overwrote in place; deleting the old guide takes 660 ms instead of
  440 ms too. Dropping the index for the import and building it after
  took 165 ms and gave +5 to 6 %, but a small source's import would
  then rebuild the whole index, so it was not done.

The proposed 5 % was not met. Accepted on 2026-12-07 at under 10 %: the
import runs on the writer, which the UI does not wait for, and the
alternatives (the rebuild above, or a fixture table of its own that eight
statements would have to keep in step) cost more code than the second.

### Reading the window

`cargo test --release fixture_read_time -- --ignored --nocapture`:
`store::fixtures` reads the window in pages of 100, each after the last
row of the one before (`start`, `fixture`), three times.

The plan reads `programme_fixture` in order and joins each programme to
its channels by `channel_by_guide`, with no sort step; only
`count(DISTINCT)` uses a temporary tree. Without `channel_by_guide`,
SQLite scanned the provider's channels per programme: 337 ms a page,
two minutes for the window.

The hub's own read, with hidden channels and the best channel: ticket 04
below.

## Ticket 04: the hub screen

Measured 2026-12-07.

### Reading the window

The same test as ticket 03, now reading what the screen reads: hidden
channels left out and each row's best channel (a favourite first, then
the provider's order) looked up per row, and the count and a jump that
open the hub and `G` use.

| Metric | Budget | Measured | |
|---|---|---|---|
| A page of 100 hub rows | < 16 ms | median 2.45 ms, max 3.4 ms | met |
| Counting the window's rows | | 66 ms at 37,500 rows | |
| The last page, from the top | | 68 ms | |

The best channel adds about 1.7 ms a page to ticket 03's 0.77 ms. A
page far down is read after the nearest page held, by keys alone up to
it: reading it with `OFFSET` counted each skipped row's channels too and
took 293 ms to the end.

### On screen

Release build with `devtools`, the fake provider in `tools/demo/` padded
to 50,000 channels (1.86M programmes; its generated sport channels give
38,337 hub rows, more than the about 25k to 27k on the user's providers and
close to the 40k the milestone planned for), the window full-screen on
the 144 Hz output.

```sh
RUST_LOG=vidicon=debug vidicon --screenshot /dev/null --keys 'b G g' 2>&1 | grep -E 'sports hub|key [0-9]'
VIDICON_FPS=1 RUST_LOG=vidicon=debug vidicon --keys b
```

`key N: frame … ms after it was pressed` (devtools) times each replayed
key to the next frame drawn. Five runs:

| Metric | Proposed budget | Measured |
|---|---|---|
| `b` to the hub's first frame | < 150 ms | 97 to 105 ms, of which the count 69 to 76 ms |
| `G` to its frame | < 150 ms | 83 to 88 ms |
| `g` back to the top | < 16 ms | 6 to 9 ms |
| Scrolling, one row per frame | 144 fps | 141.6 to 144.1 fps a second, render p50 1.1 ms |
| The minute tick, hub open | | 97 and 108 ms: one frame of 118 and 148 ms |

The count is most of opening the hub. On a copy of the 50k database,
grouping costs about 14 ms of it, joining to the channels 31 ms and
leaving out hidden channels 37 ms, as SQLite reads each channel's row
for its category. Adding `category_id` and `shown` to
`channel_by_guide` saved 17 ms (90 to 73 ms), so it was left out.

The minute tick counts again and finds the selection's place, so a row
that ended leaves and the selection stays on its fixture. While the hub
is open that drops one frame a minute at 144 Hz. Reading only the rows
that ended or entered since the last tick, or counting off the UI
thread, would remove it.

The detail panel (redesign after review) reads the selected fixture's
channels and description on every move. Scrolling one row per frame on
the 3,000-channel demo (about 4k rows), each frame moving the selection
and so reading the panel again, held 141.1 to 143.3 fps a second,
render p50 2.6 ms. The panel's queries read one fixture's rows by
`(start, fixture)`, so their cost does not grow with the row count.

### Rows split by the competition

The key keeps the competition and its separator (ticket 03), so the
same match with and without a prefix, or with `:` and `|`, are separate
rows. On the user's two providers with fixtures (2026-12-07, the
programmes already stored, detected as `fixture::detect` does): about
25k and 27k rows, of which about 60 matches (about 130 rows, 0.5 %) on
each share a start and teams under different keys. Kept as it is.

## Ticket 07: one row per match

Measured 2026-12-08. A row is now `(kickoff, fixture)`: `programme_fixture`
is on `(provider_id, kickoff, fixture, stop, start)` (and
`kickoff_from_title` since; the stress case read the same), and a fixture
without a kick-off in its title is read only if it is its run's last
slot, looked up in that index (SPEC 5, "Fixtures").

### On the user's data

`vidicon --probe-runs` on a copy of the database, release build, the M3U
provider (about 2.5k rows; the Xtream provider's guide was being
rewritten when copied, about 1.65k rows from an earlier copy):

| Metric | Budget | Measured | |
|---|---|---|---|
| A page of 100 hub rows | < 16 ms | 6 to 8 ms, the first 13 ms | met |
| Counting the window's rows | | 15 to 23 ms at 2,464 rows | |
| The last page, from the top (`G`) | < 150 ms | 19 to 28 ms | met |

A row with a kick-off groups its run's 13 to 24 slots, so a page reads
more programmes than ticket 04's; the first page holds the live ones.

### Stress case: every fixture without a kick-off

The same generated guide as tickets 03 and 04 (37,500 rows, single
slots, no dates in titles), so every row takes the run lookup:
`cargo test --release fixture_read_time -- --ignored --nocapture`.

| Metric | Ticket 04 | Ticket 07 |
|---|---|---|
| A page of 100 hub rows | median 2.45 ms | median 3.1 ms, max 5.2 ms |
| Counting 37,500 rows | 66 ms | 103 to 118 ms |
| The last page, from the top | 68 ms | 106 to 109 ms |

On screen, the 50k-channel demo (38,321 rows, all single slots, the
command of ticket 04), five runs:

| Metric | Budget | Ticket 04 | Ticket 07 |
|---|---|---|---|
| `b` to the hub's first frame | < 150 ms | 97 to 105 ms | 166 to 191 ms, the count 126 to 146 ms |
| `G` to its frame | < 150 ms | 83 to 88 ms | 154 to 177 ms |
| `g` back to the top | < 16 ms | 6 to 9 ms | 19 to 26 ms |

Over budget at 38k rows, which the hub no longer reaches: the user's
providers have about 2.5k. Not tuned further.

What was tried on the way:

- An index on `coalesce(kickoff, start)`: SQLite does not seek a row
  value `(expr, fixture) > (?, ?)` on it, so each page scanned every
  row at its start, 20 ms a page in the stress case. A plain `kickoff`
  column, the start when the title has none, seeks as `start` did.
- The run lookup by the guide's primary key: 290 ms for the count; by
  `programme_fixture` (forced with `INDEXED BY`), 100 ms.
- `fixture_channels` with `LIMIT ?`: a page's 100 best-channel lookups
  took 10 ms against 2 ms with the limit written into the statement.
- Without a lower bound the first page scanned the past days and the
  weeks-old matches event channels list (20 to 25 ms on the user's data).
  A bound beside the page key made SQLite seek on it instead of the
  key (30 to 44 ms); it is now the key when there is none.

### Import

`fixture_import_time` gave 12.25, 12.84 and 13.05 s while the demo ran
beside it, against ticket 03's 11.9 s median; not re-run alone. Reading
the kick-off touches only fixture titles (about 11 %).

## Ticket 09: one row per match across airings

Measured 2026-12-08. A row is still `(kickoff, fixture)`, but `fixture`
is now the teams, replays are not fixtures, and a row is a match's
earliest airing: per row, after grouping, `programme_teams (provider_id,
fixture, kickoff, …)` is searched for an airing of the same teams in the
48 h before it (SPEC 5, 8.2). Each row's best channel and channel count
come from one lookup of the match's airings, which also lists those
beside the earliest.

### On the user's data

`vidicon --probe-runs` on a copy of the database, migrated, release
build, three runs; Xtream provider (about 990 rows), then M3U (about
1,340):

| Metric | Budget | Xtream | M3U | |
|---|---|---|---|---|
| A page of 100 hub rows | < 16 ms | 6.5 to 13 ms, one page a run 17 to 18 ms | 5 to 10 ms, one page 13 to 17 ms | met but for one page a run |
| Counting the window's rows | | 33 to 39 ms | 25 to 26 ms | |
| The last page, from the top (`G`) | < 150 ms | 38 to 49 ms | 28 to 29 ms | met |

Before this ticket the Xtream provider's pages took 35 to 55 ms (over
its 1.7k rows), over budget unnoticed: ticket 07 timed the M3U provider
only. Nearly all of it was the 100 best-channel lookups, each
building `NOT_HIDDEN`'s set of hidden categories (about 725 of 920 on
that provider). The lookup now checks each channel's own row and
category instead: 100 lookups took 58 ms that way and 13 ms this way
(Python's `sqlite3`, same queries).

The earliest-airing lookup first ran per programme, in `WHERE`, so once
for each of an event channel's 13 to 24 slots: page queries took a
median 8.9 ms and up to 14.6 ms on the Xtream provider. Per row, in
`HAVING`, 8.0 and 9.2 ms; without it at all, 4.4 and 7.3 ms.

### Stress case

The generated guide of tickets 03 to 07 (`cargo test --release
fixture_read_time -- --ignored --nocapture`): 37,135 rows now, as a few
generated pairs of teams meet twice within 48 h and read as reruns.

| Metric | Ticket 07 | Ticket 09 |
|---|---|---|
| A page of 100 hub rows | median 3.1 ms, max 5.2 ms | median 2.7 ms, max 3.5 ms |
| Counting the rows | 103 to 118 ms | 139 to 143 ms |
| The last page, from the top | 106 to 109 ms | 139 ms |

Still over the on-screen budget at this size, as after ticket 07; the
user's providers have about 1k and 1.3k rows.

### Import

`fixture_import_time`, this build and the commit before the ticket in
turn, four runs each (12 imports): medians 12.13 s before and 12.92 s
after, +0.79 s (+6.5 %), from the second partial index,
`programme_teams`. Both indexes are needed: the hub reads its window in
`(kickoff, fixture)` order from `programme_fixture`, and looks up a
match's other airings by `(fixture, kickoff)` in `programme_teams`.
Ticket 03's budget was under 10 % over the import before fixtures
(11.05 s then); against that figure the import is now about 17 % over,
though the same build drifts by about 0.8 s from day to day (the
"before" runs here took 11.56 to 12.38 s). Not accepted yet: for the
user to decide.

### A rule left out: one team at a time

The user's check (2026-12-08) left about 10 and 27 duplicate rows after
the key fixes, one team spelled two ways (`West Brom`, `West Bromwich
Albion`). A team plays one match at a time, so two airings under 2 h
apart sharing one side are one match. Measured, not built:

| Index for the lookup by side | Import (`fixture_import_time`, medians of 12, alternating with the build without) | 100 lookups (Python, user's data) |
|---|---|---|
| None, scanning 2 h of kick-offs | +0 % | 32 to 45 ms |
| `(provider_id, side, kickoff)`, one per side | 12.77 s to 13.66 s, +7.0 % | 11 to 13 ms |
| The same, covering the lookup's columns | 12.78 s to 14.30 s, +11.9 % | not measured |

Each was over the import budget or the page's (16 ms, pages already about
12 ms), for 1 to 2 % of rows. The user dropped it; an outside fixtures
source is researched instead (ticket 11).

### Accents and fillers in the key

`fixture_import_time`, this build and the commit before in turn, two
runs each (6 imports): medians 12.69 s before and 12.75 s after
(+0.5 %); most titles are ASCII and skip the fold. Hub reads on the
user's migrated copy: pages up to 11 to 17 ms, the count 23 to 30 ms,
`G` 26 to 35 ms, as before. Migration 37 took 1.5 s on that copy.

## Ticket 12: match names

Measured 2026-12-08. The hub row's name (`fixture::name`) is computed
when the row is built, not stored: 0.13 ms for 100 rows in a release
build (four title shapes, one in capitals), against the page budget of
16 ms. `fixture::teams` now shares `sides` with it; `detect` on 120k
generated fixture titles took 301 to 315 ms after and 306 to 310 ms
before, with the same keys.

## Ticket 10: sport categories

Measured 2026-12-08. With any category marked, the hub's read and each
row's channel lookup add `in_sport`: a channel in a marked category,
from a set of the provider's marks built once per query (a bloom
filter in the plan), and whether any mark's category is still listed
(`MARKED`). The earlier-airing lookup checks its channel the same way.
The plan still reads `programme_fixture` in order.

### On the user's data

`vidicon --probe-runs` on a copy of the database, migrated by hand to
38, three runs each way. Marked: the categories whose names have a
sport word (33 and 34) and the 10 holding the most fixtures without
one, so the Xtream provider keeps about 940 of 1,000 rows and the M3U
provider 1,000 of 1,070.

| Metric | Budget | Xtream, none marked | Xtream, marked | M3U, none marked | M3U, marked | |
|---|---|---|---|---|---|---|
| A page of 100 hub rows | < 16 ms | 6 to 15 ms | 8 to 16 ms, the first page 17.4 to 17.7 ms every run, one other 22.8 ms | 5 to 11 ms | 10 to 14 ms, one 19.3 ms | over on the first page, accepted by the user (2026-12-08) |
| Counting the window's rows | | 28 to 36 ms | 34 to 40 ms | 24 to 28 ms | 25 to 29 ms | |
| The last page, from the top (`G`) | < 150 ms | 33 to 34 ms | 38 to 44 ms | 26 ms | 29 to 30 ms | met |

The marked figures are after the review's fix: an earlier airing on a
channel outside the marked categories hid the later, marked one, so
about 50 and 25 matches were missing from the hub (about 890 and 980 rows
before, 940 and 1,000 after). The fix checks each earlier airing's
channel against the marks, which costs about 1.5 ms on the first pages.
Checking it by the marks' primary key instead of the set gave the same
times (17.5 to 17.9 ms), as did that change in the per-row channel
lookup before the fix (15.7 to 19.2 ms), so every check shares one set.

### Stress case

`fixture_read_time` (none marked, the generated guide): page median
2.97 ms, max 3.7 to 4.7 ms; the count 146 to 147 ms; the last page
143 to 145 ms. Ticket 09's: 2.7 ms, 139 to 143 ms and 139 ms.

## Ticket 06: the filter

Measured 2026-12-08. `/` reads every row of the window with its title,
competition and the names of the channels airing it
(`search::Fixtures::read`: the rows query unpaged, then one query of
every airing in the window with its channel's name, matched to rows in
Rust), and builds an index like the channel names' (SPEC 8.5). Each
keystroke matches that index; the rows shown read their best channel as
a page's rows do, as Slint asks for them.

### On the user's data

`vidicon --probe-runs`, release build, three runs, on the live database
read-only. Queries of growing length; matches counted, not shown.

| Metric | Budget | Xtream (about 1k rows) | M3U (about 1.4k rows) | |
|---|---|---|---|---|
| Reading the texts, on `/` | < 150 ms (the hub's open) | 101 to 108 ms | 84 to 91 ms | met |
| A keystroke's match | < 16 ms | 0.2 to 1.3 ms | 0.2 to 0.9 ms | met |

Of the read, the airings query is about 33 ms; the rows query, the
same as the count's but reading titles, most of the rest.

On the demo (81 rows, debug build), a keystroke to the selection
moved: about 4 ms, most of it the detail panel.

### Stress case

`cargo test --release fixture_read_time -- --ignored --nocapture`, the
generated guide of tickets 03 to 10, 37,135 rows, each on two channels:

| Metric | Budget | Measured | |
|---|---|---|---|
| Reading the texts, on `/` | | 802 to 825 ms (rows query about 390 ms, airings about 300 ms, the index about 110 ms) | over the hub's open budget, as opening the hub is at this size (ticket 07) |
| A keystroke's match | < 16 ms | 1.1 to 11.5 ms (`te`, 37k matches, 6 to 8 ms; `league 4 team 27`, 11.6k, 8 to 11.5 ms) | met |

The user's providers have about 1k rows, so the read was not moved off
the UI thread.

### Kept through the minute tick

With a filter kept, the minute tick reads the texts again and matches
again, as the window moves: about 100 ms more on the user's data, on
top of the tick's own count. Not measured on screen.

## Ticket 13: sport icons

Measured 2026-12-09. Each row's sport (`fixture::sport`) is told when
the row is built, not stored, from four texts; the best channel's
category name is read in its lookup, a subquery by the category's
primary key.

### Stress case

`fixture_read_time`, the generated guide (37,135 rows, no sport words,
so every row reads all four texts), three runs each, release:

| Metric | Budget | Before | After | |
|---|---|---|---|---|
| A page of 100 hub rows | < 16 ms | median 3.14 to 3.22 ms, max 4.9 to 5.1 ms | median 3.06 to 3.07 ms, max 3.5 to 4.1 ms | met |
| A page's sports | | | median 0.115 ms, max 0.16 to 0.26 ms | |
| The last page, from the top | < 150 ms | 150 to 167 ms | 141 ms | |

The category lookup is within the runs' spread. The first word list
searched every sport word in each text: 1.9 ms a page, max 2.7 ms.
Looking up the text's words by each sport word's first word instead
gives the 0.115 ms above, with the same answer on every row of both
user providers.

### On the user's data

`vidicon --probe-runs`, release, four runs: pages of 100 hub rows 0.6
to 17.6 ms on Xtream (about 800 rows), one page in one run 19.4 ms, and 0.2
to 15.2 ms on M3U (about 1.3k rows); the last page from the top 33 and 28
to 40 ms. The same spread as ticket 10's (8 to 16 ms, the first page
17.4 to 17.7 ms every run), which the user accepted; the sports add
about 0.1 ms a page on top, outside these times.

## Ticket 16: the schedule-first hub

Measured 2026-12-13. `cargo test --release listed_read_time -- --ignored
--nocapture`: the generated guide of ticket 03 with sides in letters
(`League 4: Team Bc v Side Bc Bd (HD)`, as digit-led sides give no team
key), 400 listed events taken from its fixtures spread over the window,
a sixth with the home side respelled, each listed 10 min after the
guide's kick-off. Three runs, release:

| Metric | Budget | Measured | |
|---|---|---|---|
| Match, 400 events against 120k fixtures | | 16.2 to 16.5 ms, 400 airings | |
| Count of the window's rows | | 2.3 to 2.5 ms, 400 rows | |
| A page of 100 rows | < 16 ms | median 3.56 to 3.88 ms, max 4.6 to 4.7 ms | met |
| The filter's texts, all rows | | 5.7 to 7.0 ms | |

Every event matched its airing, the respelled ones by their exact side.

Two join orders had to be pinned. The rows' query starts from
`listed_event` (`CROSS JOIN`): left to itself SQLite scanned the
provider's fixtures, 75 ms to count with nothing listed, against 0.2 ms.
Each row's channels (`listed_channels`) start from the event's airings
and name `channel_by_guide`: with a plain `JOIN`, SQLite scanned every
fixture (105 ms a row), and once ordered it still took the channel's
primary key and read all 15k channels per airing (5.2 ms a row, 520 ms
a page).

## Ticket 19: sections per sport

Measured 2026-12-13, with ticket 16's run (`cargo test --release
listed_read_time -- --ignored --nocapture`), its 400 listed events now
in three competitions of three sports, so the rows are in three
sections and pages seek after `(first start, sport, start, key)`. The
rows' query reads the window's rows in a CTE and each section's first
start by a window function, so every page reads all of the window's
rows before its 100. Three runs, release:

| Metric | Budget | Measured | |
|---|---|---|---|
| Match, 400 events against 120k fixtures | | 16.6 to 17.3 ms, 400 airings | |
| Count of the window's rows | | 3.1 to 3.4 ms, 400 rows | |
| The sections (read on each load, in place of the count) | | 3.0 to 3.2 ms, 3 sections | |
| A page of 100 rows | < 16 ms | median 5.20 to 5.34 ms, max 5.36 to 5.73 ms | met |
| The filter's texts, all rows | | 6.2 to 6.4 ms | |

A page takes about 1.5 ms more than ticket 16's, as the order needs
every row of the window first.

## Ticket 17: sessions from the guide

Measured 2026-12-13, with ticket 19's run (`cargo test --release
listed_read_time -- --ignored --nocapture`) and darts followed from the
guide, so each match also scans the provider's titles for `live` and
the sport's words (`store::match_sessions`). The generated guide has no
darts, so the scan finds nothing and the rows are as ticket 19's. Three
runs, release:

| Metric | Budget | Measured | |
|---|---|---|---|
| Match, 400 events and the session scan | | 163 to 166 ms, 400 airings | |
| Count of the window's rows | | 3.3 to 3.6 ms, 400 rows | |
| The sections | | 3.1 to 3.4 ms, 3 sections | |
| A page of 100 rows | < 16 ms | median 5.45 ms, max 5.60 to 6.15 ms | met |
| The filter's texts, all rows | | 6.6 to 6.8 ms | |

The scan is about 150 ms of the match: no index has a programme's
start or title, so it reads every programme of the provider. It runs
only with a `guide:` entry followed, in the schedule task after each
pass and after each guide import, on the writer's connection; the hub
reads on its own and does not wait for it. Pages read a session's
programmes by their key (`listed_programme`), so they cost what a match
does.

On a copy of the user's database (2026-12-13, release, darts and
snooker followed): about 0.45M to 1.15M programmes a provider, the scan
80 to 230 ms a provider once the file is in the page cache, 0.9 to 6 s
on its first read of a freshly copied file. In the app the guide import
has just written those pages, so the warm times are the usual ones.

## Ticket 21: listed matches end on time

Measured 2026-12-13, with ticket 17's run (`cargo test --release
listed_read_time -- --ignored --nocapture`). Each row's end is now its
listed start plus its sport's length (a `CASE` on the competition's
sport), and an ended row is left out before the sections are counted.
The match also reads every listed event's sides once, for the one-side
rule. Three runs of three, release:

| Metric | Budget | Measured | |
|---|---|---|---|
| Match, 400 events and the session scan | | 159 to 176 ms, 400 airings | |
| Count of the window's rows | | 3.5 to 4.4 ms, 400 rows | |
| The sections | | 3.3 to 4.4 ms, 3 sections | |
| A page of 100 rows | < 16 ms | median 5.76 to 6.34 ms, max 5.97 to 7.13 ms | met |
| The filter's texts, all rows | | 6.8 to 7.6 ms | |

A page takes about 0.5 ms more than ticket 17's. Keeping a row's ended
airings until the row ends (an `OR` on the row's end, read once per
row's channels) measured the same: page medians 5.91 to 6.46 ms.

## Ticket 22: newest live matches first

Measured 2026-12-14. The guide-first hub reads in two blocks: the live
rows from `now` backwards, latest kick-off first, then the rows to come
forwards, each a seek on `programme_fixture` after the last row read.
At `NOW` the stress guide has no live fixture (its fixtures are every
ninth hourly slot, all channels at once), so `fixture_read_live_time`
reads it half an hour into the next fixture slot: 7,427 rows live at
one kick-off, 44,562 in the window. Three runs each, release:

| Metric | Budget | Before | Measured | |
|---|---|---|---|---|
| Guide-first, a page of 100 rows (`fixture_read_time`) | < 16 ms | median 3.06 to 3.07 ms, max 3.5 to 4.1 ms (ticket 13) | median 3.14 to 3.18 ms, max 3.67 to 4.26 ms | met |
| The same, 7.4k rows live (`fixture_read_live_time`) | < 16 ms | | median 3.09 to 3.11 ms, max 3.60 to 4.77 ms | met |
| Counting the window's rows | | 146 to 147 ms (ticket 10) | 150 to 153 ms; 176 ms at 44.5k rows | |
| The last page, from the top (`G`) | < 150 ms | 141 ms | 144 to 145 ms; 177 ms at 44.5k rows | met at 37k rows |
| A live row's place (the minute tick) | | | 15.7 to 15.9 ms | |
| Schedule-first, a page of 100 rows (`listed_read_time`) | < 16 ms | median 5.76 to 6.34 ms, max 5.97 to 7.13 ms (ticket 21) | median 6.02 to 6.13 ms, max 6.18 to 6.72 ms | met |

The schedule-first hub already ranks every row of the window for its
sections (ticket 19), so its order is a different sort key on the same
rows, at no cost.

What was tried on the way, all at 7.4k rows live:

- Live rows by key first at one kick-off (`kickoff DESC, fixture`):
  SQLite sorts the whole live block for each page, 35 to 74 ms a page.
  Ties in reverse key order read the index backwards with no sort, so the
  live block's ties are in reverse key order. The key is the teams'
  normalised names, an order the screen does not show.
- The window's end beside the live block's key: SQLite seeks on one
  upper bound, took the window's end and read every row's title in the
  window, 150 ms a page with no row live, and with the key's
  `kickoff = ?, fixture < ?` as a filter, not a seek, pages grew to
  34 ms down the block. Each block now has one upper bound: the live
  block its key, the rows to come the window's end.
- A bound at `now` beside the rows to come's key: SQLite sought on it,
  84 ms a page, as ticket 07 found with its lower bound. The block
  starts after `(now + 1, "")` instead.

## Ticket 28: titles without a ` v `

Measured 2026-12-25, with ticket 17's run (`cargo test --release
listed_read_time -- --ignored --nocapture`). Each match now also reads
the title of every unmarked programme in the listed events' days
(`mark_events` in `src/store/listed.rs`), in the background as the session scan does. The
generated guide has no such title. Three runs, release:

| Metric | Budget | Measured | |
|---|---|---|---|
| Match, 400 events, the session scan and the title scan | | 442 to 457 ms, 400 airings | |
| Count of the window's rows | | 3.8 to 4.1 ms, 400 rows | |
| The sections | | 3.6 to 4.0 ms, 3 sections | |
| A page of 100 rows | < 16 ms | median 6.40 to 9.72 ms, max 6.58 to 10.36 ms | met |
| The filter's texts, all rows | | 6.8 to 9.5 ms | |

On a copy of the user's database (about 1.08M and 450k programmes, 50
listed events), release, file in the page cache:

| | Xtream | M3U |
|---|---|---|
| Match, before (the session scan is nearly all of it) | about 0.4 s | about 0.15 s |
| Match, after | 2.0 to 2.1 s | 0.62 to 0.65 s |
| The title scan at the end of each import | 1.6 to 2.0 s | 0.5 to 0.6 s |
| Hub, the sections' rows counted | 52 ms | 34 ms |
| Hub, the first page | 39 ms | 28 ms |

Each import of a guide source ends with the same scan, in its
transaction, so the hub does not lose these airings while the refresh's
other sources download. Keying the titles as the import writes them
instead would write about 550k candidate rows with an index, about 5.5 s
and 60 MB. The match holds the writer's connection meanwhile, as an
import does for longer; the hub reads on its own.
