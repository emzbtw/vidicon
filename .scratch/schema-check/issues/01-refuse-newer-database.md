# 01: Refuse a database newer than the build

Status: open. Blocked by: none.

## Goal

A build that finds a database migrated past its own migrations refuses
to open it and says why, rather than reading and writing it with the
columns it knows.

## Context

Found 2026-12-13. The launcher ran the installed v0.4.0 (October, 31
migrations as of its tag, no sports hub) on the database the dev build
had migrated to 39. `store::migrate` skips migrations from
`user_version` on, so a newer version runs none and goes on. v0.4.0's
guide import wrote both providers' programmes without the fixture
columns (migrations 32 to 39), so the dev build's hub showed `No
fixtures in the guide` until a manual refresh re-imported the guide.
Nothing failed and nothing was logged.

The current code has the same gap: `migrate` never compares
`user_version` with `MIGRATIONS.len()`. This ticket only protects builds
from here on; v0.4.0 stays as it is.

## Scope

- `store::open`: after reading `user_version` in `migrate`, a version
  above `MIGRATIONS.len()` is an error naming both numbers
  (`the database is from a newer Vidicon (schema 41, this build knows
  39)`), before any write. The writer and the UI's reader both go
  through `open`, so the app stops at start-up.
- `open_reader` (probes, the search index) is left alone: it only
  reads, and is opened after `open`.
- Decide at the start, with the user: where the error shows. Today
  `ui::run` returns it and `main` prints it to stderr, which a launcher
  hides, so the window never opens and nothing says why. Recommended:
  the start-up error screen the onboarding milestone uses for a bad
  credentials file, if it can show before the database opens;
  otherwise stderr only, and a note in the README.
- SPEC 5 (or wherever migrations are described): the rule and the
  message.

## Tests

- A database with `user_version` one above `MIGRATIONS.len()`: `open`
  fails with both numbers, and the database is unchanged (no
  `journal_mode` or migration write that matters; compare
  `user_version` and the tables after).
- A database at `MIGRATIONS.len()` and one at 0 open as before.

## Acceptance

- [ ] Tests above pass; `cargo test` and `cargo clippy` clean.
- [ ] Checked by hand: a copy of a database with `user_version` raised
  by one, opened by the dev build, shows the error and exits.
- [ ] `code-review` of the ticket's diff (since the commit the ticket
  starts from, this file as spec); findings fixed.

## Out of scope

- Opening an older build's database read-only or in a degraded mode.
- Any change to v0.4.0 or the installed package: updating the system
  package is the user's.
