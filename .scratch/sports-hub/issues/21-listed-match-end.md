# 21: Listed matches end on time, with only their own airings

Status: done (2026-12-14). Blocked by: 16 (done).

## Goal

A schedule-first hub row stops being live when its match is over, and
holds only airings of that match.

## Context

The user's check (2026-12-13, evening): a Premier League match that
kicked off at 19:00 UTC still showed as live after 22:00. Two rules
from tickets 15 and 16 caused it.

- **Late airings count, and the row ends with the last one.** An airing
  starting from 2 h before to 3 h after the listed start is the match
  (`store::BEFORE`, `store::AFTER`), and a row's stop is its latest
  airing's (`max(MATCH_STOP)` in `listed_rows`). That row took a
  delayed showing from 21:45 to 00:30 and event channels' 6 h slots from
  21:00, so it stayed live until 03:00. Over the last 24 h on the
  user's providers (both together, 2026-12-13): of about 280 matched
  airings, 23 start over 30 min before the listed start, about 160 within
  30 min of it, 20 from 30 to 90 min after, 76 from 90 to 180 min
  after. 32 of 63 rows were live at 22:51 UTC, 20 of them started more
  than 2.5 h before.
- **One side named lets other matches in.** One side named exactly is
  enough (ticket 15's decision, for short names and cities), so the
  row also took a women's match between one side and another club,
  and the other side's match against a third club. 31 airings on 15
  rows have the other side named as a different team of the listed
  events.

## Scope

- **Measured first:** `--probe-listed` gains counts of matched airings
  by start against the listed start (the buckets above), by sport,
  and of airings whose other side is another listed team. Run it on
  both providers on a match day; the user checks a sample of the late
  ones (90 to 180 min after) for live or not. The cutoff below is
  fixed from it with the user.
- **A late airing is not the match:** an airing counts from 2 h before
  to about 30 min after the listed start (the cutoff as measured);
  later ones are reruns or delayed showings and are not the row's.
- **A row ends on time:** its stop is the listed start plus its sport's
  length (football about 2 h 15 min; American football, basketball and
  the others as measured or from their usual lengths), not its last
  airing's end. A sport with no length set takes `MATCH_LENGTH`. The
  panel's airings, `R` and `S` are unchanged: an airing still on after
  the row's end does not keep the row.
- **One side named, the other not another team:** the one-side match
  stands only when the other side's key is not a side of a different
  listed event (any competition followed, any day stored). Both sides
  named still beat one.
- Sessions from the guide (ticket 17) keep their own rule: a session's
  end is its programmes'.
- SPEC 6.1 (the numbers), 8.2 (the rules); `docs/perf/sports-hub.md` if
  the match or a page slows.

## Decided

Measured 2026-12-13 at 23:15 UTC (`--probe-listed`, both providers,
events started in the last 24 h): of about 1,340 matched airings, about 100
kick off over 30 min before the listed start, about 1,200 within
30 min, 4 from 30 to 90 min after, 34 from 90 to 180 min after. 21 of
29 rows were still live over 2 h 30 min after their start. With the
user:

- **Cutoff:** 30 min after the listed start (`store::AFTER`).
- **Lengths** (`store::SPORT_LENGTHS`): football 2 h 15 min,
  basketball 2 h 30 min, ice hockey 2 h 45 min, baseball 3 h 15 min,
  American football 3 h 30 min, any other `MATCH_LENGTH` (2 h).
- **A row lasts its length:** it stays until its sport's length even
  when its airings end sooner, and those airings stay in the panel
  until then (so `R` and `S` still have a best channel). Otherwise a
  match whose airings are 2 h, from a title's kick-off or a 2 h slot,
  went at 2 h.
- **Sample of the late airings:** checked by the user on a match day,
  with the acceptance check below.

## Tests

- A listed match with an airing at its start and one 2 h after: one
  airing; the row is not live 2 h 30 min after the start.
- An event channel's slot from 2 h after the start, titled live: not
  the match.
- One side exact, the other spelled otherwise: the match, as before.
- One side exact, the other a different listed team: not the match.
- Each sport's row ends at its own length; a sport with none at
  `MATCH_LENGTH`.

## Acceptance

- [x] Measured on both providers; the cutoff and lengths decided with
  the user and recorded here; rounded numbers in SPEC 6.1.
- [x] Tests above pass; `cargo test` and `cargo clippy` clean.
- [x] Checked by the user on a match day: rows stop being live when
  the match ends, and no other match's airings in the panel.
- [x] `code-review` of the ticket's diff; findings fixed.

No new fetch or untrusted input: no `security-audit` box.

## Out of scope

- The guide-first hub's rules.
- Live scores or a source's end time for a match.
