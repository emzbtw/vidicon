# CONTEXT

Glossary for Vidicon, an IPTV player. Terms only; decisions go in `docs/adr/`.

## Terms

- **Provider**: an IPTV service the user has an account with, or a playlist they read channels from. A provider speaks the Xtream Codes API or is an M3U provider.
- **Xtream Codes API**: the HTTP API (`player_api.php`, credentials as query params) a provider exposes for listing and streaming content. One of two source types, and the only one with an account, catch-up and VOD.
- **M3U provider**: a provider read from an M3U playlist, by URL or local path, instead of the Xtream Codes API. Its entries are all live channels; it has no account, catch-up or VOD.
- **Turn**: one provider's use of the single database writer for one stage of its refresh (channels, EPG, a guide source, movies or series). Providers take turns, first come, first served.
- **Channel**: a live stream offered by a provider. v1 content is live channels only (no VOD, series or catch-up).
- **EPG**: the electronic programme guide: what is airing on each channel and when.
- **Favourite**: a channel the user has marked for quick access.
- **Player**: the single long-running external mpv process the app drives over mpv's JSON IPC socket. The app never renders video itself.
- **Behind live**: how far the Player's picture trails the live broadcast, which is the time spent paused since the stream last loaded. **Going live** reloads the stream to end it.
- **Category rule**: a pattern that picks which of a provider's categories the library shows. A category shows if its name contains any rule's pattern; with no rules, every category shows. Rules, not a list of categories, so ones the provider adds later follow them.
- **Override**: one category's own shown or hidden setting, which wins over the category rules either way.
- **Channel rule**: a pattern that hides channels by name, for providers that file channels by format rather than region. It hides a channel whose name contains the pattern at the start of a word, wherever its category shows. None by default.
- **Kept tag**: a region code, such as `uk`, whose channels stay when the provider tags channel names by region (`UK: x`, `FR| y`). With any kept, a channel whose name starts with a region tag shows only if one of the tag's codes is kept; channels without a tag always show. None by default.
- **Alternate**: another of the provider's channels carrying the same broadcast under a different region or quality tag (`4K: x`, `US: x HD`), to play when one listing stops working. The app shows them as "other listings" and never switches by itself.
- **Archive**: a provider's store of a channel's recent broadcasts, kept a number of days (often 3). Only some channels have one.
- **Movie**: a single film a provider offers to play on demand (Xtream calls it VOD). Not live: it plays from its start, or from where it was stopped.
- **Series**: a show a provider offers on demand, in seasons of episodes. An **episode** plays like a movie.
- **Kind**: whether a category or title is live, a movie or a series. The library shows one kind's categories at a time.
- **Resume position**: how far into a movie or episode playback got when it stopped, kept so it can continue there. Near the end it counts as watched.
- **Continue watching**: the movies part way through and each series' next episode, latest first.
- **Download**: a movie or episode saved to disk to play later, unlike a recording, which captures live TV as it airs.
- **Catch-up**: playing a programme that has already aired, or the one airing now from its start, from the channel's archive. Not live, so going live returns to the live stream.
- **Fixture**: a scheduled match or event, found as a programme in the guide (`A v B`). One fixture can air on several channels.
- **Sports hub**: the screen listing followed competitions' listed events that air and are live or start in the next 48 h, one row per event in sections per sport, live ones first (latest kick-off first), then the rest in start order, where choosing one plays it.
- **Event channel**: a channel that shows one event at a time and fills its guide with the coming fixture in every slot until it is played. Its back-to-back slots of one fixture are a **run**.
- **Kick-off**: when a fixture's match starts. For an event channel's run it comes from the title's date and time, not the slots.
- **Airing**: one showing of a match on one channel: a run with its kick-off, a run's last slot, or a single programme. A match can have several, at one time or later.
- **Rerun**: an airing of a match that starts after an earlier airing of it ended. The sports hub lists the earliest airing only.
- **Replay**: a programme about a match rather than the match being played: a recording shown again, highlights, a preview, or a match from a past season. It is not a fixture.
- **Followed competition**: a competition the user follows in Settings › Sports or the hub's follow picker (a league, cup or tour), named by a schedule source and its id. The sports hub lists their matches only.
- **Schedule source**: an outside list of the real matches of followed competitions (ESPN's scoreboards), told only a competition and dates. Not a provider.
- **Listed event**: a match a schedule source lists, with its start and each side's names. A guide airing is its match when a side is named exactly, the other looks like the event's other team (or a title names that team) and is no other listed event's, and it starts from 2 h before to 30 min after the listed start; a title with `at`, a dash, `x` or `/` between the teams needs both sides named. A later one is a rerun or a **delayed showing** (the match shown later, before its live airing ends), not the match. Its row in the hub ends its sport's length after the listed start.
- **Session**: a darts or snooker playing session, a listed event the guide itself gives for a followed sport no schedule source covers: its live programmes of that sport whose times overlap, with no teams.
- **Best channel**: of the shown channels airing a match, the one the sports hub plays: one airing it live, else the next to start; at one start a favourite first, then the provider's order.
- **Palette**: the set of colours the app draws with, one for each role (background, text, accent, warnings and so on).
- **Theme**: a named palette the user picks: the default, Noctalia's (taken from Noctalia's scheme or wallpaper), a built-in theme or a user theme. Not "colour scheme", which is Noctalia's word for its own.
- **Built-in theme**: a theme that ships with the app, the dark variant of a published palette such as Nord or Gruvbox.
- **User theme**: a theme the user writes as a file in the themes folder. One with a built-in theme's name replaces that built-in.
