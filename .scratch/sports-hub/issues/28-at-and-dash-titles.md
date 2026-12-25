# 28: Listed matches titled with `at`, a dash and other separators

Status: done but for the user's check. Blocked by: 27. Started from `b20101e`.

## Goal

An airing titled `Northwind at Juniper` or `Juniper - Northwind` is on
its listed match's hub row, without shows that only have an `at` or a
dash in their title becoming matches.

## Context

Found with ticket 27 (2026-12-25). `fixture::detect` knows ` v `,
` vs `, ` vs. ` and ` @ ` only. Guide rows starting within an hour of a
listed event and naming both its teams in full, over 4 days and 50
events, by what is between the teams:

| Between the teams | Xtream | M3U | Now |
|---|---|---|---|
| ` vs. ` | about 1,100 | about 750 | nearly all matched |
| ` vs `, ` v `, ` @ ` | about 210 | about 90 | most matched |
| ` at ` | about 1,970 | about 1,700 | never |
| ` - `, ` – `, ` — ` | about 670 | 23 | never |
| ` x ` | 55 | 0 | never |
| ` / ` | 30 | 0 | never |

So the hub misses more than half of these airings, and a match titled
only this way has no row.

The separators alone say little: of about 1M and 450k rows in the same
4 days, about 12k and 10k have an ` at ` and about 390k and 120k a
spaced dash, without being fixtures. Marking them all on import would
fill `programme_fixture` with shows.

## Scope

- **Rule:** a title with one of these separators is a match only when
  the two sides are both sides of one listed event, inside the usual
  window (`BEFORE`, `AFTER`). One side named is not enough, unlike
  ` v ` titles (`Live at Juniper`). Replays stay out (`replay`).
- **Decide first where it runs**, by measuring both on a copy of the
  user's database:
  - in `match_listed`, reading the unmarked rows in the events' windows
    and marking the ones that match. No new column, but the read has no
    index today, and a changed listing must unmark what it marked;
  - on import, storing a candidate key for rows with a separator. Cheap
    to match, but many rows to write and index.

  Whichever is picked must hold the import and matching times within
  SPEC's budgets and never load the guide into memory (ADR 0003).
  Write the numbers and the pick here before building.
- **Separators:** ` at ` and the dashes. ` x ` and ` / ` if the counts
  show no wrong matches.
- **Finding the sides:** a dash also splits a competition or a label
  off (`Coastal Cup - Juniper - Northwind - Live`), so more than one
  split of a title may need trying. Both sides must equal listed keys
  exactly, so a wrong split matches nothing. ` at ` puts the away side
  first, as ` @ ` does.
- **The rest of the hub:** a row these airings make or join has its
  channels, count, `R` and catch-up as others do, and one kick-off with
  the ` v ` airings of the same match.
- SPEC 3 (Fixtures), 6.1, 7.1, 8.2; `docs/adding-sports.md` if its
  check changes.

## Measured, and the pick (2026-12-25)

On a copy of the user's database, 50 listed events over about 3 days:

| | Xtream | M3U |
|---|---|---|
| programmes | about 1.08M | about 450k |
| unmarked rows in the events' days | about 990k | about 390k |
| reading them, titles included | 0.9 s | 0.3 s |
| of those with a separator | about 400k | about 120k |

- **In `match_listed`:** that read, on each match, in the background. A
  sport followed from the guide (ticket 17) already costs the same scan.
- **On import:** about 550k candidate rows over both providers. Writing
  their keys took 4.6 s and an index on them 0.9 s, and the database
  grew by 60 MB. The match then reads them in 0.1 s.

**Picked: `match_listed`.** It costs less in all, writes only the rows
that match (a few thousand), and no index. One column
was needed after all: `programme.listed` says the match marked the row,
so a changed listing can unmark it. A table of marks would go wrong when
an import replaces a marked row, and pins' copies would not carry it.

## Tests

Invented names only.

- `Northwind at Juniper`, `Juniper - Northwind`, `Coastal Cup: Juniper –
  Northwind` and `Coastal Cup - Juniper - Northwind - Live` at a listed
  match's time: all on its one row, with a `Juniper vs. Northwind`
  airing.
- A match titled only with ` at ` has a row.
- `Live at Juniper`, `Juniper - The Story` and `Breakfast at Northwind`
  at that time: not matches.
- The same titles outside the window, or as a replay: not matches.
- Two listed events at one time: each title goes to its own.
- A team with a number (ticket 27) in each of these shapes.
- An event dropped or moved by a new listing leaves no stale airing.

## Acceptance

- [x] The measurement and the pick written here before building.
- [x] Tests above pass; `cargo test` and `cargo clippy` clean.
- [x] The first table counted again after, on both providers, and every
  distinct title newly matched read for wrong ones. Rounded counts only
  in the repo.
- [x] Import, matching and hub opening times before and after, written
  here.
- [ ] Checked by the user on both providers on a match day.
- [x] `security-audit` (guidance mode) of the diff, as it parses
  untrusted titles; findings fixed.
- [x] `code-review` of the ticket's diff; findings fixed.

## Outcome (2026-12-25)

**Separators:** ` at `, ` - `, ` – `, ` — `, and also ` x ` and ` / `:
they added about 70 distinct titles, none wrong.

**The ticket's table counted again** on a copy of the user's database,
rows naming both teams within an hour of the listed start, and those on
the hub:

| Between the teams | Xtream | on the hub | M3U | on the hub |
|---|---|---|---|---|
| ` vs. ` | about 1,140 | all but 1 | about 750 | all but 2 |
| ` vs `, ` v `, ` @ ` | about 220 | all but 4 | 96 | 76 |
| ` at ` | about 2,060 | all but 3 | about 1,700 | all but 3 |
| dashes | about 680 | about 640 | 22 | 21 |
| ` x ` | 50 | 50 | 0 | |
| ` / ` | 29 | 29 | 0 | |

| | Xtream before | after | M3U before | after |
|---|---|---|---|---|
| hub airings | about 2,390 | about 4,350 | about 2,940 | about 5,010 |
| hub rows | 21 | 34 | 27 | 35 |
| airings of the last 24 h | 94 | about 650 | about 430 | about 1,170 |

**Titles read:** about 500 distinct. Six were wrong, a show of old
matches at the same hour; its word (`legendás`) is now a replay's, for
` v ` titles too, those from their next import. Two are a build-up show
(`<team> Pregame - A at B`), kept as ` v ` ones are.

**Times,** Xtream then M3U: a match took about 0.4 and 0.15 s before,
2.0 and 0.64 s now, in the background. Each import of a guide source ends
with the scan, 1.6 to 2.0 and 0.5 to 0.6 s. The hub's first page is
39 and 28 ms; on the stress guide its pages are as before.
Migration 46 takes a few ms.

**Changed by the review:**

- An import marks its rows in its own transaction. Before, the hub lost
  these airings until the refresh's other sources had downloaded.
- With no listed event left, the marked rows are unmarked.
- The rows read start a day before the first event, for an event
  channel's slots before the kick-off in their title.

**Security:** no slicing, bound parameters, at most 8 passes over a title
and a year check, each linear: a hostile title of 1.6 MB took under 9 s
in a debug build. No findings.

**Not covered:**

- Dashes without spaces (`Juniper-Northwind`), 21 rows.
- A channel's or show's own words on a team's side (`<show> Juniper -
  Northwind`).
- 20 M3U rows with ` v ` whose title gives the kick-off in another
  region's time, read as US Eastern (SPEC 7.1). They were missing before.

## Out of scope

- Titles naming one team, or the teams only in the description.
- Marking ` at ` and dash titles of matches no followed competition
  lists: the hub shows followed ones only (ticket 25).
