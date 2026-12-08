# 09: One row per match across airings, no replays

Status: done. Blocked by: 07 (done).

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

- [x] Measured on both providers; numbers in SPEC 6.1 (`--probe-runs`).
- [x] Tests above pass; `cargo test` and `cargo clippy` clean. Test 2
  follows the user's decision (2026-12-08): a later airing is a rerun,
  so the row leaves when the earliest airing ends.
- [x] Budgets re-measured in `docs/perf/sports-hub.md`: hub reads met
  (one page a run near 17 ms); the import is +6.5 % over ticket 07's,
  about 17 % over the pre-fixture figure, for the user to accept or not.
- [x] Checked on both providers by the user: one row per match, no
  replays.
- [x] `code-review` of the ticket's diff; findings fixed (2026-12-08): a
  season ends when the next starts in July; a short day or month word,
  `at` or `on` at a side's end is the team's unless a date or time
  follows; the panel takes a channel's slot from its earliest airing;
  Enter's channel is at most a minute old (the minute tick re-reads
  pages). Left: the pattern list written out in four places, the probe's
  copies of the series gap and window, and `HubSlot`'s tuple.

## Out of scope

Grouping by sport: counted on this ticket's rows, then a ticket of its
own if the numbers support it (milestone, "Grouping by sport").

## Hand-off (2026-12-08, end of first session)

The work above is uncommitted on `main`, since `07657e7`. The user's check on
the real providers: **reruns still show** as matches starting in some
hours. The rule only catches a rerun when an earlier airing of the same
teams is in the stored guide, within 48 h before it. Cases it cannot
see, still to be counted:

- The live airing was before the guide's reach, or on a channel or
  source the provider does not list, so the earliest airing in the
  window is itself a rerun.
- Team names spelled otherwise on the live airing (about 25 and 70
  pairs at one start split on spelling, SPEC 6.1).
- A rerun with no marker and no earlier airing at all: the guide alone
  cannot tell it from a live match.

The user's view: telling live from rerun may not be possible from the
provider's guide alone, without an outside source of fixtures. Next
session: count the rows the user sees as reruns (by channel kind, title
shape, title kick-off or none, time of day against the competition's
usual hours) before choosing between more guide rules and an outside
source (the milestone's "Later", and research first, as for live scores).

Also open: the import is +6.5 % over ticket 07 (about 17 % over the
pre-fixture figure), not accepted yet (`docs/perf/sports-hub.md`).

## Rerun counts (2026-12-08, second session)

`--probe-runs` now counts the upcoming (not live) hub rows by what the
guide could tell a rerun by. Xtream, then M3U: about 950 and 1,300 rows.

- By kind: event channel with a title kick-off 400 and 310, event
  channel without 120 and 220, ordinary channel with no title kick-off
  440 and 760. Every unknown is in the last class.
- Of those ordinary rows, signals of a rerun: the channel's guide starts
  under 12 h before the airing 180 and 230; an ended airing within 48 h
  spelled otherwise 40 and 180; the channel's airings are 25 %+ reruns
  by the rule 120 and 320; start 06:00 to 15:00 UTC, when about 9 % of
  title kick-offs fall, about 120 and 140. Rows with none of these: 90 and
  140; one: 250 and 410; two or more: 100 and 200.
- No signal has a measured hit rate: there is no ground truth in the
  guide. Any rule on them hides some live matches on ordinary channels,
  where real titles rarely carry a kick-off.

The user marked a sample of 40 such rows (2026-12-08): 3 reruns, 10 not
a match, 27 unknowable. Decisions: no rerun rule beyond the earlier
airing one (the guide cannot tell, and neither could the user); the
replay words gain `HLs` and `90 in 30`, and a past season in two-digit
form (`16/17`) is a replay, both done; shows that are not matches are
ticket 10 (sport categories). What is left here: the user's check and
the code review.

## The user's check (2026-12-08, third session)

Duplicates still showed. Causes found and fixed: superscript tags
(`ᴸᶦᵛᵉ`) in the key, a bracket after the home side emptying it, a dash
stuck to a word, sides in either order (`A @ B`, US `vs`), club tags
(`FC`, `FK`). The key sorts its sides now; migration 36 keys the stored
fixtures again. Rows on a migrated copy: about 960 to 910 and 1,300 to 1,180.
Left: one team spelled two ways, about 10 and 27 rows. The rule that
would catch them (one team at a time) costs 7 to 12 % more import or
the page budget (`docs/perf/sports-hub.md`); the user dropped it and
asked for research on an outside fixtures source (ticket 11).

## The user's check (2026-12-08, fourth session)

Ticket 11 decided to stay with the guide: no outside fixtures source.
The user accepts the import cost (about 17 % over the pre-fixture
figure, `docs/perf/sports-hub.md`): tick the budget box with that.

Reruns still show as `LIVE`. Two the user named were both in the
stored guide, live airing and reruns, but under keys spelled otherwise,
so each spelling's first airing was a row (names invented here):

- **Accents and fillers:** the live airing keyed `northwind atletico de
  coast v harbour city`, the rerun shown live `northwind atlético de
  coast v harbour city`, another `northwind atletico coast v ...`. The
  key does not fold accents, and `de` splits it.
- **Short forms:** the live airing `northwind united v eastmere`, its
  reruns under that key caught; reruns as `northwind utd v eastmere
  city` and `northwind v eastmere` each a row.

Decided with the user (2026-12-08), for every fixture, not per team:

1. **Fold accents in the key** (NFD, combining marks off, as
   `unicode-normalization` already does for search) and drop filler
   words such as `de`, beside the club tags. A migration keys the stored
   fixtures again (as 36 did). Tests: an accented and a plain spelling
   are one row; a rerun under the accented spelling is not a row.
2. **Then measure** with `--probe-runs` on both providers: rows and
   keys still split by one side spelled otherwise (short forms:
   `utd`/`united`, a dropped `city`), and the import time
   (`fixture_import_time`).
3. **Decide with the user** on the one-team-at-a-time rule (dropped in
   the third session for 7 to 12 % more import) with those numbers. No
   alias table.

Left after that: the user's check on both providers, and a
`code-review` of the new diff.

## Accents and fillers (2026-12-08, fifth session)

Step 1 done: `fixture::teams` folds accents (NFD, marks off, `ø` `ß` `æ`
and the like spelled in ASCII) and drops filler words (`de`, `del`,
`da`, `do`, `the`, `of`, `and`, ...) unless a side is left empty.
Migration 37 keys the stored fixtures again. Tests: the key, the
migration, and a hub test (accented and plain one row, a rerun under
the other spelling no row).

Step 2, on a migrated copy (SPEC 6.1, `docs/perf/sports-hub.md`): 3 and
4 matches joined; import +0.5 %. `--probe-runs` now counts pairs of
rows under 2 h apart still split, by keys. Sharing one side exactly:
the other a word more 19 and 10, a short form 14 and 27, neither 130
and 110. Sharing no side but both first words: 42 and 81. So the one
team at a time rule as measured in the third session would merge about
130 and 110 pairs of other matches (a club's other sport or side) to
catch about 33 and 37 pairs; it needs the other side close too. Rows in
a likely duplicate pair: about 75 and 130, about 40 and 65 rows too many.

Step 3, decided with the user (2026-12-08): no team rule. About 40 and
65 duplicate rows stay. Left: the user's check on both
providers, and a `code-review` of the diff since `4ba1984`.

The `code-review` of this diff (2026-12-08): fixed the title kept as
the key when a side is empty (now folded too), fillers dropped before
club tags, the probe counting pairs once by keys, and the numbers above
and in SPEC 6.1. Left: the accent fold written out three times
(`config::slug`, `probe/fixtures_list`, `fixture::unaccented`) and the
key as a `home v away` string.

The user's check (2026-12-08, after the fold): passed. The row's name
(`@`, dates, times, channel tags in it) goes to ticket 12.
