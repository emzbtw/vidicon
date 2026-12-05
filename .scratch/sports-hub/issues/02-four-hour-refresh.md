# 02: M3U playlist feeds every 4 h

Status: open. Blocked by: none.

## Goal

Keep the hub's fixtures as fresh as the M3U provider's guide feed,
which updates every 4 h, without refreshing anything else more often.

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

- An M3U playlist's header feeds are due every 4 h, whatever
  `refresh_hours` says. A constant beside `VOD_MAX_AGE`, not a setting.
- Unchanged: `refresh_hours` (12 or 6), the playlist itself and its
  channels, the provider's own guide, external sources (their
  `every_hours`, default 12), Xtream providers.
- SPEC 7.2 and the M3U subsection say so; the doc comment on `sync`
  updated.

## Tests

- `epg_sources`: `playlist_feeds_follow_refresh_hours` becomes
  `playlist_feeds_are_due_every_four_hours`: with `refresh_hours` 12
  and with 6, a feed is not due at 3 h 59 min and is due at 4 h; an
  external source beside it is still not due at 4 h.
- `refresh`: an M3U provider with `refresh_hours` 12, data fresh, and
  its feed last fetched 4 h ago: one check pass fetches the feed and
  not the playlist; a feed answering 304 leaves its programmes as they
  were.
- End to end against `tools/demo/` (a playlist with a header feed):
  run once, move the feed's `fetched` back 4 h in the demo database,
  run again with `RUST_LOG=vidicon=debug`. The log shows the feed
  requested with its validators, the playlist not requested; on a
  third run, moved back again with the file unchanged, a 304.
- The user, on the real M3U provider: with the app left running past
  4 h, the log shows the feed fetched once, and the guide shows the
  feed's new fixtures. Counts only in anything recorded.

## Acceptance

- [ ] The three automated or demo checks above pass; `cargo test` and
  `cargo clippy` clean.
- [ ] Confirmed by the user on the real provider.
- [ ] `code-review` of the ticket's diff; findings fixed.

## Out of scope

A setting for the interval, an interval per provider, and changing
`refresh_hours`.
