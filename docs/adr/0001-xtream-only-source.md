# 0001: Xtream Codes API is the only source in v1

Date: 2026-09-29. Status: accepted.

## Decision

v1 reads channels and EPG only from providers speaking the Xtream Codes API.
No M3U files or URLs, no Stalker portals. EPG comes from the provider's
`xmltv.php`. The data model still scopes every channel, favourite and EPG row to
a provider, so several providers can coexist; the v1 UI shows one active
provider with a switcher.

- **Amended 2026-10-12:** a provider can also take its guide from external
  XMLTV sources (URLs or files), ordered with its own `xmltv.php` and
  matched to its channels (`docs/milestones/epg-sources.md`). Channels and
  streams still come only from Xtream.
- **Amended 2026-10-22:** a provider can also be an M3U playlist, by URL
  or path (`type = "m3u"`), its entries all live channels, its guide
  from the playlist's `url-tvg` feeds and external sources
  (`docs/milestones/m3u.md`). Catch-up, VOD and the account stay
  Xtream-only. Stalker portals are still out.
- **Amended 2026-12-13:** beside the provider, a schedule source lists the
  matches of the competitions the user follows (sports hub ticket 16,
  SPEC 6.5), so the sports hub can tell a match from its reruns. It is
  told only a competition and dates; no provider, channel or guide data
  leaves, and the matching runs locally on the stored guide. Channels,
  streams and guides still come only from providers and guide sources.
  The first source is ESPN's unofficial scoreboards; a new one is a
  module behind one interface. Reverses, for followed competitions only,
  the 2026-12-08 decision to stay with the guide
  (`research/fixtures-sources.md`).

## Why

It is what the user's providers speak. Stalker is niche and awkward
(ynoTV is the only reference player that supports it, open-tv's `stalker.rs` is
empty). Multi-provider is cheap if designed in from the start and expensive to
retrofit.

## Consequences

- M3U support can be added later as another source type, behind the same
  provider abstraction.
- Xtream puts credentials in every stream URL; see ADR 0004 for handling.
- All three reference players have reports of provider IP bans, so provider
  requests are rate-limited from day one.
