# Milestone: sports hub

Planned 2026-12-05, after the idea was parked on 2026-10-24. Tickets in
`.scratch/sports-hub/`. The hub's own tickets, 03 on, were written from
01's numbers (SPEC 6.1, "Fixtures in the guide").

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
  provider's feed updates about every 4 h, at no fixed times (two
  changes seen in 9 h, about 3.5 h apart). It sends an `ETag` and no
  `Last-Modified` or `<tv date>`, so there is no feed time to schedule
  from: an M3U playlist's header feeds with a validator are checked
  every 30 min with conditional requests, a 304 when unchanged, and
  every 4 h without one. `refresh_hours` stays 12 or 6, so Xtream
  providers and the playlist itself keep their pace.
- **Detecting a fixture (ticket 01):** by title alone, with ` v `,
  ` vs `, ` vs. ` and ` @ `. A title that matches only by ` @ ` before a
  digit is a time (`@ 19:45`), not a fixture. `<category>` is on about
  400 of 606k programmes, so no schema change keeps it.
- **Sub-titles (ticket 01):** not stored: only 13 fixtures showed there
  and not in the title.
- **Grouping by sport (ticket 01):** not in this milestone. Categories
  are too rare, and the title prefix (on about 81 % of fixtures) names
  the competition, not the sport; it is the row's competition. Counted
  again after ticket 04 (SPEC 6.1): the prefix is often the event
  channel's name, and words name a sport for 13 to 40 % of rows. To be
  counted again on ticket 09's rows (one per match, no replays); a
  ticket of its own if the numbers support it. Ticket 13 counted it
  (2026-12-08, SPEC 6.1): words tell the sport for about 60 % of rows
  on both providers, below the 80 % proposed for a sport icon in place
  of the row's channel logo, so the logo stays; the ticket stays open
  to be revisited. Built 2026-12-09 at that coverage, the user's call:
  the row shows its sport's icon, a neutral one when none is told
  (told on 48 and 65 % of rows that day). Grouping stays out: the
  untold rows would be the largest group on Xtream, and groups break
  the hub's kick-off order. Filtering by sport is parked under Later.
  The schedule-first hub groups (ticket 19, 2026-12-13): every listed
  row has its competition's sport, and the user chose sections over
  one kick-off order there. The guide-first hub keeps one order.

- **No outside fixtures source (ticket 11, 2026-12-08):** the free
  sources with no sign-up (ESPN, fixturedownload.com, openfootball)
  match a third to two fifths of the hub's rows and none covers combat,
  high school, cricket or most rugby, so the hub stays with the guide
  (`research/fixtures-sources.md`).

## Carried into the hub tickets

- **Event channels** (ticket 07): every fixture programme is exactly
  2 h and one title airs on about 200 channels. Counted after ticket 04
  (SPEC 6.1, 2026-12-08), over 90 % of hub rows are event channels
  repeating a match in every slot until it starts, so 07 makes them one
  row per match at the time it is played, instead of adding event
  channels as a second source.
- **How the import marks fixtures** (ticket 03): about 67k of 606k
  programmes (11 %), so a flag with a partial index and a small table
  are both cheap; 03 picks one.
- **Titles are not stable** across feed updates (ticket 01): they hold
  the time, so an update drops and adds thousands. The hub keys
  nothing on a title across refreshes.
- **Recording a run's match** (ticket 14, after 05): `R` in the hub
  records the best channel's programme, on a run its last slot, which
  can end before the match does. 14 measures how often, then perhaps
  records from the title's kick-off instead, which needs schedules
  that follow the match rather than a title.
- **About 40k rows** fall in the window (live and 48 h) on the M3U
  provider, so the list pages like the channel list (ADR 0003) and the
  filter matters.

## Later

- Live scores, after a research ticket on a stable source.
- Followed teams: fixtures of starred teams first.
- Reminders when a fixture starts. The app has no notifications yet.
- A setting to open the hub on a chosen provider.

## Schedule-first for followed competitions (2026-12-13)

The user's check before ticket 08: too many hub rows look like reruns
or highlights. The guide cannot tell them (ticket 09), so the hub turns
schedule-first for the competitions the user follows (football, NFL,
NBA, F1, darts, snooker, more later): a schedule source lists the real
events, the guide says where they air, and a later airing is a rerun.
This reverses ticket 11 for followed competitions only, where coverage
is higher; the guide-first hub stays one key away.

- **Ticket 15 (done 2026-12-13):** ESPN for football, NFL and NBA,
  Jolpica-F1 for F1, the guide's words alone for darts and snooker (no
  free source without a sign-up; broadcasters' pages are the next step
  if words fail). Live or within 48 h, ESPN's followed events with an
  airing at the start: 23 and 55 of 58 (Xtream, M3U); a quarter of the
  hub's rows in followed competitions are such a match, the rest
  reruns, old matches and other sides. One side named exactly at a
  listed start is the match (5 and 31 rows otherwise lost to a
  spelling). SPEC 6.1.
- **Ticket 16 (done 2026-12-13, checked by the user on both
  providers on a match day):** sources as modules (ESPN, 32 competitions in a built-in
  catalogue), followed competitions picked in Settings › Sports
  (`follow` in `config.toml`), fetched on the refresh timer at 2 s a
  request, matched after each guide import and fetch. With one
  followed, the hub lists the listed matches with an airing; Tab
  toggles the guide-first hub, and the header says which is on and
  why when a source failed or nothing is stored. A page of 100 rows
  3.6 ms on the stress guide (`docs/perf/sports-hub.md`).
- **Ticket 17 (done 2026-12-14, checked by the user during a live
  darts session):** sessions (darts, snooker) on the same shape. The
  Later entry for F1 and the parked filter by sport moved here.
- **Ticket 20 (split from 17, 2026-12-13):** F1 sessions from
  Jolpica-F1, measured on the first 2027 weekend before the match is
  built (no session was in the guide's span). Ticket 08 does not wait
  for it.
- **Ticket 21 (done 2026-12-14, checked by the user on a match
  day):** the user's check found a listed
  match live hours after it ended. Airings starting long after the
  listed start count as the match and the row ends with the last of
  them; one side named also let other matches in. A cutoff after the
  start, a per-sport length, and a one-side match only when the other
  side is no other listed team, measured first.
- **Ticket 23 (done 2026-12-14, checked by the user during a live
  darts session):** the user's report of two session
  rows that took a single feed's title and start and few channels: a
  session titled and started as most of its airings title and start
  it, the shortest title of a tie, and airings without `live` joining
  a session they overlap, the guard against replays and stray
  re-airings picked from counts on the user's guide. Built
  2026-12-14: an airing joins from 1 h before to under 3 h after; the
  start counts guide channels, the title listed channels across the
  sport's sessions (the user's calls from the counts).
- **Ticket 24 (done 2026-12-15, checked by the user):** the user found the hub without
  the player in its right pane. The NOW PLAYING card and its buttons in
  the hub's detail panel while mpv runs, one component shared with the
  main screen; not RECENTLY PLAYED (the user's call).
- **Ticket 22 (done 2026-12-14, checked by the user on a match
  day):** the user's call: live rows
  latest kick-off first, so a match just gone live is at the top, then
  the rows to come in kick-off order; in the schedule-first hub within
  each section, and sections with a live row by their latest one.
- **Ticket 19 (planned 2026-12-13):** the schedule-first hub in
  sections per sport, ordered by first kick-off, each row with a short
  competition badge, picked by the user from a mockup. Grouping stays
  out of the guide-first hub (ticket 13's reasons); listed rows all
  have a sport.

## Followed competitions only (2026-12-15)

The user's call during ticket 08: followed is the default, the
every-match list goes unused, and missing sports will be followed as
they come. **Ticket 25** drops the guide-first hub, its Tab toggle, the
sport categories that filtered it (migration 43 drops `category_sport`)
and the probes that served only it (`--probe-runs`,
`--probe-fixtures-list`; their counts stay in SPEC 6.1). With nothing
followed the hub offers the follow picker on every `b` (ticket 08, the
user's call after unfollowing everything), and points to Settings ›
Sports once it is closed. `docs/adding-sports.md` says how to add a
competition, sport, source or icon.

- **Ticket 26 (done 2026-12-15, checked by the user):** the follow
  picker shows every competition at once, in a box per sport.
- **Ticket 27 (done 2026-12-25, checked by the user):** numbers inside
  a team's name no longer hide its matches.
- **Ticket 28 (done 2026-12-25, checked by the user on both
  providers):** listed matches titled with ` at `, a dash, ` x ` or
  ` / `, both sides named.
- **Ticket 29 (done 2026-12-25, checked by the user):** a team with a
  listed team's short name is not on that team's row.
