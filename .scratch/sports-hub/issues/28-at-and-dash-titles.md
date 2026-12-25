# 28: Listed matches titled with `at`, a dash and other separators

Status: open. Blocked by: 27.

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

- [ ] The measurement and the pick written here before building.
- [ ] Tests above pass; `cargo test` and `cargo clippy` clean.
- [ ] The first table counted again after, on both providers, and every
  distinct title newly matched read for wrong ones. Rounded counts only
  in the repo.
- [ ] Import, matching and hub opening times before and after, written
  here.
- [ ] Checked by the user on both providers on a match day.
- [ ] `security-audit` (guidance mode) of the diff, as it parses
  untrusted titles; findings fixed.
- [ ] `code-review` of the ticket's diff; findings fixed.

## Out of scope

- Titles naming one team, or the teams only in the description.
- Marking ` at ` and dash titles of matches no followed competition
  lists: the hub shows followed ones only (ticket 25).
