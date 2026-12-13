# 16: Schedule-first hub for followed matches

Status: done. Blocked by: 15 (done).

## Goal

For the competitions the user follows that are played as matches
(football, NFL, NBA, per ticket 15), the hub shows the listed matches,
each with the airings at its start, and no reruns, highlights or shows.

## Context

Ticket 15 picks the sources and competitions and measures them. This
ticket builds the shape every later sport plugs into; ticket 17 adds
sessions (F1, darts, snooker) on it. What the hub has stays: the
screen, paging, `S`, `R` from the kick-off (ticket 14), catch-up, the
team keys (ticket 09) and sport icons (ticket 13).

## Scope

- **ADR 0001 amended:** a schedule source beside the provider, for
  followed competitions only; what it is told (league and dates, no
  provider or guide data).
- **Sources as modules behind one interface:** given a competition and
  a date range, return events (id, start in UTC, the competition, two
  sides with their names, or a session name for ticket 17). One module
  per source from ticket 15: ESPN here (football, NFL, NBA; one
  scoreboard request per league and day). A new source is a new module;
  nothing else changes.
- **Followed competitions** (Settings, SPEC 4.2, `config.toml`): a list
  of entries naming a source and its competition. None by default: the
  hub is as today until the user follows one. Adding a competition from
  a supported source is one entry.
- **Fetch** on the refresh timer: followed competitions, from 10 days
  back (to know what has been played) to 48 h ahead, conditional where
  the source allows, rate-limited as provider requests are (SPEC 6.2).
  Stored in a table of listed events (migration), each side's names
  folded as the team keys are; past 10 days dropped on each fetch.
- **Match** after each guide import and each fetch, the hub's window
  only: an airing whose teams match a listed event, or with one side
  named exactly (ticket 15: 5 and 31 live rows lost to a spelling
  otherwise), and that starts from 2 h before to 3 h after its start
  is that match and takes its start; later is a rerun.
- **The hub's rows** with competitions followed: one per listed event in
  the window that has an airing, in kick-off order; its airings in the
  panel. Rows from competitions not followed, and guide rows matching
  no listed event, are not shown. One key shows the guide-first hub
  (as today) again, and the header says which is on (key decided with
  the user, SPEC 8.3).
- **Failure:** a source down, late, or changed: the hub says so in its
  header and shows the last fetched events; with none stored, that
  competition's guide rows as today. Never an empty hub without a
  reason.
- SPEC 6.1, 6.2, 7.1, 7.2, 8.2; `docs/perf/sports-hub.md` for the fetch
  and the match against the page budget.

## Tests

- A listed match with a live airing and a rerun 6 h later: one row, the
  rerun not an airing of it.
- One side spelled otherwise, the other exact, at the listed start: the
  match; the same at another time: no row.
- A guide `A v B` in a followed competition that is not listed: no row.
- No competitions followed: the hub's rows are unchanged.
- A source that fails: the header says so; stored events still show.
- The key toggles between the two hubs.
- A fake source module in tests, so no test fetches.

## Acceptance

- [x] Tests above pass; `cargo test` and `cargo clippy` clean.
- [x] Checked by the user on both providers for a match day
  (2026-12-13).
- [x] `security-audit` (guidance mode) of the fetch (untrusted input,
  network); findings fixed. 2026-12-13: the host is fixed per source
  (`https://site.api.espn.com`); the competition id from `config.toml`
  is letters, digits, `.`, `_`, `-` and `/`, with no empty, `.` or `..`
  segment (added in review, so an id cannot climb to another path on
  the host); the date is digits only; bodies capped at 4 MB, 20 s
  timeout, errors without the URL; the request carries the league and
  date only, no provider, guide or account data; responses are parsed
  as JSON into typed fields and stored as text through bound
  parameters.
- [x] `code-review` of the ticket's diff; findings fixed. 2026-12-13,
  since `73c37ef`. Fixed: an ESPN answer without `events` parsed as an
  empty day and deleted the stored events (now an error; an empty day
  sends `[]`, checked); a failed day was hidden once a later day
  answered (the error now stays until a pass in which all of the
  competition's due requests answer, which also covers a source that
  stays late); side keys deduplicated across the whole list. Each
  row's channels read every channel per airing (5 ms a row, found by
  the bench), now 3.6 ms a page. Not changed: the claim that external
  guide sources skip the rematch (they import inside the EPG stage,
  which the rematch follows); per-competition guide rows when only some
  competitions have events stored (whole-hub fallback, the user's call
  in the hand-off); the `listed_*` and `fixture_*` dispatch in `Hub`
  and the `follow\tevent_id` row key as plain strings (judgement calls,
  left).

## Out of scope

- Sessions: ticket 17.
- Followed teams, live scores, an alias table.
