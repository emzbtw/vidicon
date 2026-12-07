# 03: Mark fixtures on import

Status: done. Blocked by: 01 (done).

## Goal

The import marks each fixture as it writes programmes, so the hub
reads only those rows, never a `LIKE` over the whole guide.

## Context

`docs/milestones/sports-hub.md`, "Settled" and "Carried into the hub
tickets". SPEC 6.1, "Fixtures in the guide" (the numbers). SPEC 5
(data model), 7.1 (import). `src/import.rs` (`parse_xmltv`),
`src/store.rs` (`NewProgramme`, the programme table and its writes).
`src/probe/fixtures.rs` has the patterns and the folding the probe
used.

## Scope

- **Detection, by title only:** ` v `, ` vs `, ` vs. `, ` @ `, on the
  lowercased title with spaces collapsed. A title that matches only by
  ` @ ` before a digit is not a fixture.
- **Row key:** the title normalised as the probe did, `vs` and `vs.`
  folded to `v`, with the start: one row per fixture across channels.
  The bracketed tag and the clock time stay in the title shown.
- **Competition:** the prefix before the first `:` or `|`, when there
  is one before the pattern, trimmed; else none.
- **Storage:** a flag on `programme` with a partial index, or a small
  table keyed to the programme, whichever keeps the import's write
  time and the hub's read simplest; say which and why in SPEC 5. A
  migration, as earlier schema changes.
- Every guide source of the provider: its own guide, its playlist's
  feeds and external EPG sources, in their usual order and overrides.
- **Budget:** a new `docs/perf/sports-hub.md`: the import's extra time
  on the generated large XMLTV file (SPEC 11), and reading the window's
  rows (live and 48 h) at about 40k rows, as `docs/perf/v1.md`
  measures. Proposed: under 5 % added to the import, a page of rows in
  under 16 ms.

## Tests

- Detection: each pattern alone, folding, the ` @ ` time case, a
  prefix with `:` and with `|`, a title with no pattern, unusual
  spacing and case. Invented names only.
- Import: a feed with fixtures on two channels writes them marked, and
  a re-import of a changed feed drops the gone ones and marks the new
  ones.
- Migration from the last schema.

## Acceptance

- [x] Tests above pass; `cargo test` and `cargo clippy` clean.
- [x] Budget measured and recorded in `docs/perf/sports-hub.md`.
  The import adds 7.6 to 10 %, over the proposed 5 %; the user
  accepted under 10 % on 2026-12-07. A page reads in about 0.8 ms.
- [x] `code-review` of the ticket's diff; findings fixed.
- [x] Focused `security-audit` (guidance mode) of the diff, as it
  parses titles from untrusted feeds; findings fixed.

## Out of scope

The screen (04), categories, sub-titles, grouping by sport.
