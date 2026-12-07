# 01: Measure fixtures in the guide

Status: done. Blocked by: none.

## Goal

Know how fixtures look in the guide feeds before deciding how the
import detects and marks them.

## Context

`docs/milestones/sports-hub.md`, section "Open, decided after ticket
01". SPEC 6.1 (the provider's XMLTV) and the EPG sources and M3U
subsections. `src/probe.rs`, `src/probe/epg.rs` (`--probe-epg`, the
same shape for a feed), `src/import.rs`.

## Scope

- `--probe-fixtures [url-or-path]`: streams an XMLTV feed (gzip, xz or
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
- No secrets in its input or output:
  - With no argument, it reads the active M3U provider's header feeds
    from the stored playlist and names them `feed 1`, `feed 2`, so
    the URL (often holding the account's username and password) never
    goes on the command line or into a transcript.
  - `ETag` and `Last-Modified` reported as present or absent, never
    their values.
  - Every error goes through `xtream::redact`, so a failed fetch never
    prints the URL with its credentials.
- Run against the demo feed, then by the user against the M3U
  provider's playlist feed, with no argument.
- Findings in SPEC 6 (a fixtures note beside the EPG sources one),
  rounded, naming no host.
- AGENTS.md devtools note for the flag.

## Acceptance

- [x] Run by the user against the M3U provider's feed; numbers recorded.
- [x] A test that a failed fetch's message holds no URL credentials.
- [x] Ticket 02's schedule chosen from the polling numbers.
- [x] Every "Open" entry in the milestone settled, or carried into the
  hub tickets with the numbers behind it.
- [x] The hub's tickets written in `.scratch/sports-hub/`.
- [x] `code-review` of the ticket's diff; findings fixed.
- [x] Focused `security-audit` (guidance mode) of the diff, as it
  fetches a URL; findings fixed.

## Out of scope

Storing anything.

## Outcome

Numbers in SPEC 6.1, "Fixtures in the guide". Ticket 02 checks the
feed every 30 min on its `ETag`. Detection, sub-titles and grouping are
settled in the milestone; event channels and the storage are carried
into tickets 07 and 03. Hub tickets 03 to 08 written.
