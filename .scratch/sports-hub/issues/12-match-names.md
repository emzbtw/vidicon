# 12: Match names in the hub

Status: done. Blocked by: 09 (done).

## Goal

A hub row and the detail panel name the match minimally: `team v team`,
`player v player`, `country v country`. Dates, times, channel tags,
labels and `@` are left out.

## Context

The user's check of ticket 09 (2026-12-08): the names are all over the
place. A row shows the guide's title less its competition prefix
(`ui::hub_match`), which strips only a kick-off stamp, `(Live)` and a
trailing `19:45`, and keeps `@` as the separator. The ticket 09 key
(`fixture::teams`) already finds the two sides, less the competition,
stamps, dates, times, labels, brackets, superscript tags and ranks, but
lowercased, folded and sorted.

Decided with the user (2026-12-08):

- **Order: the title's.** The guide does not say which sport a title
  is, so a US `A vs B` (away first) cannot be told from a European
  `A v B` (home first). The sides keep the title's order; `A @ B` shows
  as `A v B`.
- **Separator:** always `v`.
- **The row keeps** the competition and the best channel with `+N` in
  its second line, as now.
- **Hub only:** the hub's rows and detail panel. The guide, search and
  recordings keep the provider's title.

## Scope

- The sides as the title spells them (case kept, not folded), from the
  same rules as `fixture::teams` (one place for both, not a second copy
  of the rules), in the title's order, joined by ` v `. Club tags and
  filler words stay in the name: they are only left out of the key.
- When `teams` finds no sides (a side left empty), the title as now.
- An all-capitals title: title case (settled with the user 2026-12-08,
  rules in SPEC 8.2); the competition stays as given. Was: to settle with the
  user while building, with a screenshot of both.
- Computed when the row is shown (about 15 rows on screen), or stored
  by the import beside `fixture` if that is cheaper for paging; the
  page budget (`docs/perf/sports-hub.md`) decides.
- The filter (ticket 06) still matches on the provider's title as well,
  so a search for a word left out of the name still finds the row.
- SPEC 8.2 (the hub's row and panel).

## Tests

- `Coastal League | Northwind @ Juniper Dec 8 7:30 PM ET` shows
  `Northwind v Juniper`.
- `(Event 1) | Coastal: Northwind vs. Juniper (2026-12-08 19:45:00)`,
  `Northwind v Juniper (HD)`, `Northwind v Juniper ᴸᶦᵛᵉ`, `#5 Northwind v
  #12 Juniper`: `Northwind v Juniper`.
- `Juniper vs Northwind` keeps its order: `Juniper v Northwind`.
- A title with an empty side: the title, as now.
- The detail panel's teams and separator match the row.

## Acceptance

- [x] Tests above pass; `cargo test` and `cargo clippy` clean.
- [x] Hub page budget met in `docs/perf/sports-hub.md`.
- [x] Screenshot against `tools/demo/` checked by the user.
- [x] Checked on both providers by the user.
- [x] `code-review` of the ticket's diff; findings fixed.
