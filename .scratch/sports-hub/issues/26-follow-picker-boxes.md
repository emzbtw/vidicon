# 26: The follow picker in boxes per sport

Status: done. Blocked by: none.

## Goal

Following a dozen competitions takes no scrolling: the follow picker
shows every competition at once, as chips in a box per sport, and
Settings › Sports lists only what is followed.

## Context

The user's report (2026-12-15, during ticket 08): following several
sports and competitions means a lot of scrolling. The picker (ticket
18) is a 560 by 520 px card of two-line rows: 34 competitions under 7
sport headings, about 9 rows in view. Settings › Sports (ticket 16) is
the same 34 as a list of switches, each with its sport, source and
fetch status in the note.

Picked by the user from a mockup (variant C1, then two changes:
a gap between all chips, sport and competition names capitalised).
The mockup is a throwaway HTML page with the app's palette and real
catalogue, `prototypes/follow-picker/` in
`refs/archive/prototype/follow-picker` (local only: `git show` or `git
worktree add` it, open `index.html`, ← and → switch variants; C1 is the
pick, `C1.png` its screenshot before the two changes).

Settled with the user:

- **C1:** a wide card. Football in one box across the top, its
  competitions in four kinds, two by two: Leagues, Europe, Cups,
  Internationals. The other sports below in boxes of the same size,
  three a row (American Football, Basketball, Ice Hockey; Baseball,
  Darts, Snooker). Each box: the sport's icon (the hub's, ticket 13),
  its name, `1 of 2 followed` once any is, the source on the right
  (`ESPN`, `Guide`). Each competition a chip; a followed one ticked and
  tinted in the accent; the selected one outlined. `4 followed` by
  `Done`.
- **Gaps:** 8 px between chips across and down.
- **Capitalised:** sport names with two words capitalise both
  (`American Football`, `Ice Hockey`), and so do competitions'
  (`College Football`, `College Basketball`). Everywhere a sport name
  shows, the hub's section headings included, so the hub and the
  picker agree.
- **Settings › Sports:** lists only the followed competitions, each row
  as now (switch, the sport, source and fetch status in the note), and
  a `Follow competitions…` button that opens the picker over Settings.

## Scope

- **Kinds:** a kind on each catalogue entry (`Competition`), football's
  four as above; other sports' entries have none and show no kind
  headings. The demo source's football entries get kinds too. Entries
  added by hand in `config.toml` (no catalogue) go in an `Other` box
  after the rest, named as Settings names them now.
- **Layout:** Slint's `FlexboxLayout` with `flex-wrap` for the chips
  (as the category editor's rules row). The card as wide as fits (about
  1180 px), centred; if the window is too short for every box, the card
  scrolls, but at the default size all of C1 fits.
- **Keys:** arrows and `h`/`j`/`k`/`l` move to the nearest chip in that
  direction, across boxes (down from Football's last row goes into the
  box below it, by position); `g`/`G` first and last; Enter or a click
  follows or unfollows; Esc, `q` or `Done` closes it. The hint and the
  keys panel say so.
- **Settings › Sports:** followed rows only, in `follow` order. A row
  switched off stays until Settings is left, so a slip can be switched
  back. The button opens the same picker; following there adds a row.
  With nothing followed, the section shows the button and a line
  saying the hub lists only followed competitions.
- **Names:** `American Football`, `Ice Hockey` in the catalogues
  (`schedule/espn.rs` `CATALOGUE` and `SEGMENTS`), the demo source,
  `SPORT_LENGTHS` (`store/listed.rs`), tests and docs that spell them.
  `followed.sport` is rewritten by every fetch pass, so no migration;
  check that a hub opened before the first pass still finds its icon
  and length (the icon lowercases; the length matches exactly).
- SPEC 4.2 (Settings › Sports), 8.2 (follow picker, sports hub
  headings), 8.3 and 8.4; `docs/adding-sports.md` (a catalogue entry's
  kind, capitalised sport names); `tools/demo/README.md` if its
  screenshot keys change.

## Tests

- The picker's boxes: Football first with its four kinds, the other
  sports in catalogue order, an entry by hand in `Other`.
- Moving: right from a row's last chip goes to the next row's first;
  down from Football's bottom row lands in the box below by position;
  up from a top-row small box lands in Football.
- Settings › Sports lists followed entries only; one switched off stays
  until Settings closes.
- A `followed` row stored as `Ice hockey` (before a fetch pass) still
  gets the hub's icon and its 2 h 45 min length, or the pass that
  rewrites it runs before the hub reads.

## Acceptance

- [x] Tests above pass; `cargo test` and `cargo clippy` clean.
- [x] Checked visually against the demo: the picker over the hub and
  over Settings, the default window size and a short one.
- [x] `docs/screenshots/`: a new `follow-picker.png` (demo provider),
  and `settings.png` if it shows Sports (it shows General: unchanged).
- [x] Checked by the user.
- [x] `code-review` of the ticket's diff; findings fixed.

No new fetch or untrusted input: no `security-audit` box.
