# 09: One row per match across airings, no replays

Status: open. Blocked by: 07.

## Goal

The hub lists each match to be played or live once, whichever channels
and times air it, and leaves out replays, highlights and reruns.

## Context

The user's check of ticket 07 (2026-12-08) found plenty of duplicates.
A read-only count of the hub's window on both providers: about 1.75k
rows are 1.35k matches (Xtream) and 2.65k rows are 1.75k matches (M3U),
grouping rows by team names. Of about 700 groups with more than one
row:

- About 560 are the same match aired again at other times on ordinary
  channels: reruns, replays and highlights, up to 8 airings over two
  days. Ticket 07 keeps an ordinary channel's fixture as its programme,
  so each airing is a row.
- About 130 are one airing whose titles differ across channels, often
  only in the competition prefix (`Cup Final: A v B` against
  `Coastal Cup - Cup Final: A v B`). The row key is the whole folded
  title (`fixture`, ticket 03).
- About 25 are title kick-offs that disagree, or one titled and one not.

Replay and rerun shapes seen: `Replay`, `Full match replay`,
`Highlights`, `HL`, and a past season or year before the match
(`2022: A v B`). Reruns with no marker exist too: the same title airs
again hours later.

The user's decisions (2026-12-08): one row per match at its next
airing, the panel listing the airings (option a); the key is the team
names; replays, highlights and reruns get no hub row and are not
counted. They stay in the guide and search.

## Scope

- **Measure first**, counts only, on both providers (extend
  `--probe-runs`): for a team-names key (the title less its
  competition prefix, stamps, dates, times and trailing labels such as
  ` - MD 6` or `(HD)`), how many rows and matches the window has, and
  how many groups still split, by cause; how many rows carry each
  replay word, and how many airings repeat a title that aired earlier
  in the stored guide; how often the same teams play twice within
  48 h with no replay marker (a series), which a key on teams alone
  would merge. Findings rounded in SPEC 6.1.
- **The key:** team names, from those numbers. Competition, stamps and
  labels out; `vs`, `vs.` and `@` folded to `v` as now. Stored by the
  import beside `fixture` (or replacing it) so the hub keeps reading in
  index order; a migration fills it.
- **One row per match:** the airings of one key in the window are one
  row at its next airing, or `LIVE` while one airs. Event channels'
  runs and title kick-offs (ticket 07) still give the match's time.
  If the counts show series, the row keeps the kick-off in its key
  where titles give one.
- **Replays out:** a programme with a replay word, a past year or
  season prefix, or (if the counts support it) a title that aired
  earlier in the guide, is not a hub fixture. Words from the counts,
  not a guess.
- **The panel** lists the match's airings: time and channel, the next
  first. Enter plays the live or next one.
- Paging, the count and `G` keep 04's budgets (`docs/perf/sports-hub.md`).
- SPEC 5 ("Fixtures"), 6.1 and 8.2.

## Tests

- The same match on two channels at one time, titles with different
  competition prefixes: one row, `+1`.
- One match aired at 13:00, 18:00 and 02:00 on ordinary channels:
  one row at 13:00 (or the next one once it ends), three airings in
  the panel.
- `Replay`, `Highlights`, `HL` and `2022: A v B` titles: no row, not
  counted.
- A rerun with no marker, per the rule the counts give.
- An event channel's run with a title kick-off: as in ticket 07.
- The count and paging over the new rows.

## Acceptance

- [ ] Measured on both providers; numbers in SPEC 6.1.
- [ ] Tests above pass; `cargo test` and `cargo clippy` clean.
- [ ] Budgets re-measured in `docs/perf/sports-hub.md`.
- [ ] Checked on both providers by the user: one row per match, no
  replays.
- [ ] `code-review` of the ticket's diff; findings fixed.

## Out of scope

Grouping by sport: counted on this ticket's rows, then a ticket of its
own if the numbers support it (milestone, "Grouping by sport").
