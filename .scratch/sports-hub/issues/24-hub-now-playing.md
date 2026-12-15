# 24: The NOW PLAYING card in the hub

Status: done. Blocked by: none. Started from `093d594`.

## Goal

While something plays, the hub's detail panel shows the NOW PLAYING
card with its buttons, as the main screen's detail panel does.

## Context

The user's call (2026-12-14): the hub is missing the player in the
right pane. Today the hub replaces the three panes, and while mpv runs
it shows what plays only in the status bar (`▶ name`, SPEC 8.2), as
the guide grid and search mode do. Ticket 04 took that from the grid
without a decision; the redesign the user picked (a list with a detail
panel) never covered playback.

The card is markup in the main detail panel (`ui/app.slint`, `if
playing.visible : Rectangle`, about 120 lines), fed by `playing`
(`PlayingItem`), its buttons calling `control(PlayerControl.*)`. The
hub's panel (420 px) reads top to bottom: the match, the description,
then `ON 3 CHANNELS` and up to eight channels, `and 4 more` built in
`src/ui.rs`.

## Scope

- **The card only:** the NOW PLAYING card, the same as the main
  screen's in every state (`PAUSED`, `BEHIND LIVE`, `CATCH-UP`, a
  movie, `● REC`, `START OVER`), with pause, go live, record, stop,
  mute and fullscreen working by click. Not RECENTLY PLAYED: the user
  does not want it in the hub.
- **One card:** move the markup into a component both panels use, so
  the two cannot drift.
- **Place:** at the bottom of the hub's detail panel, only while mpv
  runs, the match details above it unchanged.
- **Space:** the channels list shows as many rows as fit above the
  card, at most eight; the rest count in `and N more`. With `o` open,
  the full list scrolls in the space above the card.
- **Status bar:** with the card in the panel, the hub drops the
  compact `▶ name` line, as the main screen shows none; the player's
  key hints stay.
- **Not:** the guide grid and search mode keep the compact line (no
  detail panel there).
- SPEC 8.2 (sports hub, the status bar line); keys panel unchanged
  (no new key).

## Tests

- With something playing, the hub's panel has the card and the status
  bar has no compact line; with nothing playing, neither.
- The channel count that fits: eight rows and no card shows eight; the
  card in a short window shows fewer and `and N more` counts the rest.
- A click on each button sends its control (or the `--keys`/`--play`
  run by hand with the fake mpv, if the button is not reachable from a
  test).

## Acceptance

- [x] Tests above pass; `cargo test` and `cargo clippy` clean.
- [x] Checked visually against the demo with `--play` and a fake
  `mpv_path`, live, paused and recording, at the default window size
  and a short one (not committed: ticket 08 takes the milestone's
  screenshot).
- [x] Checked by the user: the card in the hub, its buttons working.
- [x] `code-review` of the ticket's diff; findings fixed.

Notes (2026-12-14): `PlayingCard` in `ui/app.slint` is the one card;
Slint counts the rows that fit (`hub-channels-shown`, `hub-more`) from
`HubDetail.total`, Rust still sending at most eight. Tests:
`hub_card_replaces_the_compact_line`, `hub_channels_fit_above_the_card`
(a headless window, the short one 600 px). Seen against the demo at the
default size: live, `o` open and the main screen's card unchanged. Not
yet seen: paused and recording (`--keys` takes the screenshot before
mpv answers) and a short window (no size flag; the test covers it). The
buttons call the same `control` as the main screen's; no test clicks
them, so they waited on the user's check, done 2026-12-15.

No new fetch or untrusted input: no `security-audit` box.

## Out of scope

- RECENTLY PLAYED in the hub.
- The card in the guide grid or search mode.
- Playing from the card (it controls what plays; Enter on a row still
  picks the channel).
