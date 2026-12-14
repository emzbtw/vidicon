# 23: Session titles and airings from all the channels

Status: done (2026-12-14). Blocked by: none (ticket 17's rule is built).

## Goal

A guide session (ticket 17) is titled as most of its channels title
it, and lists the channels airing it even when they do not say `live`.

## Context

The user's report (2026-12-14): in the schedule-first hub, two session
rows on the M3U provider did not look like the rows beside them.

- **Darts, 14 December, 13:00 UTC, 3 channels.** The only airing
  saying `live` was a US pay-per-view event channel's run, whose title
  gives its start (`LIVE | <EVENT IN CAPITALS> (FIRST ROUND) | <weekday
  date> 08:00 EST (US) | <tags> | <service> PPV 1`). That start
  became the session's, and its title, without `LIVE`, the row's, with
  the date, region and service still in it. A second US event channel
  and a programme reading `<event> : Day 3 Night Session` at 13:00
  (most likely a replay) joined it, as they start 0 to 15 min after.
  The main broadcast, `<event>` on about 40 channels from 14:30, does
  not say `live` and starts 90 min after, so it did not join. The
  session is real: the provider's event channels list a Day 3
  afternoon session.
- **Snooker, 15 December, 10:00 UTC, 1 channel.** The only airing
  saying `live` is one channel's table feed (`<series> <event> : Round
  01-Session 4-Table 1 ᴸᶦᵛᵉ`), which became the row's title. The
  broadcasts of the same morning on 3 channels (`Snooker: <event>`,
  the event in other languages) start at 09:00, before the session,
  so none joined.

The rows beside them look right because there the main channels say
`live`, so they set the start and title. Ticket 17 titles a session
from its `live` airings alone and joins an airing without `live` only
when it starts 0 to 15 min after the session's start: snooker replays
start together on 25 to 60 channels each night, and a wider rule would
let them in.

## Scope

- **Title:** the title most of the session's airings give, those
  without `live` that join it included, folded and without `Live` as
  now; the shortest of a tie, as a feed's tags only add to a title.
  Not the least of a tie, as now: the snooker row's four airings give
  four titles, and the table feed's sorts first (a space before a
  colon). The darts row above would read `<event>`.
- **Joining:** an airing with the sport's words and no `live` joins a
  session it overlaps, not only one starting 0 to 15 min before it.
  Still none alone. Before choosing the guard against replays, count
  on a copy of the user's database, both providers, 13 to 16 December:
  the airings without `live` that overlap a session, by when they start
  against it (before, at, after) and by whether the same title airs on
  that channel again within 24 h; the replays (ticket 17's 25 to 60
  channels a night) that overlap any session; and the stray re-airings
  that would join, programmes on channels in another country's time
  (the darts row's `Day 3 Night Session` at 13:00) that overlap a
  session they do not air, counted by a title naming another session
  or day. Pick the guard
  with the user from those counts, for example: start no more than 1 h
  before the session or before it ends, or the channel airs no other
  programme with the sport's words that day.
- **Start:** where most of the session's airings start, those without
  `live` that join it included, the earliest of a tie; not only its
  `live` airings, so the title and start come from the same channels.
  The darts row above would start at 14:30, where about 40 channels
  start, not at the one feed's 13:00. Joining is still against the
  `live` airings' span; the start is taken after. Confirmed with the
  user from the counts. A session's id is its provider and start
  (ticket 17), so a session whose start moves is a new row.
- SPEC 6.5; `docs/milestones/sports-hub.md`.

## Counts and decisions (2026-12-14)

On a copy of the user's database, 13 to 16 December, airings counted
per guide channel, rounded:

- Without `live` and overlapping a `live` session: Xtream about 250
  darts (90 start before the session, 140 at it, 25 after) and 580
  snooker (50 before, 420 at, 115 after); M3U about 15 darts and 7
  snooker.
- The same title again on that channel within 24 h: about 80% of
  them, the main broadcasts at the start too. The channel airing
  another programme with the sport's words that day: about 75%.
  Neither tells a replay.
- Starting over 1 h before: about 60 on Xtream, half of them
  placeholders running for days, most of the rest an afternoon's
  airings in a span one long `live` programme stretched into the
  evening.
- Replays (10 or more guide channels starting together without
  `live`): 24 such starts for Xtream snooker, 9 overlapping a session,
  7 of those the main broadcast at its start; the replays inside one
  are about 50 airings at 00:30 and 01:00, 5.5 h after the start, in
  an evening session one 7 h `live` programme runs to 02:00.
- Stray re-airings: the darts row's 2, on one guide channel in another
  country's time; about 45 overlapping titles on Xtream and 10 on M3U
  name a day or session, most the session's own.

The user's calls:

- **Guard:** an airing without `live` joins a session it overlaps when
  it starts from 1 h before to under 3 h after the `live` airings'
  start.
- **Start:** where most of the session's guide channels first air it,
  the earliest of a tie. Counted by listed channels first (the darts
  row's main broadcast is one guide channel carried by about 40), it
  moved an M3U evening row to 22:00 (that guide channel joins for the
  last hour) and two Xtream evening rows an hour early (a build-up), so
  guide channels it is. The darts row starts at 13:00, not 14:30: both
  US feeds' stamps say 13:00 and the main broadcast's guide in the
  copy begins at 14:30.
- **Title:** the user wants one event's rows to read alike. A session
  takes the one of its airings' titles (without `Live`) that the most
  listed channels give across all the sport's sessions on the
  provider, the shortest of a tie. On the copy every darts and snooker
  row of one provider reads the same.

## Tests

- A session whose one `live` airing is an event channel's run with
  extra tags in its title, and three channels airing it without `live`
  under a shorter title: the row has the shorter title and four
  airings.
- An airing without `live` that starts an hour before the session and
  overlaps it joins; one that overlaps it after it starts joins.
- Four airings with four titles: the shortest is the row's title.
- One `live` airing at 13:00 and three without `live` at 14:30 that
  overlap it: the session starts at 14:30.
- Replays starting together on many channels after a session has
  ended make none and join none; the guard chosen above is tested at
  its edge.
- Ticket 17's tests still pass, or are changed where this ticket
  changes the rule.

## Acceptance

- [x] Counts above taken and the guard picked and the start rule
  confirmed with the user; recorded here, rounded, no channel or
  programme names.
- [x] Tests above pass; `cargo test` and `cargo clippy` clean.
- [x] On a copy of the user's database: the two rows above have the
  event's plain title, the main broadcast's start and its channels.
  The darts row: 13:00 by the start rule the user picked (see Counts
  and decisions), 6 airings on 80 listed channels (3 before), the
  event's name. The snooker row: 09:00, 5 airings (1 before), titled
  as the rows beside it. No other row's start moved.
- [x] Checked by the user on a darts or snooker day (2026-12-14,
  during a live darts session).
- [x] `code-review` of the ticket's diff; findings fixed (2026-12-14,
  since `317efd2`). Fixed: the doc comment's wording on the rejected
  start rule; `live_from`/`live_to` and `listed_channels` for unclear
  names; a test for replays inside a session one long `live`
  programme stretches; the listed-channel count tested in the store
  (two channels on one guide); SPEC 6.5 says a title's score sums over
  the sessions read. Left: the start computed twice (`live` airings
  for the join window, then all), titles scored twice per session, and
  the helpers nested in `sessions` beside its local `Airing`; a
  title's score counts a channel once per session it airs, so a title
  across the week's sessions wins, which is the point; an airing that
  fits two sessions joins the first.

No new fetch or untrusted input beyond ticket 17's: no
`security-audit` box.

## Out of scope

- Not letting a single feed form a session alone (option 3 of the
  report): it drops both rows instead of fixing them.
- Sessions no airing calls `live` (ticket 17's still missed case).
- F1: ticket 20.
