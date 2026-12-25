# 29: Two teams with one short name

Status: done. Blocked by: none. Started from `16ac24b`.

## Goal

A match of another team that only shares a listed team's short name is
not on the listed match's hub row.

## Context

Found in the user's check of ticket 27 (2026-12-25). With invented
names: a listed basketball match, `Harbor Herons` (short name `Herons`) at
home to `Juniper Anchors`, had one channel on its M3U row airing `Herons
v Summit`, a rugby match an hour before.

`match_listed` (`src/store/listed.rs`) takes an airing when one side of
its key equals one of the event's names, unless the other side is a team
of another listed event (`other_listed_team`, ticket 21). `Summit` plays
in a competition nobody follows, so nothing refuses it.

One side is enough on purpose: guides shorten or translate names, so the
other side is often a code or a nickname (`Herons v Jun`, `Herons v
Anchors City`). In the hub's window on 2026-12-25 that was 49 of about
2,390 airings on the Xtream provider and about 280 of 2,940 on the M3U
one. Requiring both sides would lose the right ones among them.

The kick-off may be 2 h before the listed start (`BEFORE`) to 30 min
after (`AFTER`), so a wrong match at a near time passes.

## Scope

- **Count first**, on a copy of the user's database: read every distinct
  airing matched by one side, on both providers, and mark it right or
  wrong. By each: which name matched (full or short), how far the
  kick-off is from the listed start, whether the other side looks like
  the other team (a shared word, a prefix, initials), and whether the
  title, competition or channel category names another sport
  (`fixture::sport`).
- **Then pick the rule** that drops the wrong ones and loses the fewest
  right ones, and write the counts and the pick here before building.
  Candidates, alone or together:
  - an airing whose words name another sport than the event's is out;
  - a match by a short name alone needs the other side to look like the
    other team;
  - a match by one side needs a kick-off nearer the listed start.
- An airing refused stays a fixture in the guide; it only leaves the row.
- `listed_event` stores a side's names folded, full name first, one per
  line. If the rule needs more than that, the migration clears
  `listed_fetch`, as migration 45 does.
- SPEC 8.2 (matching).

## Counted, and the pick (2026-12-25)

On a copy of the user's database, every distinct airing matched by one
side, read:

| | Xtream | M3U |
|---|---|---|
| distinct airings (guide rows) | 37 (about 110) | 26 (49) |
| wrong | 8 (9) | 5 (6) |
| wrong, matched by a short name | 3 | 3 |
| wrong, matched by a full name | 5 | 2 |
| wrong, the title names another sport | 3 | 3 |
| wrong, kick-off from the listed start | 120 min before to 21 after | 120 to 30 min before |
| right, kick-off from the listed start | 75 min before to 10 after | 90 min before to 5 after |
| right, the other side has a word of the other team, or its start | all but 3 | all but 1 |
| right, only the title names the other team | 3 (24) | 1 (15) |

- **Another sport's words** leave the wrong ones by a full name: old
  matches, friendlies and other cups of the same team.
- **A nearer kick-off** loses right ones: both kinds are at the same
  distances.
- **The other side looks like the other team** splits them with no error,
  for a short or a full name alike.

**Picked:** a match by one side needs the other team too, by either:

- a word of the airing's other side that is a word of the other team's
  names or the start of one, 3 letters or more (`Jun`, `Anchors City`,
  `Junip'r` by its part before the apostrophe). `city`, `united`, `utd`,
  `town`, `real`, `new` and `los` do not count: they are in several listed
  teams' names. Nor do `women`, `ladies` and `u21`-like marks (review);
- one of the other team's names, whole, in a title of the airing, outside
  the side already named (`HAR - HERONS VS JUN - ANCHORS`, whose key's
  side is only a code).

A code that is not the start of a word, in a title without the name, is
lost; the counts have none. An event with no stored name for its other
team is matched by one side as before. No migration: the names stored are
enough.

## Tests

Invented names only.

- `Herons v Summit`, an hour before `Harbor Herons v Juniper Anchors`, is
  not on its row, and makes no row when it is the only airing.
- `Herons v Anchors`, and the right one-sided shapes the counts found,
  still are.
- Ticket 21's tests pass unchanged
  (`one_side_named_and_another_listed_team_is_no_match`).

## Acceptance

- [x] The counts and the pick written here before building.
- [x] Tests above pass; `cargo test` and `cargo clippy` clean.
- [x] Counted again after, on both providers: wrong airings left, right
  ones lost. Rounded counts only in the repo.
- [x] Checked by the user.
- [x] `code-review` of the ticket's diff; findings fixed.

No new fetch or parsing of untrusted input: no `security-audit` box.

## Outcome (2026-12-25)

Matched again on the same copy, at the same time of day: the 8 and 5
wrong airings are gone, no other airing is lost or added, and as many
listed events have airings as before (41 and 49). The same again after
the review's fixes.

The review found that the named team's own words in a title could stand
for the other team (`Harbor Herons v Summit` for `Harbor Herons v
Harbor`), that `Uni` passed for `United` and `U21` for a team, and that a
number inside a name or a hyphen hid the right team. All fixed, with a
test (`the_other_team_is_told_by_its_own_words`).

## Out of scope

- Titles with ` at ` or a dash: ticket 28, which needs both sides named
  and so cannot make this mistake.
