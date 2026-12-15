# Adding sports and competitions

The sports hub lists only followed competitions (SPEC 8.2, sports hub
ticket 25). This page covers each kind of addition. Probes are
`devtools` only and print counts, never names (AGENTS.md).

## A competition a schedule source lists

ESPN lists most leagues and cups by an id such as `soccer/ned.1` or
`hockey/nhl` (SPEC 6.5).

- **Followed once, by one user:** add `espn:<id>` to `follow` in
  `config.toml` (SPEC 4.2). Settings › Sports shows it under its id with
  a switch, and the follow picker in its `Other` box. `Espn::sport`
  gets its sport from the id's first segment where `SEGMENTS` in
  `src/schedule/espn.rs` has it (football, American football,
  basketball, ice hockey, baseball), and its badge from ESPN's
  abbreviation. Another sport needs a catalogue entry.
- **Offered in the follow picker:** add a line to `CATALOGUE` in
  `src/schedule/espn.rs` and raise the array's length:
  `football(id, short, name, kind)` for football, its `kind` one of
  `LEAGUES`, `EUROPE`, `CUPS` and `INTERNATIONALS` (the picker's
  headings in Football's box, ticket 26), or `c(id, short, name, sport)`
  for another sport, which has no kinds. `short` is the hub's badge, 5
  letters at most. `sport` is the picker's box and the hub's section
  heading, so use a name an existing entry already uses (`"Football"`,
  `"Ice Hockey"`); a name of two words capitalises both, and so does a
  competition's (`"College Football"`).
- A sport new to the hub also needs its match length in
  `SPORT_LENGTHS` (`src/store/listed.rs`). Without one a row ends 2 h
  after the listed start.

Check: on a match day, follow it and run `vidicon --probe-listed`. It
counts airings against the listed start, sides named and title shapes.
Many airings with one side named, or starting well before the listed
start, mean the guide spells the teams in a way the matching does not
handle.

## A sport the guide names but no source lists

Darts and snooker (ticket 17) have no schedule source. The `guide`
source (`src/schedule/guide.rs`) builds sessions from the guide's own
programmes: live programmes whose title has the sport's words, joined
where their times overlap.

1. Measure first with `vidicon --probe-followed <list.json>`: it counts
   the guide's programmes of each sport in its `SESSION_SPORTS`
   (`src/probe/followed.rs`) by words, title shape and start hour, and
   against the list's sessions where it has any (format in AGENTS.md).
   Add the sport's words there first. Ticket 20 (F1) starts from this.
2. Make sure `fixture::SPORTS` (`src/fixture.rs`) has the sport and
   words that find its programmes and no others.
3. Add `c(sport, short, name, Sport)` to the guide's `CATALOGUE`. The id
   is the sport's `fixture::SPORTS` name. Its rows then count as
   sessions (`plays_sessions`).

Then run `vidicon --probe-fixtures` on a provider or feed to see how its
titles look.

## A new schedule source

A source is a module behind `schedule::Source` (`src/schedule.rs`):
`name`, `label`, `catalogue`, `requests` for a competition and days, and
`parse` for one response. Use `src/schedule/espn.rs` as the model; ticket
20 plans Jolpica-F1 the same way. Register it in `SOURCES`.

- It may be told only a competition and dates. No provider, channel or
  guide data leaves (SPEC 6.5).
- Its requests go through the fetch loop in `schedule.rs`, which paces
  them with `xtream::Gate` and `SPEC_LIMITS`.
  Check the source's own terms and rate limits and write them in SPEC
  6.5 and `research/`.
- It fetches over the network and parses untrusted JSON, so its ticket
  gets a focused `security-audit` of its diff (guidance mode).

## An icon

1. Add `ui/icons/sport-<name>.svg`, from Material Symbols as the others
   are.
2. Add it to `SportTile`'s `icons` in `ui/app.slint` and the sport's
   `fixture::SPORTS` name to `SPORT_ICONS` in `src/ui.rs`, at the same
   place in both lists. Raise `SPORT_ICONS`' length.
3. The sport needs a row in `fixture::SPORTS`. A section heading's icon
   comes from its sport name lowercased, so the catalogue's `sport` must
   match the `SPORTS` name once lowercased (`"Ice Hockey"` and `"ice
   hockey"`). The follow picker's box takes the same icon.
