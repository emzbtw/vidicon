# 01: Measure fixtures in the guide

Status: open. Blocked by: none.

## Goal

Know how fixtures look in the guide feeds before deciding how the
import detects and marks them.

## Context

`docs/milestones/sports-hub.md`, section "Open, decided after ticket
01". SPEC 6.1 (the provider's XMLTV) and the EPG sources and M3U
subsections. `src/probe.rs`, `src/probe/epg.rs` (`--probe-epg`, the
same shape for a feed), `src/import.rs`.

## Scope

- `--probe-fixtures <url-or-path>`: streams an XMLTV feed (gzip, xz or
  plain) and prints counts only, no URLs, hosts, team, competition or
  channel names:
  - programmes, and how many look like fixtures by title pattern:
    ` v `, ` vs `, ` vs. `, ` @ `, each counted alone;
  - the same patterns in `<sub-title>` and in `<desc>`, and how many
    fixtures appear there but not in the title;
  - title shapes: with a prefix before a `:` or `|` (a competition?),
    with a time in the title, with a trailing tag such as `(Live)`;
  - `<category>`: how many programmes carry one, how many distinct
    values, the share of fixture-like titles with a sport-like value
    (`sport`, `football`, `soccer` and the like, counted, not printed);
  - duplicates: fixtures with the same normalised title and start on
    more than one channel, and how many match only once `v` and `vs`
    are treated alike;
  - fixtures per day ahead, and typical programme length.
- When the feed changes: the feed updates about every 4 h, but not at
  fixed times. Record whether it sends `ETag`, `Last-Modified` and a
  `<tv date>` attribute. Then poll it every 30 min for about 9 h with
  conditional requests (a full GET when it sends no validators): at
  which clock times it changed, the gaps between changes, how far
  `Last-Modified` and `<tv date>` sit from the change seen, and how
  many fixtures each change added, dropped or retimed. A `--poll`
  option or a separate flag, whichever is simpler; it runs in the
  background and prints one line per poll.
- Run against the demo feed, then by the user against the M3U
  provider's playlist feed.
- Findings in SPEC 6 (a fixtures note beside the EPG sources one),
  rounded, naming no host.
- AGENTS.md devtools note for the flag.

## Acceptance

- [ ] Run by the user against the M3U provider's feed; numbers recorded.
- [ ] Ticket 02's schedule chosen from the polling numbers.
- [ ] Every "Open" entry in the milestone settled, or carried into the
  hub tickets with the numbers behind it.
- [ ] The hub's tickets written in `.scratch/sports-hub/`.
- [ ] `code-review` of the ticket's diff; findings fixed.
- [ ] Focused `security-audit` (guidance mode) of the diff, as it
  fetches a URL; findings fixed.

## Out of scope

Storing anything.
