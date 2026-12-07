# 02: Fetch M3U playlist feeds when they update

Status: done. Blocked by: 01 (done).

## Goal

Pick up the M3U provider's guide feed soon after it changes. It
updates about every 4 h, but not at fixed times, so "4 h after our last
fetch" can trail it by nearly 4 h. Nothing else refreshes more often.

## Context

`docs/milestones/sports-hub.md`, "Settled". SPEC 7.2 (refresh) and the
M3U subsection on header feeds. `src/epg_sources.rs`: `sync` sets a
playlist feed's `every_hours` from `max_age` (`refresh_hours`); `plan`
makes a URL due once `every_hours` have passed. `src/refresh.rs`:
`try_pass` syncs sources on every check (10 to 15 min) and a due source
makes the guide due, so a 4 h feed does not wait for the provider's
12 h. Feeds are fetched with `If-None-Match` and `If-Modified-Since`
(EPG sources ticket 03), so a check of an unchanged feed costs a 304.

## Scope

Chosen from ticket 01's polling (SPEC 6.1, "Fixtures in the guide"):
the feed sends an `ETag` and answers a conditional request with a 304,
but sends no `Last-Modified` and no `<tv date>`, so there is no feed
time to schedule from. It changed twice in 9 h, about 3.5 h apart, and
each change rewrote thousands of fixtures.

- **With a validator** (`ETag` or `Last-Modified` stored from the last
  answer): due every 30 min, fetched conditionally. An unchanged feed
  costs a 304, and a change is picked up within 30 min, about 15 on
  average. The refresh check runs every 10 to 15 min, so 30 min fits.
- **Without one:** due every 4 h from the last fetch, since each check
  downloads the whole feed.
- Only an M3U playlist's header feeds. Unchanged: `refresh_hours` (12
  or 6), the playlist itself and its channels, the provider's own
  guide, external sources (their `every_hours`), Xtream providers.
- Constants beside `VOD_MAX_AGE`, not settings.
- SPEC 7.2 and the M3U subsection say so; the doc comment on `sync`
  updated.

## Tests

- `epg_sources`: `playlist_feeds_follow_refresh_hours` replaced. With
  `refresh_hours` 12 and 6: a feed with a stored `ETag` fetched 20 min
  ago is not due, and is due at 30 min; the same with only
  `Last-Modified`; a feed without validators is not due at 3 h and is
  due at 4 h; an external source beside it keeps its own interval.
- `refresh`: an M3U provider with `refresh_hours` 12 and data fresh:
  one check pass with the feed due fetches the feed and not the
  playlist; a 304 leaves its programmes as they were.
- End to end against `tools/demo/` (its playlist's header feeds send an
  `ETag`): move the stored fetch times back in the demo database and
  run with `RUST_LOG=vidicon=debug`. The log shows the feed requested
  with its validator when due, the playlist not; with the feed
  unchanged, a 304 and the next check 30 min on.
- The user, on the real M3U provider: with the app left running across
  two of the feed's updates, the log shows each picked up within about
  30 min, and the guide shows the new fixtures. Counts and times only
  in anything recorded.

## Acceptance

- [x] The checks above pass; `cargo test` and
  `cargo clippy` clean.
- [x] Confirmed by the user on the real provider.
- [x] `code-review` of the ticket's diff; findings fixed.

## Out of scope

A setting for the schedule, one per provider, and changing
`refresh_hours`.

## Outcome

Run by the user on the real M3U provider, 2026-12-07, about 12.5 h:
26 conditional checks, each 30 min after the last, all with
`If-None-Match`. 23 answered 304. The feed changed twice in that time,
8 h apart, and each change was fetched at the first check after it
(about 290k, 390k and 365k programmes kept, the first at start). A
change landed within 30 min, as planned; the gap between changes was
longer than the 3.5 h ticket 01 saw, which only matters for a feed
without a validator (4 h).
