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

Not yet measured: the hub's own read once ticket 04 adds hidden channels
and the best channel, and the real provider's guide (about 606k
programmes on the M3U one).
