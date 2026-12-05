# Milestone: sports hub

Planned 2026-12-05, after the idea was parked on 2026-10-24. Tickets in
`.scratch/sports-hub/`. Only 01 and 02 are written; the hub's own
tickets follow 01's numbers.

## Why

Matches are hard to find in a channel list: they sit on whichever
channel carries them, under a programme title in the guide. The user's
M3U provider has a guide feed with fixtures and their times, updated
every 4 h. A screen listing those fixtures, where Enter plays one, saves
searching channel by channel.

## Reference players

Only ynoTV has a sports view (checked 2026-12-05 at `tbeezy/ynotv@6ebb41cb`,
`packages/ui/src/components/sports/`). It takes fixtures and scores from
ESPN's unofficial API, then searches channel names and guide titles for
the team names, or uses a team linked to a channel by hand or by a
scored guess. Its issue #89: a match was missed because the teams were
only in the guide's `<sub-title>`. open-tv and IPTVnator have none;
IPTVnator closed a request to scrape fixture sites (#804) as
unmaintainable. No player found builds fixtures from the guide alone.

Starting from the guide skips both the outside service and the name
matching: a guide programme already belongs to its channel.

## Requirements

- **Fixture source:** guide programmes, from every source of the active
  provider's guide (its own, its playlist's feeds and external EPG
  sources). Event and PPV channels named after fixtures are not a source
  in this milestone.
- **Provider:** the active provider only, as everywhere else (ADR 0001).
  The user switches to the M3U provider to see its fixtures.
- **Screen:** its own screen with its own key, like the guide grid. Not
  a category in the left pane.
- **Window:** fixtures live now and those starting in the next 48 h,
  in start order. A fixture leaves the list when its programme ends.
- **One row per fixture:** the same match on several channels is one
  row, matched on normalised title and start; `A v B` and `A vs B`
  normalise alike. Enter plays the best channel, a favourite first; a
  key lists the others.
- **Row:** start time, or LIVE with minutes played; the title; the
  competition when the title or description gives one; the best
  channel's name, and `+2` when two more carry it.
- **Actions:** Enter plays; the record key records the programme
  (recording milestone, unchanged); catch-up where the provider has it
  and the channel has an archive (catch-up milestone, unchanged),
  hidden on providers without it, M3U included. Work either needs to
  fit the hub goes in its own ticket.
- **Filter:** type-to-filter on team, competition or channel, using the
  main screen's search.
- **Hidden channels:** fixtures on channels hidden by category rules,
  overrides, channel rules or kept tags are left out.
- **Fast:** the import marks fixtures as it writes programmes, so the
  hub reads only those rows, never a `LIKE` over the whole guide (about
  1.87M programmes on the user's providers). A budget in `docs/perf/`.
- **Full mouse support,** as every screen.
- **Demo:** invented fixtures in `tools/demo/`; `docs/screenshots/sports-hub.png`.
- Keys panel (`?`), SPEC, `CONTEXT.md` ("sports hub", "fixture").

## Settled

- **No live scores.** ESPN's API is unofficial and can change without
  notice; any other source is a new outside service with a key and a
  limit. Scores also spoil a match kept for catch-up or a recording.
- **Playlist feeds on their own schedule (ticket 02):** the M3U
  provider's feed updates about every 4 h, at no fixed times. An M3U
  playlist's header feeds get fetched soon after they change, likely
  timed from the feed's `Last-Modified`, with hourly conditional checks
  as the fallback; ticket 01's polling picks between them.
  `refresh_hours` stays 12 or 6, so Xtream providers and the playlist
  itself keep their pace.

## Open, decided after ticket 01

- **Detecting a fixture:** title pattern only, or the XMLTV
  `<category>` tag as well. The import drops `<category>` today, so
  keeping it means a schema change.
- **Sub-titles:** stored only if fixtures show up in `<sub-title>` that
  titles miss (ynoTV #89). The import drops them today.
- **Grouping by sport:** only if tags or title prefixes are reliable.
- **Event channels** as a second source: only if the guide misses
  matches.
- **How the import marks fixtures:** a flag on `programme` or a small
  table, shaped by the title formats found.

## Later

- Live scores, after a research ticket on a stable source.
- Followed teams: fixtures of starred teams first.
- Reminders when a fixture starts. The app has no notifications yet.
- A setting to open the hub on a chosen provider.
