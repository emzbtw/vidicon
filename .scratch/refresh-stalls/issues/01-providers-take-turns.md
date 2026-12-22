# 01: Providers take turns to import

Status: done. Blocked by: none.

## Goal

With two or more providers, a refresh that has to wait for another
provider's import says so, and never fails because of the wait.

## Context

Found 2026-12-22 by reading the code, then reproduced against the fake
server. Every provider has its own `Refresher` and `Client`, and all
start at launch, so two stale providers refresh at once. They share one
`Writer`, a `std::sync::Mutex` around one connection. Each import takes
it before the first byte arrives and keeps it until the body ends
(`import::channels`, `vod`, `epg`, `read_playlist`,
`epg_sources::fetch`). Two things follow:

- **Silence.** `try_pass` starts with `sync_sources`, which locks the
  writer before the first `Update::Stages`. While another provider
  imports, `r` opens a panel with nothing new in it.
- **Failure.** A provider already past that point sends its request,
  then its import waits for the writer. The 8 chunks in flight and the
  socket buffers fill and the download stops, while the client's 300 s
  request timeout runs on. An import on the other provider that outlasts
  it fails this one, with `request failed: error decoding response
  body`, which does not mention a timeout. Nothing retries it before the
  next 15 min check.

`sync_sources`, `last_refreshes` and others also lock that mutex from
async code, so each waiting provider blocks a runtime thread.

Two tests in `src/refresh.rs` reproduce these, `#[ignore]`d so the suite
stays green:

- `waiting_for_another_provider_is_reported`
- `another_providers_import_does_not_time_out_a_download` (a 4 s timeout
  through the test-only `Client::with_timeout`; the same refresh passes
  on its own, and beside the other import with a 40 s timeout)

Run them with `cargo test another_provider -- --ignored`.

## Scope

- One turn shared by every `Refresher` (an async, first come first
  served lock, e.g. `tokio::sync::Mutex<()>`), made in `Starter`. A
  refresher takes it before a stage's first request and gives it up when
  the stage's import ends. Each guide source's fetch is a turn too.
- The refresher's own short reads and writes on the writer
  (`sync_sources`, `last_refreshes`, `last_vod_refreshes`,
  `playlist_changed`, `match_listed`) must not wait on another
  provider's import from async code: run them inside a turn.
- A backoff is waited out before taking the turn. `Client::get_as`
  sleeps until `next_at`, up to 30 min, and must not hold up the other
  providers.
- While waiting, the status bar and the refresh panel say
  `Waiting for <provider>…`, naming the one whose turn it is.
- SPEC 6.2, 7.2 and 8.2: the rule and the words.
- Decided with the user at the start, 2026-12-22: a turn per stage, not
  per refresh. Per refresh is simpler, but a provider's
  channels would wait for the other's movies and series, about 70 MB
  each.

## Tests

- The two tests above, with `#[ignore]` removed.
- Two stale providers refreshing together: both finish, and their list
  downloads never overlap.
- One of the two an M3U provider, with a guide feed.
- A provider backing off after a 429 does not delay the other.
- A provider removed in Settings during its turn gives the turn up.

## Acceptance

- [x] Tests above pass; `cargo test` and `cargo clippy` clean.
- [x] Checked by hand with two providers on the fake provider in
  `tools/demo/`: `r` on the second during the first's import shows
  `Waiting for <provider>…`, then finishes.
- [x] `code-review` of the ticket's diff (since the commit the ticket
  starts from, this file as spec); findings fixed.
- [x] `security-audit` (guidance mode) of the diff, as it changes when
  provider requests are sent; findings fixed.
- [x] The user's own two providers refresh without a stall. The first
  try, 2026-12-22, stalled: the schedule task (sports hub) blocked the
  thread polling the network on the writer an import held, so the
  download stopped until switching provider woke another. Fixed in
  `src/schedule.rs` (`locked`), reproduced by
  `an_answer_during_an_import_does_not_stall_it`; tried again
  the same day on a new database, no stall.

## Out of scope

Found at the same time, not planned yet:

- No timeout for a server that stops sending: only the 300 s total,
  which a slow 70 MB list can also hit.
- `r` during a backoff shows `Checking account…` with no countdown.
- A refresh that fails without a 429 or 5xx is not retried before the
  next 15 min check, and then only the stages that are stale.
- Saves (favourites, history) still wait for the running import.
- Two entries for the same service (Xtream and M3U) stay separate, with
  a 2 s request gap each.
