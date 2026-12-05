# 02: Fetch M3U playlist feeds when they update

Status: open. Blocked by: 01.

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

The schedule is chosen from ticket 01's polling numbers. Proposed:

- **From the feed's own time:** when the feed sends `Last-Modified`
  (or a `<tv date>` that matched the changes), its next fetch is that
  time plus the gap 01 measured plus a margin; a fetch that finds it
  unchanged tries again in 30 min.
- **Fallback:** without a usable time, check hourly with conditional
  requests. Without validators either, every 4 h from the last fetch,
  since each check downloads the whole feed.
- Only an M3U playlist's header feeds. Unchanged: `refresh_hours` (12
  or 6), the playlist itself and its channels, the provider's own
  guide, external sources (their `every_hours`), Xtream providers.
- Constants beside `VOD_MAX_AGE`, not settings.
- SPEC 7.2 and the M3U subsection say so; the doc comment on `sync`
  updated.

## Tests

Final cases follow the chosen schedule; at least:

- `epg_sources`: `playlist_feeds_follow_refresh_hours` replaced. With
  `refresh_hours` 12 and 6, a feed whose `Last-Modified` was 3 h ago
  is not due, and is due once its expected next change plus the margin
  has passed; an unchanged answer makes it due again 30 min later; a
  feed without validators falls back as above; an external source
  beside it keeps its own interval.
- `refresh`: an M3U provider with `refresh_hours` 12 and data fresh:
  one check pass with the feed due fetches the feed and not the
  playlist; a 304 leaves its programmes as they were.
- End to end against `tools/demo/` (a playlist with a header feed whose
  server sends `Last-Modified`): move the stored times back in the demo
  database and run with `RUST_LOG=vidicon=debug`. The log shows the
  feed requested with its validators when due, the playlist not; with
  the file unchanged, a 304 and a retry 30 min on.
- The user, on the real M3U provider: with the app left running across
  two of the feed's updates, the log shows each picked up within the
  expected lag, and the guide shows the new fixtures. Counts and times
  only in anything recorded.

## Acceptance

- [ ] The checks above pass; `cargo test` and
  `cargo clippy` clean.
- [ ] Confirmed by the user on the real provider.
- [ ] `code-review` of the ticket's diff; findings fixed.

## Out of scope

A setting for the schedule, one per provider, and changing
`refresh_hours`.
