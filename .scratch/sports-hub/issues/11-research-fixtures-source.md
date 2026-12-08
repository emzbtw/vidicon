# 11: Research an outside fixtures source

Status: open. Blocked by: none. Research only: no app code.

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

- [ ] Candidates compared from primary sources, with the user's
  sports in mind.
- [ ] Coverage and match rates measured on both providers.
- [ ] A recommendation the user accepts or rejects: a source (and an
  ADR 0001 amendment, and tickets), or stay with the guide.
- [ ] `security-audit` (guidance mode) of any probe that fetches with a
  key; findings fixed.
- [ ] `code-review` of the ticket's diff; findings fixed.
