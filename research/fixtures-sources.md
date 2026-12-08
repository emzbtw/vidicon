# Outside fixtures sources for the sports hub

Sports hub ticket 11, researched 2026-12-08. Should the hub take its
matches from an outside list (teams, kick-off, competition) and use the
guide only for where they air? Candidates from their own pages, then
coverage and match rates on the user's two providers, counted with
`vidicon --probe-fixtures-list` (devtools, counts only).

## Why look

The guide alone cannot tell a live match from a rerun, two spellings of
one team, or a match from a show titled `A vs. B` (ticket 09: of 40
upcoming rows on ordinary channels the user marked, 27 were unknowable,
3 reruns, 10 not a match). A list gives each match once with its real
kick-off: an airing far from it is a rerun, every spelling maps to one
match, and shows that are not matches are in no list.

## Candidates

Read 2026-12-08. Pages that could not be read are marked.

### Multi-sport

**ESPN, unofficial** (`site.api.espn.com`, `sports.core.api.espn.com`).
No key, no published terms, no documentation from ESPN
(`developer.espn.com` serves an empty page); community gists are the
only guide. The core API lists 17 sports and about 345 leagues, 220 of
them football (soccer), 48 MMA, 25 rugby, 15 basketball, 12 baseball;
cricket lists none there (ESPNcricinfo is separate). Scoreboards take
one day per request (`?dates=YYYYMMDD`; a range is refused with a 400
for football), so two days ahead is about 700 requests. Times are UTC
(`2026-12-08T20:00Z`), teams carry ids and several names
(`displayName`, `shortDisplayName`, `abbreviation`, `location`). The
milestone set it aside for live scores: it can change or close without
notice.

**TheSportsDB** (thesportsdb.com). Football, US leagues, rugby, UFC,
motorsport, cycling, tennis and more, partly crowd-sourced (site
editors fill missing seasons and scores). Free key `123`, 30 requests a
minute, but the day's events (`eventsday.php`) return 3 events on it,
1,500 with Premium. Premium $9 a month (100 requests a minute, the v2
API); Small Business $20 for commercial apps. Terms (dated
`04/12/2026`): the free key is for "developing and testing"; Premium may
"develop, operate and publish personal, non-commercial apps"; data may
be stored locally; no attribution required. Has TV listings per event
(`eventstv.php`, `lookuptv.php`), coverage not described. Time fields
and their zone are not documented on the pages read.

**API-Sports** (api-football.com and its sister APIs: basketball,
American football, baseball, hockey, rugby, MMA, F1, handball,
volleyball, AFL). One API and quota per sport. Its site answers the
fetch tool with 403, so only search snippets were read: a free plan of
100 requests a day per sport with no card, limited to recent seasons
(cut-off not stated), Pro about $19 a month. A day's fixtures of every
football league is one request (`fixtures?date=`). Terms not read.

**BALLDONTLIE.** Free tier 5 requests a minute on free endpoints only;
$9.99 a month per league, $299.99 for all. US leagues, college, MMA,
golf, tennis, F1, esports and the big five football leagues. Terms
allow free or paid apps; keys may not be shared.

**Sportradar, SportsDataIO.** Commercial. Sportradar's trial is 30 days
and 1,000 requests; production is for customers. SportsDataIO publishes
no prices and scrambles trial data. Out for a personal app.

### Football only

**football-data.org.** Free for 12 competitions (the big five leagues,
Championship, Eredivisie, Primeira Liga, Brazil's Serie A, Champions
League, World Cup, European Championship), 10 calls a minute; paid
tiers €12 to €199 for up to 100 competitions. `utcDate` in UTC, a
`TIMED` status once the kick-off is fixed, team `name`, `shortName`,
`tla`. Terms: "Developer credentials may not be stored in code
repositories of open source projects", one key per application,
attribution required.

**Sportmonks.** From €29 a month for 5 leagues, no free tier; terms
allow personal, non-commercial use only and forbid sharing the account.

**openfootball** (`football.json`). CC0, no key, the big leagues and
their second and third tiers, updated daily; dates without kick-off
times, so no use for reruns.

### Cricket

**CricketData (CricAPI).** Free 100 requests a day, $5.99 for 2,000;
fixtures 7 days either side. Personal non-commercial use; a key per
user. Pages say 2022, possibly stale. Sportmonks has cricket from €29.

## Coverage on the user's data: ESPN

Measured 2026-12-08 against ESPN, the one keyless multi-sport source,
before paying for a key. A script outside the repo fetched every
league's scoreboard one day at a time: 5 days (2 back, 2 ahead) for all
345 leagues, about 1.7k requests, then 8 more days back for the about 80
leagues that had events, about 600 more. College basketball and
football need `groups=50` and `groups=80` or ESPN lists only featured
games. That gave about 2.6k events, 350 of them live or in the next
48 h; no cricket, and rugby nearly out of season.

`vidicon --probe-fixtures-list <file>` reads the hub's own rows
(`store::fixtures`, one per match, live and 48 h, shown channels) and
matches each to a listed event: both sides by name, exact (a listed
name, accents, punctuation and `FC`-like tags off) or loose (one side's
words hold the other's and share a word that names a team; a women's
side only matches a women's side), the nearest kick-off among equals.
There is no time window: the gap is what is measured, in the buckets
below. Figures are the Xtream provider's, then the M3U provider's:
about 880 and 1,150 hub rows.

- **Matched:** about 33 and 41 % of rows (28 and 37 % exact).
- **By kind** (the list's league where a side's name is listed exactly,
  else words in the title and competition):

  | Kind | Rows | Matched |
  |---|---|---|
  | US leagues (NFL, NBA, NHL, MLB) | 44, 69 | 84, 74 % |
  | College | 250, 360 | 70, 77 % |
  | Other football | 62, 96 | 52, 54 % |
  | Big football leagues and cups | 100, 140 | 33, 47 % |
  | Other sports ESPN lists | 18, 33 | 61, 52 % |
  | Rugby | 11, 29 | 27, 14 % |
  | Youth | 20, 26 | 5, 12 % |
  | Combat, cricket, high school | 51, 75 | 0 % |
  | No side listed, no kind word | 330, 330 | 0 % |

- **The last line,** 37 and 29 % of rows: a private sample of 45 of
  them was about a third shows that are not matches (court shows,
  films, reality TV), a third combat (boxing, often bouts years old,
  kickboxing, bare-knuckle), a fifth high school, and the rest European
  basketball, Canadian junior hockey and 3x3 basketball. ESPN lists none
  of those.
- **A side listed, not the match:** most of the unmatched football and
  US rows. The sample showed old matches aired again (past seasons'
  derbies, last week's games beyond the list's 10 days), youth sides
  that share a club's name, and short forms the matcher does not know
  (`N. Rovers` against `Northwind Rovers`, a city's name against the
  club's): an alias table would be needed.
- **Where matched airings fall** against the list's kick-off, exact
  matches. Rows with a title kick-off (event channels, ticket 07), about
  200 and 110: at it within 15 min for about 80 %, within 3 h for 89
  and 95 %; the guide already knew. Rows without one (ordinary
  channels), about 50 and 310: at the kick-off 35 and 44 %, 3 h or more
  after (reruns) 50 and 22 %, up to 2 h before (the slot opens with the
  build-up) 10 and 20 %, earlier 4 and 13 % (a private sample showed
  mostly 5 or 6 h: a zone error).
- **The other way:** of the listed events in the window, the hubs have
  about 10 and 22 of 38 in the big leagues, 140 and 150 of 190 college,
  12 and 15 of 15 US league games, 29 of 84 other football.
- **Cost:** matching about 1k rows against 2.6k events took 11 and
  14 ms in a release build, the list's index 2 ms: about 0.1 % of an
  import of about 12 s (ticket 09's figure), against ticket 03's budget
  of under 10 % added (5 % proposed). ESPN's fetch is the cost: one
  request per league and day, about 700 for 2 days of every league.

## Coverage: fixturedownload.com, alone and with ESPN

**fixturedownload.com** publishes one JSON feed per competition and
season (`/feed/json/{league}-{year}`): about 77 competitions in 10
sports (big football leagues and UEFA, US leagues, 14 rugby union and 5
rugby league competitions, BBL, IPL, ICC events, AFL, netball), times
in UTC (`2026-08-21 19:00:00Z`), home and away names, scores once
played. No key. Its feed page says it "is usually only updated once a
day" and "the json schema may change at any time without notice"; its
terms allow download "for your personal and non-commercial use only"
and forbid redistribution without written permission. Cloudflare
refuses Python's default HTTP client and serves curl.

Measured 2026-12-08 the same way: the two latest seasons of each
current competition, 118 feeds, events 10 days back to 3 ahead: about
500, 67 in the hub's window.

- **Alone:** 7 and 10 % of rows, nearly all big football and US
  leagues, which ESPN already lists.
- **With ESPN:** 33 and 41 %, as ESPN alone. Rugby gains 1 and 3 rows,
  cricket none (the BBL starts mid-December; 5 cricket events in the
  span).

So it adds nothing ESPN does not have in this season, and its terms
are narrower.

## Motorsport

The hub only lists titles with ` v `, ` vs `, ` vs. ` or ` @ ` (ticket
01), so a Formula 1 session is not a hub row today, whatever the
source. A source would have to give the sessions, and the hub find the
guide programme by time and words (`Grand Prix`, `F1`) on the channels
that air it: a detection of its own, not a matcher change. Free
sources, read 2026-12-08:

- **ESPN** (`racing/f1/scoreboard`): each weekend with every session
  (`FP1` to `Race`) and its UTC start. Unofficial, as above.
- **Jolpica-F1** (the Ergast API's successor, github.com/jolpica):
  no key, a custom User-Agent required, 4 requests a second and 500 an
  hour; `/ergast/f1/current/races` gives each race and its practice,
  qualifying and sprint sessions with UTC times. Terms (2026-12-05):
  "freely available for non-commercial use", data under CC BY-NC-SA
  4.0, no uptime promised.
- **OpenF1** (openf1.org): historical data from 2023 free with no key,
  30 requests a minute; live data €9.90 a month. Meetings have UTC
  start times, updated daily; whether future sessions are listed is
  not stated. CC BY-NC-SA 4.0, "non-commercial fan engagement".

## What a list would and would not fix

- **Reruns on ordinary channels:** fixed where the match is listed: half
  of the Xtream provider's matched ordinary rows and a fifth of the M3U
  provider's are reruns the guide cannot tell (ticket 09). That is about
  25 and 70 rows of about 440 and 760 ordinary rows.
- **Spellings:** fixed only with an alias table; ESPN's several names a
  team (full, short, location, abbreviation) cover most exact matches.
- **Shows that are not matches:** only if the hub lists listed matches
  alone, which would also drop every combat, high school, cricket and
  most rugby and youth row: 67 and 59 % of rows.
- **Event channels:** nothing; their title kick-offs already agree.

## Sketch, if a source is taken

- **Fetch:** on the refresh timer, the leagues the stored guide's rows
  matched last time plus a fixed set, live to 48 h ahead and 10 days
  back (for reruns), conditional where the source allows.
- **Store:** a `listed_match` table per source: id, kind, kick-off,
  each side's names folded as the probe folds them, fetched time;
  rows past 10 days dropped on each fetch. About 3k rows.
- **Match:** after each guide import and each list fetch, the hub's
  window only (about 1k to 2k rows), as the probe does: a row whose
  airing starts from 2 h before to 3 h after a listed kick-off is the
  match, and takes that kick-off; one starting later is a rerun. The
  result is a small table keyed by `(provider_id, fixture, kickoff)`
  the hub's read joins.
- **Aliases:** a table of a team's other names, filled by hand from the
  hub's panel ("this is X"), since no source lists the guide's spellings.

## Privacy and failure

ESPN's requests carry only a league and a date; a keyed source adds the
user's account. No channel, provider or guide data has to leave: the
matching runs locally on the stored guide. If the source is down, late
or lists no such match, the hub keeps today's guide rules for that row,
so a list can only add marks (`rerun`, a corrected kick-off), never hide
a match the guide shows.

## Decision

Decided with the user on 2026-12-08: **stay with the guide.** The user
wants free sources that need no sign-up for a key. Those are ESPN,
fixturedownload.com and openfootball; together they cover a third to
two fifths of the hub's rows and mark about 25 and 70 reruns, and none
covers combat, high school, cricket, most rugby or European basketball.
That does not justify an unofficial outside source. The hub keeps
taking its matches from the guide alone (ticket 09's rules), ticket 10
(sport categories) keeps shows that are not matches out, and Formula 1
is on the milestone's "Later" list.

Not measured: TheSportsDB Premium and API-Sports' free plan (both need
an account).
