# 15: Schedule sources for followed competitions

Status: open. Blocked by: none.

## Goal

Choose, with numbers, the schedule sources a schedule-first hub reads
for the competitions the user follows, and measure how their events
match the guide on both providers.

## Context

The user's check (2026-12-13, before ticket 08): too many hub rows look
like reruns or highlights. The guide cannot tell a rerun on an ordinary
channel (ticket 09: the user's sample, 27 of 40 unknowable), so more
guide rules will not fix it. Decided with the user (2026-12-13): the
hub turns **schedule-first** for the competitions the user follows. A
schedule source lists the real events and their start; the guide only
says where each airs. An airing far after the listed start is a rerun;
an event not listed is not a row.

This reverses ticket 11 ("stay with the guide") on narrower grounds:
ticket 11 judged coverage over every sport in the hub (ESPN matched 33
and 41 % of rows), while the user follows a few competitions, where
coverage is higher (US leagues 84 and 74 %, football 33 to 54 % by
league, `research/fixtures-sources.md`).

The user follows football, NFL, NBA (not other basketball), F1, darts
and snooker (2026-12-13), and wants to add more later. `--probe-runs`
that day, Xtream then M3U: about 400 and 1,400 hub rows; football 49 and 260,
basketball 23 and about 260, American football 5 and 48, motorsport 1 and 0;
sport not told about 230 and 620.

## Scope

- **The user's competitions:** which football competitions (leagues,
  cups, internationals), decided with the user; NFL, NBA; F1; which
  darts and snooker tours.
- **Sources,** from their own docs, added to
  `research/fixtures-sources.md`: ESPN (football, NFL, NBA, F1) is
  measured already; Jolpica-F1 for F1; and for darts and snooker, find
  candidates (snooker.org's API, TheSportsDB, any other) with what
  each needs: key or sign-up, limits, terms for a personal app, how
  far ahead, times and zones, whether it lists sessions or single
  matches. The user's rule of 2026-12-08 (free, no sign-up) is asked
  again where a sport has no such source.
- **Coverage on the user's data** (counts only, both providers, a probe
  that reads a fetched file as `--probe-fixtures-list` does, or that
  file's format extended):
  - Matches (football, NFL, NBA): listed events in the window with an
    airing in the guide; of those airings, at the listed start (within
    2 h before to 3 h after) or later (reruns); hub rows today in those
    competitions that match no listed event (reruns, shows, other
    leagues).
  - Sessions (F1, darts, snooker): guide programmes with the
    competition's words, by title shape (`--probe-runs`' shapes), and
    how many fall at a listed session's time on a channel that airs
    the sport. Whether words and time alone find the live airing.
- **Followed competitions as data:** a sketch of how a competition is
  named in the settings and maps to a source and its league id, so a
  later competition from a supported source is one entry.
- **Decide with the user:** the sources, the competitions, and the
  ADR 0001 amendment (an outside schedule source beside the provider).
  Ticket 16 and 17's scope is fixed from it.

## Acceptance

- [ ] Sources compared from primary docs; darts and snooker found or
  ruled out; findings in `research/fixtures-sources.md`.
- [ ] Coverage measured on both providers; rounded numbers in SPEC 6.1.
- [ ] The user's decision recorded here, and in the milestone doc.
- [ ] `security-audit` (guidance mode) of any probe or script that
  fetches; findings fixed. Fetch scripts stay outside the repo, as in
  ticket 11.
- [ ] `code-review` of the ticket's diff; findings fixed.

## Out of scope

- Building the hub's new rows: tickets 16 and 17.
- Live scores and results.
