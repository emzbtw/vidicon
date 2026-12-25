# 08: Screenshot, docs and milestone review

Status: done (2026-12-25). Blocked by: 05 (done), 06 (done), 07 (done), 09 (done), 10 (done), 12 (done), 13 (done), 14 (done), 15 (done), 16 (done), 17 (done), 18 (done), 19 (done), 21 (done), 22 (done), 23 (done), 24 (done), 25 (done), 26 (done), 27 (done), 28 (done), 29 (done). Started from `ad1724d`.

## Goal

Close the milestone: the hub shown, documented and reviewed whole.

## Scope

- `docs/screenshots/sports-hub.png` against the demo provider
  (`tools/demo/`), never the real one; shown in README beside the
  guide grid.
- SPEC 2 lists the sports hub; the website's features
  (`site/src/components/Features.astro`) gain it.
- The user uses the hub on both providers for a match day; anything
  found becomes a fix here or a ticket.

## Acceptance

- [x] Screenshot taken and committed: the hub with the demo
  competitions followed, the first live match selected (keys in
  `tools/demo/README.md`; retaken in ticket 25 without the Tab hint).
- [x] Checked by the user on both providers (2026-12-25).
- [x] `code-review` of the ticket's diff; findings fixed: glossary
  terms in SPEC 2, the status line's order, the demo recipe's place.
- [x] `code-review` of the whole milestone since 0c634a1 (the commit
  that planned it); findings fixed:
  - In the schedule-first hub, an ended airing (kept since ticket 21)
    ranked as live, so it could be the best channel ahead of one still
    airing the match. Now ranked last, with a test.
  - An earlier airing on a hidden channel still hid a row (left in
    ticket 10). The lookup now skips hidden channels, with a test;
    SPEC 8.2 says so. The stress case's count and last page are
    unchanged (148 and 143 ms).
  - `fixture.rs` had its own copy of `days_from_civil`, and the
    fixtures-list probe its own `utc`, which dropped seconds. Both now
    use the shared ones. `match_sessions` looks up a sport's words once.
  - CONTEXT.md: the hub's order, marks not applying to the
    schedule-first hub, sections, and a **Session** entry.

  Left on purpose: four unrelated private `fold` functions; the probes'
  own sport word lists; `if self.listed` picking between the two query
  families in `ui.rs` (two modes, a trait would be speculative); the
  guide-first queries staying in `store.rs`; the stress-size miss
  recorded under ticket 07.

## Found in the user's check

- 2026-12-15: after unfollowing everything, the follow picker opened
  once and never again (ticket 18's dismissal in `app_state`), leaving
  an empty hub. The user's call: offer it on every `b` while nothing
  is followed. The dismissal is gone (migration 44, test
  `migration_44_forgets_the_follow_picker`); SPEC 8.2 and 8.3 updated.
- 2026-12-25: a listed match on the hub with one provider was missing
  with the other. Team names with numbers in them (ticket 27) and
  titles with ` at ` or a dash (ticket 28).
- 2026-12-25, after tickets 25 to 29: `cargo test`, `cargo clippy` and
  the site build pass; the hub against the demo provider still looks as
  the screenshot does. `cargo fmt --check`, which the release workflow
  runs, failed in 8 places in `epg_sources.rs`, `import.rs` and `ui.rs`:
  formatted, no other change.
