# Sports hub performance

The sports hub milestone (`docs/milestones/sports-hub.md`). Same machine
as `docs/perf/v1.md`. Release build, from the ignored tests in
`src/import.rs`, against a generated guide, not the demo.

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
