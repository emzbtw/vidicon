# 11: Research an outside fixtures source

Status: done (2026-12-08): stay with the guide. Blocked by: none. Research only: no app code.

## Goal

Decide, with numbers, whether the hub should take its matches from an
outside list of fixtures (teams, kick-off, competition) and use the
guide only for where they air.

## Context

The guide alone cannot tell a live match from a rerun, nor two
spellings of one team apart, nor a match from a show titled `A vs. B`
(ticket 09: the user's sample, 27 of 40 rows unknowable; about 10 and
27 duplicate rows left; the one-team-at-a-time rule cost 7 to 12 %
more import, `docs/perf/sports-hub.md`). A fixtures list would give
each match once, with its real kick-off: an airing far from it is a
rerun, every spelling maps to one match, and shows that are not
matches are in no list. Ticket 10 (sport categories) may not be needed
if this goes ahead.

The milestone set live scores aside (2026-12): ESPN's API is
unofficial, any other source is an outside service with a key and a
limit. The same questions apply here.

## Scope

- **Candidates:** free and paid fixtures sources (official APIs, open
  data, the unofficial ones for comparison), from their own docs:
  sports and competitions covered, how far ahead, kick-off times and
  zones, team identifiers and name variants, update frequency, key,
  rate limits, price, terms of use (may an app ship with it, may users
  bring their own key), stability record.
- **Coverage on the user's data** (counts only, as the probes): for each
  likely candidate, the share of the hub's rows on both providers it
  would have, by competition kind (big football leagues, US sports,
  cricket, rugby, combat, lower leagues and youth, college and high
  school). A probe or a script fetching a sample with a key the user
  gives, never committed.
- **Matching:** how guide fixtures would map to listed matches (teams
  and kick-off within a window), what share match on the user's data,
  and a sketch of where it runs (after each guide import) and what it
  stores. Its import cost estimated against ticket 03's budget.
- **Privacy and failure:** what requests reveal, what the hub shows when
  the source is down or does not list a match (the guide rules today).
- Findings in `research/fixtures-sources.md`, measurements rounded in
  SPEC 6.1; no real provider data (AGENTS.md).

## Acceptance

- [x] Candidates compared from primary sources, with the user's
  sports in mind (API-Sports from search snippets: its site answers
  the fetch tool with 403).
- [x] Coverage and match rates measured on both providers: ESPN and
  fixturedownload.com, the free sources with no sign-up (the user's
  rule, 2026-12-08).
- [x] A recommendation the user accepts or rejects: a source (and an
  ADR 0001 amendment, and tickets), or stay with the guide. Accepted
  2026-12-08: stay with the guide.
- [x] `security-audit` (guidance mode) of any probe that fetches with a
  key; findings fixed. None fetches with a key: the probe reads a file,
  and the keyless fetch scripts stayed outside the repo.
- [x] `code-review` of the ticket's diff; findings fixed (2026-12-08):
  events without two named sides left out, `@` keys split, rows without
  two teams counted in the total, a women's side never matches the
  club's, `before` split at 2 h, college before youth in the list's
  kinds, `days_from_civil` reused, the doc's shares and table made to
  add up. Run again for any later diff (a keyed fetch script).

## Hand-off (2026-12-08, first session)

The user chose (2026-12-08) a multi-sport source over football-only
ones, and to measure ESPN's keyless unofficial API first, deciding on
keyed sources after its numbers. Done, in the commit after `0a8e540`:

- `--probe-fixtures-list <path>` (devtools, `src/probe/fixtures_list.rs`):
  hub rows against a JSON list a script fetched, counts only.
- `research/fixtures-sources.md`: candidates from their own pages,
  ESPN's coverage on both providers, a sketch, a recommendation.
  SPEC 6.1 has the rounded numbers.
- The fetch script is in the session's scratchpad, not the repo: one
  scoreboard request per league and day (ESPN refuses date ranges),
  `groups=50`/`80` for college.

ESPN matched 33 and 41 % of rows; it fixes reruns only where it lists
the match (about 25 and 70 rows). The recommendation, not yet accepted
or rejected: not ESPN, never a list as the only source, marks only;
measure TheSportsDB Premium for a month before deciding, else stay with
the guide. Left open: API-Sports' pages answer 403 to the fetch tool
(read from search snippets only); the user's decision; a keyed fetch
script and its `security-audit` if TheSportsDB is measured.

## Later note (2026-12-08, same session)

The user rejected paid sources: free only. Measured fixturedownload.com
too (no key, curl only, Cloudflare refuses Python's client): it adds
nothing to ESPN this season. Motorsport read up (ESPN, Jolpica-F1,
OpenF1): F1 sessions are not hub rows, so any source for them is a
feature of its own. Left: API-Sports' free plan (free key), or close as
"stay with the guide"; the user's call.

## Decision (2026-12-08)

The user wants free sources that need no sign-up, and those (ESPN,
fixturedownload.com, openfootball) cover a third to two fifths of the
hub at best: stay with the guide. No ADR amendment, no tickets. Ticket
10 (sport categories) stays the way to keep shows out of the hub.
Formula 1 went to the milestone's "Later" list.
