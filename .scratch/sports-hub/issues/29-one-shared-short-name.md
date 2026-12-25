# 29: Two teams with one short name

Status: open. Blocked by: none.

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

## Tests

Invented names only.

- `Herons v Summit`, an hour before `Harbor Herons v Juniper Anchors`, is
  not on its row, and makes no row when it is the only airing.
- `Herons v Anchors`, and the right one-sided shapes the counts found,
  still are.
- Ticket 21's tests pass unchanged
  (`one_side_named_and_another_listed_team_is_no_match`).

## Acceptance

- [ ] The counts and the pick written here before building.
- [ ] Tests above pass; `cargo test` and `cargo clippy` clean.
- [ ] Counted again after, on both providers: wrong airings left, right
  ones lost. Rounded counts only in the repo.
- [ ] Checked by the user.
- [ ] `code-review` of the ticket's diff; findings fixed.

No new fetch or parsing of untrusted input: no `security-audit` box.

## Out of scope

- Titles with ` at ` or a dash: ticket 28, which needs both sides named
  and so cannot make this mistake.
