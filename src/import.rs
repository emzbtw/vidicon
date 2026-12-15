//! Streams provider responses into the store (SPEC 7.1; ADR 0003).
//!
//! No list (`get_live_streams`, `get_vod_streams`, `get_series`) nor
//! `xmltv.php` is ever held whole: the HTTP
//! body flows through a bounded channel into a blocking task that parses one
//! element at a time and inserts it, all inside one transaction. Any failure
//! (network, truncated or invalid body, database) rolls back and leaves the
//! previous data untouched.

use crate::config::Provider;
use crate::m3u;
use crate::store::{self, Kind, NewChannel, NewMovie, NewProgramme, NewSeries};
use crate::xtream::{Chunk, Client, Movie, Series, Stream};
use bytes::{Buf, Bytes};
use flate2::bufread::MultiGzDecoder;
use lzma_rust2::XzReader;
use quick_xml::events::Event;
use rusqlite::Connection;
use serde::de::{DeserializeOwned, DeserializeSeed, Deserializer, SeqAccess, Visitor};
use std::fmt;
use std::io::{self, BufRead, BufReader, Read};
use std::marker::PhantomData;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};
use tokio::sync::mpsc;

/// Chunks buffered between the download and the parser. Bounds memory.
const CHUNKS_IN_FLIGHT: usize = 8;

/// The worker runtime's single writer connection.
pub type Writer = Arc<Mutex<Connection>>;

/// Imports categories and channels. `ext` is the stream extension from the
/// account check, which the caller runs once per refresh (SPEC 6.2).
pub async fn channels(
    client: &Client,
    writer: &Writer,
    provider: &Provider,
    ext: &'static str,
) -> Result<usize, String> {
    let categories: Vec<(String, String)> = client
        .live_categories()
        .await?
        .into_iter()
        .filter_map(|c| Some((c.category_id?, c.category_name)))
        .collect();

    let (tx, rx) = mpsc::channel(CHUNKS_IN_FLIGHT);
    let job = {
        let (writer, id, name) = (writer.clone(), provider.id.clone(), provider.name.clone());
        tokio::task::spawn_blocking(move || {
            let mut conn = writer.lock().unwrap_or_else(|e| e.into_inner());
            let n = write_channels(
                &mut conn,
                (&id, &name),
                &categories,
                ChunkReader::new(rx),
                ext,
                unix_now(),
            )?;
            log::info!("{} categories, {n} channels imported", categories.len());
            Ok::<_, String>(n)
        })
    };
    let fetched = client.live_streams(tx).await;
    let stored = job.await.map_err(|e| format!("import task failed: {e}"))?;
    // A network error explains a parse error, so it wins.
    fetched?;
    stored
}

/// Imports an M3U provider's playlist (M3U ticket 02), fetched through its
/// client, or read from its path when the file changed since the last
/// read (`force` reads it anyway). Returns the channels imported and the
/// entries skipped for having no URL, or `None` for a path unchanged.
pub async fn playlist(
    client: &Client,
    writer: &Writer,
    provider: &Provider,
    force: bool,
) -> Result<Option<(usize, usize)>, String> {
    let t = std::time::Instant::now();
    let label = provider.playlist_label();
    let path = provider.playlist_path();
    let mtime = if let Some(path) = path {
        let mtime = file_mtime(path).map_err(|e| format!("{}: {label}: {e}", provider.name))?;
        let stored = {
            let conn = writer.lock().unwrap_or_else(|e| e.into_inner());
            store::playlist_mtime(&conn, &provider.id)
                .map_err(|e| format!("reading provider: {e}"))?
        };
        if !force && stored == Some(mtime) {
            return Ok(None);
        }
        Some(mtime)
    } else {
        None
    };
    let (writer, id, name) = (writer.clone(), provider.id.clone(), provider.name.clone());
    let (fetched, stored) = read_playlist(client, {
        let label = label.clone();
        move |body| {
            let body = body.map_err(|e| format!("{name}: {label}: {e}"))?;
            let mut conn = writer.lock().unwrap_or_else(|e| e.into_inner());
            write_playlist(&mut conn, (&id, &name), body, mtime, unix_now())
        }
    })
    .await;
    let stored = stored.map_err(|e| format!("import task failed: {e}"))?;
    // A network error explains a parse error, so it wins.
    fetched?;
    let (n, skipped) = stored?;
    log::info!(
        "{label}: {n} channels imported, {skipped} entries skipped, {} ms from the request",
        t.elapsed().as_millis()
    );
    Ok(Some((n, skipped)))
}

/// What the providers form's check of an M3U playlist found (M3U ticket
/// 06).
#[derive(Debug, PartialEq)]
pub enum PlaylistCheck {
    /// A channel list with this many channels.
    Channels(usize),
    /// Read, but refused as an import refuses it: why.
    Rejected(String),
    /// Not fetched or not opened: why, starting with the provider's name.
    Unreachable(String),
}

/// The providers form's check (M3U ticket 06): the playlist fetched once
/// through `client`, or read from its path, and counted without storing
/// anything, so a refused one saves nothing.
pub async fn check_playlist(client: &Client) -> PlaylistCheck {
    let provider = client.provider();
    let (name, label) = (provider.name.clone(), provider.playlist_label());
    let (fetched, read) = read_playlist(client, move |body| {
        let body = body.map_err(|e| PlaylistCheck::Unreachable(format!("{name}: {label}: {e}")))?;
        let mut n = 0;
        m3u::read(body, |_| {
            n += 1;
            Ok::<_, std::convert::Infallible>(())
        })
        .map_err(|e| match e {
            m3u::ReadError::Body(e) => PlaylistCheck::Rejected(e),
            m3u::ReadError::Each(never) => match never {},
        })?;
        Ok(n)
    })
    .await;
    // A network error explains a parse error, so it wins.
    if let Err(e) = fetched {
        return PlaylistCheck::Unreachable(e);
    }
    match read {
        Ok(Ok(0)) => PlaylistCheck::Rejected("the playlist has no channels".into()),
        Ok(Ok(n)) => PlaylistCheck::Channels(n),
        Ok(Err(check)) => check,
        Err(e) => PlaylistCheck::Unreachable(format!("check task failed: {e}")),
    }
}

/// Runs `read` on a blocking thread over an M3U provider's playlist: its
/// file opened, or its body as `client` fetches it. Returns the fetch's
/// result, `Ok` for a file, and what `read` returned.
async fn read_playlist<T: Send + 'static>(
    client: &Client,
    read: impl FnOnce(io::Result<Box<dyn Read>>) -> T + Send + 'static,
) -> (Result<(), String>, Result<T, tokio::task::JoinError>) {
    let path = client.provider().playlist_path().map(Path::to_owned);
    let fetch = path.is_none();
    let (tx, rx) = mpsc::channel(CHUNKS_IN_FLIGHT);
    let job = tokio::task::spawn_blocking(move || {
        read(match path {
            Some(path) => std::fs::File::open(path).map(|f| Box::new(f) as Box<dyn Read>),
            None => Ok(Box::new(ChunkReader::new(rx))),
        })
    });
    let fetched = if fetch {
        client.playlist(tx).await.map(drop)
    } else {
        Ok(())
    };
    (fetched, job.await)
}

/// Whether an M3U provider's playlist path changed since it was last
/// read: `None` for a URL, which goes by age. A file that cannot be read
/// counts as changed, so the import says why.
pub fn playlist_changed(writer: &Writer, provider: &Provider) -> Option<bool> {
    let path = provider.playlist_path()?;
    let conn = writer.lock().unwrap_or_else(|e| e.into_inner());
    let stored = store::playlist_mtime(&conn, &provider.id).ok().flatten();
    Some(file_mtime(path).ok().is_none_or(|m| stored != Some(m)))
}

/// A file's modification time in ns.
fn file_mtime(path: &Path) -> io::Result<i64> {
    let modified = std::fs::metadata(path)?.modified()?;
    Ok(modified
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos() as i64))
}

/// Imports the provider's movies and their categories (VOD ticket 02).
pub async fn movies(
    client: &Client,
    writer: &Writer,
    provider: &Provider,
) -> Result<usize, String> {
    vod(client, writer, provider, Kind::Movie).await
}

/// Imports the provider's series and their categories (VOD ticket 02).
pub async fn series(
    client: &Client,
    writer: &Writer,
    provider: &Provider,
) -> Result<usize, String> {
    vod(client, writer, provider, Kind::Series).await
}

async fn vod(
    client: &Client,
    writer: &Writer,
    provider: &Provider,
    kind: Kind,
) -> Result<usize, String> {
    let (categories, list) = match kind {
        Kind::Movie => ("get_vod_categories", "get_vod_streams"),
        _ => ("get_series_categories", "get_series"),
    };
    let categories: Vec<(String, String)> = client
        .categories(categories)
        .await?
        .into_iter()
        .filter_map(|c| Some((c.category_id?, c.category_name)))
        .collect();

    let (tx, rx) = mpsc::channel(CHUNKS_IN_FLIGHT);
    let job = {
        let (writer, id, name) = (writer.clone(), provider.id.clone(), provider.name.clone());
        tokio::task::spawn_blocking(move || {
            let mut conn = writer.lock().unwrap_or_else(|e| e.into_inner());
            let body = ChunkReader::new(rx);
            let n = match kind {
                Kind::Movie => write_movies(&mut conn, (&id, &name), &categories, body, unix_now()),
                _ => write_series(&mut conn, (&id, &name), &categories, body, unix_now()),
            }?;
            log::info!(
                "{} {} categories, {n} titles imported",
                categories.len(),
                kind.as_str()
            );
            Ok::<_, String>(n)
        })
    };
    let fetched = client.list(list, tx).await;
    let stored = job.await.map_err(|e| format!("import task failed: {e}"))?;
    fetched?;
    stored
}

/// Imports the provider's XMLTV, its times moved by `shift` seconds. Run
/// after [`channels`] (SPEC 7.2), which records the provider row this
/// stamps.
pub async fn epg(
    client: &Client,
    writer: &Writer,
    provider: &Provider,
    shift: i64,
) -> Result<usize, String> {
    let (tx, rx) = mpsc::channel(CHUNKS_IN_FLIGHT);
    let job = {
        let (writer, id) = (writer.clone(), provider.id.clone());
        tokio::task::spawn_blocking(move || {
            let mut conn = writer.lock().unwrap_or_else(|e| e.into_inner());
            write_epg(&mut conn, &id, ChunkReader::new(rx), shift, unix_now())
        })
    };
    let fetched = client.xmltv(tx).await;
    let stored = job.await.map_err(|e| format!("import task failed: {e}"))?;
    fetched?;
    stored
}

/// Programmes that ended more than this long ago are not kept, on a
/// channel without an archive. One with an archive keeps its days.
pub(crate) const EPG_KEEP_PAST: i64 = 3600;
/// Programmes starting more than this far ahead are not kept.
pub(crate) const EPG_KEEP_AHEAD: i64 = 3 * 86_400;

/// Replaces a provider's programmes with those in `body`, an XMLTV document,
/// gzipped, xz or plain, in one transaction, their times moved by `shift`
/// seconds. Only programmes overlapping `now - 1 h .. now + 3 days` are
/// kept, or from further back on a guide id with an archive: as many days
/// back as its longest archive. Returns how many were.
pub fn write_epg(
    conn: &mut Connection,
    provider_id: &str,
    body: impl Read,
    shift: i64,
    now: i64,
) -> Result<usize, String> {
    let db = |e: rusqlite::Error| format!("saving EPG: {e}");
    let tx = conn.transaction().map_err(db)?;
    store::begin_epg_import(&tx, provider_id, now).map_err(db)?;
    // Channels refresh first (SPEC 7.2), so their archives are current.
    let archives = store::archive_days_by_guide(&tx, provider_id).map_err(db)?;

    let xml = unpacked(body).map_err(|e| format!("EPG download interrupted: {e}"))?;
    let until = now + EPG_KEEP_AHEAD;
    let (mut kept, mut outside) = (0, 0);
    let skipped = parse_xmltv(xml, |p| {
        let p = &p.shifted(shift);
        let past = archives
            .get(p.epg_channel_id)
            .map_or(EPG_KEEP_PAST, |days| days * 86_400);
        if p.stop <= now - past || p.start >= until {
            outside += 1;
            return Ok(());
        }
        kept += 1;
        store::insert_programme(&tx, provider_id, p).map_err(db)
    })?;
    log::info!("{kept} programmes imported, {outside} outside the window, {skipped} unusable");
    store::finish_epg_import(&tx, provider_id, now).map_err(db)?;
    tx.commit().map_err(db)?;
    Ok(kept)
}

/// `body`, gunzipped or unxzed if it starts as gzip or xz does (M3U
/// ticket 05). xz's checks fail a cut-off body; `</tv>` is still what
/// says a feed is whole.
pub(crate) fn unpacked<'a>(mut body: impl Read + 'a) -> io::Result<Box<dyn BufRead + 'a>> {
    // xz's magic is 6 bytes, which a first chunk may not hold.
    let mut head = [0; 6];
    let n = Filled(&mut body).read(&mut head)?;
    let head = head[..n].to_vec();
    let gzip = head.starts_with(&[0x1f, 0x8b]);
    let xz = head.starts_with(b"\xfd7zXZ\0");
    let body = BufReader::with_capacity(64 * 1024, Read::chain(io::Cursor::new(head), body));
    Ok(if gzip {
        Box::new(BufReader::with_capacity(
            64 * 1024,
            MultiGzDecoder::new(body),
        ))
    } else if xz {
        Box::new(BufReader::with_capacity(
            64 * 1024,
            XzReader::new(Filled(body), true),
        ))
    } else {
        Box::new(body)
    })
}

/// A reader whose reads fill the buffer unless the body ends. lzma-rust2
/// 0.23's `XzReader` reads a block's padding with one `read`, so a chunk
/// ending inside the padding failed a whole feed.
struct Filled<R>(R);

impl<R: Read> Read for Filled<R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let mut n = 0;
        while n < buf.len() {
            match self.0.read(&mut buf[n..]) {
                Ok(0) => break,
                Ok(k) => n += k,
                Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
                Err(e) => return Err(e),
            }
        }
        Ok(n)
    }
}

/// `data` xz-compressed, as a guide feed may be.
#[cfg(test)]
pub(crate) fn xz(data: &[u8]) -> Vec<u8> {
    use lzma_rust2::{XzOptions, XzWriter};
    use std::io::Write;
    let mut w = XzWriter::new(Vec::new(), XzOptions::with_preset(1)).unwrap();
    w.write_all(data).unwrap();
    w.finish().unwrap()
}

impl NewProgramme<'_> {
    /// The same programme `shift` seconds later.
    fn shifted(&self, shift: i64) -> Self {
        Self {
            start: self.start + shift,
            stop: self.stop + shift,
            ..*self
        }
    }
}

/// Which child of `<programme>` or `<channel>` text currently belongs to.
#[derive(PartialEq)]
enum Field {
    Other,
    Title,
    Desc,
    Name,
}

/// A `<channel>` of an XMLTV document: its id, display names and icon.
#[derive(Clone, Debug, Default)]
pub struct FeedChannel {
    pub id: String,
    pub names: Vec<String>,
    pub icon: Option<String>,
}

/// What [`parse_xmltv_items`] hands over.
pub enum Item<'a> {
    Channel(&'a FeedChannel),
    Programme(&'a NewProgramme<'a>),
}

/// Pull-parses XMLTV, calling `each` per `<programme>` with a start, stop,
/// channel and title. Returns how many programmes lacked one of those.
/// Only the current programme is held in memory.
pub(crate) fn parse_xmltv(
    src: impl BufRead,
    mut each: impl FnMut(&NewProgramme) -> Result<(), String>,
) -> Result<usize, String> {
    parse_xmltv_items(src, |item| match item {
        Item::Programme(p) => each(p),
        Item::Channel(_) => Ok(()),
    })
}

/// As [`parse_xmltv`], also calling `each` per `<channel>` with an id.
pub(crate) fn parse_xmltv_items(
    src: impl BufRead,
    mut each: impl FnMut(Item) -> Result<(), String>,
) -> Result<usize, String> {
    let mut reader = quick_xml::Reader::from_reader(src);
    let mut buf = Vec::new();
    let (mut channel, mut title, mut desc) = (String::new(), String::new(), String::new());
    let (mut start, mut stop) = (None, None);
    let mut in_programme = false;
    let mut feed_channel: Option<FeedChannel> = None;
    let mut name = String::new();
    // Only the first `<title>` and `<desc>` count; others are translations.
    let (mut has_title, mut has_desc) = (false, false);
    let mut field = Field::Other;
    let mut complete = false;
    let mut skipped = 0;
    loop {
        let event = reader.read_event_into(&mut buf).map_err(|e| match e {
            quick_xml::Error::Io(e) => format!("EPG download interrupted: {e}"),
            // Position only: the message can quote the body.
            _ => format!("invalid XMLTV at byte {}", reader.error_position()),
        })?;
        match event {
            Event::Start(e) => match e.name().as_ref() {
                "programme" => {
                    in_programme = true;
                    (has_title, has_desc) = (false, false);
                    title.clear();
                    desc.clear();
                    channel.clear();
                    (start, stop) = (None, None);
                    for a in e.attributes().flatten() {
                        let Ok(v) = a.normalized_value(quick_xml::XmlVersion::Implicit1_0) else {
                            continue;
                        };
                        match a.key.as_ref() {
                            "channel" => channel.push_str(&v),
                            "start" => start = xmltv_time(&v),
                            "stop" => stop = xmltv_time(&v),
                            _ => {}
                        }
                    }
                }
                "title" if in_programme && !has_title => field = Field::Title,
                "desc" if in_programme && !has_desc => field = Field::Desc,
                "channel" => {
                    feed_channel = Some(FeedChannel {
                        id: attribute(&e, "id").unwrap_or_default(),
                        ..FeedChannel::default()
                    });
                }
                "display-name" if feed_channel.is_some() => {
                    field = Field::Name;
                    name.clear();
                }
                "icon" => icon(&mut feed_channel, &e),
                _ => {}
            },
            // A `<programme/>` without children has no title.
            Event::Empty(e) if e.name().as_ref() == "programme" => skipped += 1,
            Event::Empty(e) if e.name().as_ref() == "icon" => icon(&mut feed_channel, &e),
            Event::Text(t) => push_text(
                &mut field,
                [&mut title, &mut desc, &mut name],
                &t.xml10_content(),
            ),
            Event::CData(t) => push_text(
                &mut field,
                [&mut title, &mut desc, &mut name],
                &t.xml10_content(),
            ),
            Event::GeneralRef(r) => {
                let resolved = match r.resolve_char_ref() {
                    Ok(Some(c)) => Some(c.encode_utf8(&mut [0; 4]).to_string()),
                    _ => quick_xml::escape::resolve_predefined_entity(&r).map(str::to_string),
                };
                if let Some(s) = resolved {
                    push_text(&mut field, [&mut title, &mut desc, &mut name], &s);
                }
            }
            Event::End(e) => match e.name().as_ref() {
                "title" if field == Field::Title => {
                    has_title = true;
                    field = Field::Other;
                }
                "desc" if field == Field::Desc => {
                    has_desc = true;
                    field = Field::Other;
                }
                "display-name" if field == Field::Name => {
                    field = Field::Other;
                    let name = name.trim();
                    if let Some(c) = &mut feed_channel
                        && !name.is_empty()
                    {
                        c.names.push(name.to_owned());
                    }
                }
                "channel" => {
                    if let Some(c) = feed_channel.take().filter(|c| !c.id.is_empty()) {
                        each(Item::Channel(&c))?;
                    }
                }
                "programme" => {
                    in_programme = false;
                    let title = title.trim();
                    match (start, stop) {
                        (Some(start), Some(stop))
                            if stop > start && !channel.is_empty() && !title.is_empty() =>
                        {
                            let desc = desc.trim();
                            each(Item::Programme(&NewProgramme {
                                epg_channel_id: &channel,
                                start,
                                stop,
                                title,
                                description: (!desc.is_empty()).then_some(desc),
                            }))?;
                        }
                        _ => skipped += 1,
                    }
                }
                "tv" => complete = true,
                _ => {}
            },
            Event::Eof => break,
            _ => {}
        }
        buf.clear();
    }
    // A cut download can still end on a tag boundary.
    if !complete {
        return Err("EPG download incomplete: no closing </tv>".into());
    }
    Ok(skipped)
}

fn push_text(field: &mut Field, [title, desc, name]: [&mut String; 3], text: &str) {
    match field {
        Field::Title => title.push_str(text),
        Field::Desc => desc.push_str(text),
        Field::Name => name.push_str(text),
        Field::Other => {}
    }
}

/// An attribute's value, if the element has it.
fn attribute(e: &quick_xml::events::BytesStart, key: &str) -> Option<String> {
    e.attributes()
        .flatten()
        .find(|a| a.key.as_ref() == key)
        .and_then(|a| {
            a.normalized_value(quick_xml::XmlVersion::Implicit1_0)
                .ok()
                .map(|v| v.into_owned())
        })
}

/// A channel's first `<icon src>`.
fn icon(channel: &mut Option<FeedChannel>, e: &quick_xml::events::BytesStart) {
    if let Some(c) = channel.as_mut().filter(|c| c.icon.is_none()) {
        c.icon = attribute(e, "src");
    }
}

/// XMLTV time: `YYYYMMDDhhmm[ss] [+-hhmm]`, UTC when the offset is missing.
/// Returns Unix seconds.
pub(crate) fn xmltv_time(s: &str) -> Option<i64> {
    let s = s.trim();
    let split = s.find(|c: char| !c.is_ascii_digit()).unwrap_or(s.len());
    let (digits, zone) = (&s[..split], s[split..].trim());
    if digits.len() != 12 && digits.len() != 14 {
        return None;
    }
    let n = |r: std::ops::Range<usize>| digits[r].parse::<i64>().ok();
    let (year, month, day) = (n(0..4)?, n(4..6)?, n(6..8)?);
    let (hour, minute) = (n(8..10)?, n(10..12)?);
    let second = if digits.len() == 14 { n(12..14)? } else { 0 };
    if !(1..=12).contains(&month)
        || !(1..=31).contains(&day)
        || hour > 23
        || minute > 59
        || second > 60
    {
        return None;
    }
    let offset = match zone.as_bytes() {
        [] | b"Z" | b"UTC" | b"GMT" => 0,
        [sign @ (b'+' | b'-'), rest @ ..]
            if rest.len() == 4 && rest.iter().all(u8::is_ascii_digit) =>
        {
            let hhmm: i64 = zone[1..].parse().ok()?;
            let secs = (hhmm / 100) * 3600 + (hhmm % 100) * 60;
            if *sign == b'-' { -secs } else { secs }
        }
        _ => return None,
    };
    Some(days_from_civil(year, month, day) * 86_400 + hour * 3600 + minute * 60 + second - offset)
}

/// Days since 1970-01-01 of a proleptic Gregorian date (Howard Hinnant's algorithm).
pub(crate) fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * (m + if m > 2 { -3 } else { 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

pub fn unix_now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64)
}

/// Replaces a provider's categories and channels with `streams`, a
/// `get_live_streams` JSON body, in one transaction.
pub fn write_channels(
    conn: &mut Connection,
    (provider_id, provider_name): (&str, &str),
    categories: &[(String, String)],
    streams: impl Read,
    extension: &str,
    now: i64,
) -> Result<usize, String> {
    let db = |e: rusqlite::Error| format!("saving channels: {e}");
    let tx = conn.transaction().map_err(db)?;
    store::begin_channel_import(
        &tx,
        provider_id,
        provider_name,
        categories
            .iter()
            .map(|(id, name)| (id.as_str(), name.as_str())),
    )
    .map_err(db)?;

    let count = each_element(streams, ("get_live_streams", "channel"), |s: Stream| {
        let Some(stream_id) = s.stream_id else {
            return Ok(false);
        };
        let row = NewChannel {
            stream_id,
            num: s.num,
            name: &s.name,
            category_id: s.category_id.as_deref(),
            epg_channel_id: s.epg_channel_id.as_deref(),
            icon_url: s.stream_icon.as_deref(),
            extension,
            archive_days: s.archive_days(),
            url: None,
            tvg_name: None,
            headers: None,
        };
        store::insert_channel(&tx, provider_id, &row).map(|()| true)
    })
    .map_err(|e| e.into_message(db))?;
    store::finish_channel_import(&tx, provider_id, now).map_err(db)?;
    tx.commit().map_err(db)?;
    Ok(count)
}

/// Replaces a provider's categories and channels with `body`, an M3U
/// playlist (M3U ticket 02), in one transaction: each entry a live
/// channel, its group its category ("Uncategorised" for none), its number
/// `tvg-chno` else its place in the file. `mtime` is stored for a path,
/// and the header's guide feeds (M3U ticket 05).
/// A body that is not a channel list, or has no entries, keeps the old
/// channels. Returns the channels imported and the entries skipped.
pub fn write_playlist(
    conn: &mut Connection,
    (provider_id, provider_name): (&str, &str),
    body: impl Read,
    mtime: Option<i64>,
    now: i64,
) -> Result<(usize, usize), String> {
    let db = |e: rusqlite::Error| format!("saving channels: {e}");
    let tx = conn.transaction().map_err(db)?;
    store::begin_playlist_import(&tx, provider_id, provider_name).map_err(db)?;
    let mut ord = 0;
    let summary = m3u::read(body, |e: m3u::Entry| {
        let url = e.url.as_str();
        let key = e
            .tvg_id
            .as_deref()
            .or(e.tvg_name.as_deref())
            .unwrap_or(&e.title);
        let name = [Some(e.title.as_str()), e.tvg_name.as_deref()]
            .into_iter()
            .flatten()
            .find(|n| !n.is_empty())
            .unwrap_or_else(|| m3u::last_segment(url));
        let row = NewChannel {
            stream_id: 0,
            num: Some(e.chno.unwrap_or(ord + 1)),
            name,
            category_id: Some(e.group.as_deref().unwrap_or(UNCATEGORISED)),
            epg_channel_id: e.tvg_id.as_deref(),
            icon_url: e.logo.as_deref(),
            extension: "",
            archive_days: 0,
            url: Some(url),
            tvg_name: e.tvg_name.as_deref(),
            headers: Some(&e.headers),
        };
        let hashes = (
            stable_hash(&[key.as_bytes()]),
            stable_hash(&[url.as_bytes()]),
        );
        store::insert_playlist_channel(&tx, provider_id, ord, hashes, &row)?;
        ord += 1;
        Ok(())
    })
    .map_err(|e| match e {
        m3u::ReadError::Each(e) => db(e),
        m3u::ReadError::Body(e) => e,
    })?;
    if ord == 0 {
        return Err("the playlist has no channels; keeping the stored ones".into());
    }
    let lost = store::finish_playlist_ids(&tx, provider_id, playlist_id).map_err(db)?;
    store::finish_channel_import(&tx, provider_id, now).map_err(db)?;
    store::set_playlist_mtime(&tx, provider_id, mtime).map_err(db)?;
    store::set_playlist_guides(&tx, provider_id, &summary.guides).map_err(db)?;
    tx.commit().map_err(db)?;
    Ok((ord as usize - lost, summary.skipped))
}

/// The category of a playlist entry with no group.
const UNCATEGORISED: &str = "Uncategorised";

/// An M3U channel's `stream_id` (SPEC 6.4) from the hashes of its key
/// (`tvg-id`, else `tvg-name`, else the title) and URL: the key's alone
/// for the first entry with that key, so a channel keeps its id when a
/// backup is added after it; for a later one, with the URL's and `occ`,
/// its place among the entries that share both, from 0.
fn playlist_id(key: i64, url: i64, first: bool, occ: i64) -> i64 {
    let id = if first {
        key
    } else {
        stable_hash(&[&key.to_le_bytes(), &url.to_le_bytes(), &occ.to_le_bytes()])
    };
    id & i64::MAX
}

/// 64-bit FNV-1a over `parts`, each ended by a 0xff byte (never in UTF-8):
/// the same in every build, unlike std's hasher, as ids are stored.
fn stable_hash(parts: &[&[u8]]) -> i64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in parts.iter().flat_map(|p| p.iter().chain(&[0xff])) {
        h ^= u64::from(*byte);
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    h as i64
}

/// Replaces a provider's movie categories and movies with `body`, a
/// `get_vod_streams` JSON body, in one transaction.
pub fn write_movies(
    conn: &mut Connection,
    provider: (&str, &str),
    categories: &[(String, String)],
    body: impl Read,
    now: i64,
) -> Result<usize, String> {
    write_vod(conn, provider, Kind::Movie, categories, now, |tx, id| {
        each_element(body, ("get_vod_streams", "movie"), |m: Movie| {
            let Some(stream_id) = m.stream_id else {
                return Ok(false);
            };
            let row = NewMovie {
                stream_id,
                num: m.num,
                name: &m.name,
                category_id: m.category_id.as_deref(),
                rating: m.rating,
                poster_url: m.stream_icon.as_deref(),
                extension: m.container_extension.as_deref(),
                added: m.added,
            };
            store::insert_movie(tx, id, &row).map(|()| true)
        })
    })
}

/// Replaces a provider's series categories and series with `body`, a
/// `get_series` JSON body, in one transaction.
pub fn write_series(
    conn: &mut Connection,
    provider: (&str, &str),
    categories: &[(String, String)],
    body: impl Read,
    now: i64,
) -> Result<usize, String> {
    write_vod(conn, provider, Kind::Series, categories, now, |tx, id| {
        each_element(body, ("get_series", "series"), |s: Series| {
            let Some(series_id) = s.series_id else {
                return Ok(false);
            };
            let row = NewSeries {
                series_id,
                num: s.num,
                name: &s.name,
                category_id: s.category_id.as_deref(),
                year: s.year(),
                rating: s.rating,
                cover_url: s.cover.as_deref(),
                genre: s.genre.as_deref(),
                plot: s.plot.as_deref(),
                actors: s.cast.as_deref(),
                director: s.director.as_deref(),
                episode_run_time: s.episode_run_time,
                last_modified: s.last_modified,
            };
            store::insert_series(tx, id, &row).map(|()| true)
        })
    })
}

/// One movie or series import: `insert` streams the titles in between
/// replacing the kind's categories and finishing, all in one transaction.
fn write_vod(
    conn: &mut Connection,
    (provider_id, provider_name): (&str, &str),
    kind: Kind,
    categories: &[(String, String)],
    now: i64,
    insert: impl FnOnce(&Connection, &str) -> Result<usize, ListError>,
) -> Result<usize, String> {
    let what = if kind == Kind::Movie {
        "movies"
    } else {
        "series"
    };
    let db = |e: rusqlite::Error| format!("saving {what}: {e}");
    let tx = conn.transaction().map_err(db)?;
    let stored: bool = tx
        .query_row(
            &format!(
                "SELECT EXISTS (SELECT 1 FROM {} WHERE provider_id = ?1)",
                kind.as_str()
            ),
            [provider_id],
            |r| r.get(0),
        )
        .map_err(db)?;
    store::begin_import(
        &tx,
        provider_id,
        provider_name,
        kind,
        categories
            .iter()
            .map(|(id, name)| (id.as_str(), name.as_str())),
    )
    .map_err(db)?;
    let count = insert(&tx, provider_id).map_err(|e| e.into_message(db))?;
    // Providers send `[]` while their VOD is down: keep what we have
    // (the transaction rolls back on return).
    if count == 0 && stored {
        let noun = if kind == Kind::Movie {
            "movie"
        } else {
            "series"
        };
        return Err(format!(
            "provider sent an empty {noun} list; keeping the stored {what}"
        ));
    }
    store::finish_vod_import(&tx, provider_id, kind, now).map_err(db)?;
    tx.commit().map_err(db)?;
    Ok(count)
}

/// Why a list import stopped.
enum ListError {
    Db(rusqlite::Error),
    /// Already a message: no position quotes the body.
    Body(String),
}

impl ListError {
    fn into_message(self, db: impl Fn(rusqlite::Error) -> String) -> String {
        match self {
            ListError::Db(e) => db(e),
            ListError::Body(e) => e,
        }
    }
}

/// Parses `body`, a JSON list (`action`'s response, of `noun`s), calling
/// `each` on each element as it is parsed, so only the current one is in
/// memory. Returns how many `each` took.
fn each_element<T: DeserializeOwned>(
    body: impl Read,
    (action, noun): (&str, &str),
    each: impl FnMut(T) -> rusqlite::Result<bool>,
) -> Result<usize, ListError> {
    let mut inserter = Inserter {
        each,
        count: 0,
        db_error: None,
        item: PhantomData,
    };
    let mut de = serde_json::Deserializer::from_reader(BufReader::with_capacity(64 * 1024, body));
    let parsed = (&mut inserter).deserialize(&mut de).and_then(|()| de.end());
    if let Some(e) = inserter.db_error {
        return Err(ListError::Db(e));
    }
    if let Err(e) = parsed {
        // Position only: serde's message can quote values from the body.
        return Err(ListError::Body(if e.is_io() {
            format!("{noun} download interrupted: {e}")
        } else {
            format!(
                "invalid {action} response at line {} column {}",
                e.line(),
                e.column()
            )
        }));
    }
    Ok(inserter.count)
}

/// Sequence visitor: hands each element to `each` as it is parsed.
struct Inserter<T, F> {
    each: F,
    count: usize,
    db_error: Option<rusqlite::Error>,
    item: PhantomData<T>,
}

impl<'de, T: DeserializeOwned, F: FnMut(T) -> rusqlite::Result<bool>> DeserializeSeed<'de>
    for &mut Inserter<T, F>
{
    type Value = ();

    fn deserialize<D: Deserializer<'de>>(self, d: D) -> Result<(), D::Error> {
        d.deserialize_seq(self)
    }
}

impl<'de, T: DeserializeOwned, F: FnMut(T) -> rusqlite::Result<bool>> Visitor<'de>
    for &mut Inserter<T, F>
{
    type Value = ();

    fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str("a list")
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<(), A::Error> {
        while let Some(item) = seq.next_element::<T>()? {
            match (self.each)(item) {
                Ok(taken) => self.count += usize::from(taken),
                Err(e) => {
                    self.db_error = Some(e);
                    return Err(serde::de::Error::custom("database error"));
                }
            }
        }
        Ok(())
    }
}

/// Blocking `Read` over the download's chunk channel. The sender closing is
/// end of body; an `Err` chunk is a failed download.
pub struct ChunkReader {
    rx: mpsc::Receiver<Chunk>,
    current: Bytes,
}

impl ChunkReader {
    pub fn new(rx: mpsc::Receiver<Chunk>) -> Self {
        Self {
            rx,
            current: Bytes::new(),
        }
    }
}

impl Read for ChunkReader {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        while self.current.is_empty() {
            match self.rx.blocking_recv() {
                Some(Ok(chunk)) => self.current = chunk,
                Some(Err(e)) => return Err(io::Error::other(e)),
                None => return Ok(0),
            }
        }
        let n = buf.len().min(self.current.len());
        buf[..n].copy_from_slice(&self.current[..n]);
        self.current.advance(n);
        Ok(n)
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::fake_xtream::xmltv_stamp;
    use std::alloc::{GlobalAlloc, Layout, System};
    use std::cell::Cell;

    /// Tracks live heap bytes per thread, so a test can measure its own peak
    /// while other tests run in parallel.
    struct Counting;

    thread_local! {
        static LIVE: Cell<isize> = const { Cell::new(0) };
        static PEAK: Cell<isize> = const { Cell::new(0) };
    }

    fn track(delta: isize) {
        let _ = LIVE.try_with(|l| {
            let v = l.get() + delta;
            l.set(v);
            let _ = PEAK.try_with(|p| p.set(p.get().max(v)));
        });
    }

    unsafe impl GlobalAlloc for Counting {
        unsafe fn alloc(&self, l: Layout) -> *mut u8 {
            track(l.size() as isize);
            unsafe { System.alloc(l) }
        }
        unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
            track(-(l.size() as isize));
            unsafe { System.dealloc(p, l) }
        }
        unsafe fn realloc(&self, p: *mut u8, l: Layout, new: usize) -> *mut u8 {
            track(new as isize - l.size() as isize);
            unsafe { System.realloc(p, l, new) }
        }
    }

    #[global_allocator]
    static ALLOC: Counting = Counting;

    /// Peak heap bytes this thread allocated while running `f`, above where it started.
    fn peak_during<T>(f: impl FnOnce() -> T) -> (T, usize) {
        let base = LIVE.with(Cell::get);
        PEAK.with(|p| p.set(base));
        let out = f();
        (out, (PEAK.with(Cell::get) - base) as usize)
    }

    /// Generates a `get_live_streams` body on the fly, so the fixture itself
    /// never sits in memory. Mixes the field types real providers send.
    struct Fixture {
        next: usize,
        total: usize,
        buf: Vec<u8>,
        pos: usize,
    }

    impl Fixture {
        fn new(total: usize) -> Self {
            Self {
                next: 0,
                total,
                buf: b"[".to_vec(),
                pos: 0,
            }
        }
    }

    impl Read for Fixture {
        fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
            if self.pos == self.buf.len() {
                self.buf.clear();
                self.pos = 0;
                let i = self.next;
                if i > self.total {
                    return Ok(0);
                }
                self.next += 1;
                if i == self.total {
                    self.buf.extend_from_slice(b"]");
                } else {
                    let sep = if i == 0 { "" } else { "," };
                    let (num, epg) = if i.is_multiple_of(2) {
                        (format!("{}", i + 1), format!("\"ch{i}.uk\""))
                    } else {
                        (format!("\"{}\"", i + 1), "null".into())
                    };
                    self.buf.extend_from_slice(
                        format!(
                            r#"{sep}{{"num":{num},"name":"UK: Channel {i} ᴴᴰ","stream_type":"live","stream_id":{},"stream_icon":"http://img/{i}.png","epg_channel_id":{epg},"added":"1700000000","category_id":"{}","custom_sid":"","tv_archive":0,"direct_source":"","tv_archive_duration":0}}"#,
                            100_000 + i,
                            i % 40
                        )
                        .as_bytes(),
                    );
                }
            }
            let n = out.len().min(self.buf.len() - self.pos);
            out[..n].copy_from_slice(&self.buf[self.pos..self.pos + n]);
            self.pos += n;
            Ok(n)
        }
    }

    fn cats() -> Vec<(String, String)> {
        (0..40)
            .map(|i| (i.to_string(), format!("Category {i}")))
            .collect()
    }

    fn db() -> (tempfile::TempDir, Connection) {
        let dir = tempfile::tempdir().unwrap();
        let conn = store::open(&dir.path().join("v.db")).unwrap();
        (dir, conn)
    }

    fn count(conn: &Connection) -> i64 {
        conn.query_row(
            "SELECT count(*) FROM channel WHERE provider_id = 'p'",
            [],
            |r| r.get(0),
        )
        .unwrap()
    }

    fn last_refresh(conn: &Connection) -> Option<i64> {
        conn.query_row(
            "SELECT last_channels_refresh FROM provider WHERE id = 'p'",
            [],
            |r| r.get(0),
        )
        .unwrap()
    }

    fn import(conn: &mut Connection, body: impl Read) -> Result<usize, String> {
        write_channels(conn, ("p", "Provider"), &cats(), body, "ts", 1_700_000_000)
    }

    /// A `get_live_streams` body of `(stream_id, name)`s.
    fn streams(list: &[(i64, &str)]) -> String {
        let items: Vec<String> = list
            .iter()
            .map(|(id, name)| {
                format!(r#"{{"stream_id":{id},"num":{id},"name":"{name}","category_id":"1"}}"#)
            })
            .collect();
        format!("[{}]", items.join(","))
    }

    /// Favourites in order: `(stream_id, available)`, via the Favourites view.
    fn favourites(conn: &Connection) -> Vec<(i64, bool)> {
        store::channel_keys(conn, "p", store::View::Favourites)
            .unwrap()
            .into_iter()
            .map(|k| {
                let row = store::channel(conn, k, NOW).unwrap().unwrap();
                assert!(row.favourite);
                (row.stream_id, row.available)
            })
            .collect()
    }

    #[test]
    fn favourites_follow_a_changed_id_by_name() {
        let (_dir, mut conn) = db();
        let before = streams(&[
            (1, "UK: Harbour One HD"),
            (2, "UK: Kestrel"),
            (3, "UK: Juniper"),
            (4, "UK: Cobalt Films"),
        ]);
        import(&mut conn, before.as_bytes()).unwrap();
        for id in [1, 2, 3, 4] {
            assert!(store::toggle_favourite(&conn, "p", store::Kind::Live, id).unwrap());
        }

        // New ids for all four. Harbour One: one match (quality tag differs,
        // same name_norm). Kestrel: two matches. Juniper: none. Cobalt Films:
        // one match, but
        // under an id that is also changing.
        let after = streams(&[
            (11, "UK: Harbour One ᴴᴰ"),
            (12, "UK: Kestrel"),
            (13, "UK: Kestrel HD"),
            (14, "UK: Cobalt Films"),
        ]);
        import(&mut conn, after.as_bytes()).unwrap();
        assert_eq!(
            favourites(&conn),
            [(11, true), (2, false), (3, false), (14, true)],
            "order kept; ambiguous and missing ones kept but unavailable"
        );
        // Unavailable favourites keep their last display name.
        let keys = store::channel_keys(&conn, "p", store::View::Favourites).unwrap();
        assert!(keys[1] < 0);
        assert_eq!(
            store::channel(&conn, keys[1], NOW).unwrap().unwrap().name,
            "UK: Kestrel"
        );

        // Juniper comes back under a new id: re-pointed on the next import.
        let back = streams(&[
            (11, "UK: Harbour One ᴴᴰ"),
            (15, "UK: Juniper"),
            (14, "UK: Cobalt Films"),
        ]);
        import(&mut conn, back.as_bytes()).unwrap();
        assert_eq!(
            favourites(&conn),
            [(11, true), (2, false), (15, true), (14, true)]
        );
    }

    #[test]
    fn repointing_onto_an_existing_favourite_drops_the_duplicate() {
        let (_dir, mut conn) = db();
        import(
            &mut conn,
            streams(&[(1, "UK: Kestrel"), (2, "UK: Kestrel HD")]).as_bytes(),
        )
        .unwrap();
        store::toggle_favourite(&conn, "p", store::Kind::Live, 1).unwrap();
        store::toggle_favourite(&conn, "p", store::Kind::Live, 2).unwrap();
        // Both names now fold to one channel.
        import(&mut conn, streams(&[(2, "UK: Kestrel HD")]).as_bytes()).unwrap();
        assert_eq!(favourites(&conn), [(2, true)]);
    }

    #[test]
    fn favourite_order_persists_and_moves() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("v.db");
        {
            let mut conn = store::open(&path).unwrap();
            let body = streams(&[(1, "A"), (2, "B"), (3, "C")]);
            import(&mut conn, body.as_bytes()).unwrap();
            for id in [3, 1, 2] {
                store::toggle_favourite(&conn, "p", store::Kind::Live, id).unwrap();
            }
            assert!(store::move_favourite(&mut conn, "p", store::Kind::Live, 2, -1).unwrap());
            assert!(
                !store::move_favourite(&mut conn, "p", store::Kind::Live, 3, -1).unwrap(),
                "already first"
            );
            assert!(store::move_favourite(&mut conn, "p", store::Kind::Live, 3, 1).unwrap());
            assert!(
                !store::move_favourite(&mut conn, "p", store::Kind::Live, 1, 1).unwrap(),
                "already last"
            );
        }
        let mut conn = store::open(&path).unwrap();
        assert_eq!(favourites(&conn), [(2, true), (3, true), (1, true)]);
        // Toggling off and on again puts it at the end.
        assert!(!store::toggle_favourite(&conn, "p", store::Kind::Live, 2).unwrap());
        assert!(store::toggle_favourite(&conn, "p", store::Kind::Live, 2).unwrap());
        assert_eq!(favourites(&conn), [(3, true), (1, true), (2, true)]);
        // A re-import keeps the order.
        import(
            &mut conn,
            streams(&[(1, "A"), (2, "B"), (3, "C")]).as_bytes(),
        )
        .unwrap();
        assert_eq!(favourites(&conn), [(3, true), (1, true), (2, true)]);
        // Unknown channels cannot be added.
        assert!(!store::toggle_favourite(&conn, "p", store::Kind::Live, 99).unwrap());
    }

    #[test]
    fn imports_all_fields() {
        let (_dir, mut conn) = db();
        assert_eq!(import(&mut conn, Fixture::new(3)), Ok(3));
        let row: (i64, i64, String, String, Option<String>, String, String) = conn
            .query_row(
                "SELECT stream_id, num, name, name_norm, epg_channel_id, icon_url, extension FROM channel WHERE num = 2",
                [],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?)),
            )
            .unwrap();
        assert_eq!(
            row,
            (
                100_001,
                2,
                "UK: Channel 1 ᴴᴰ".into(),
                "uk: channel 1".into(),
                None,
                "http://img/1.png".into(),
                "ts".into()
            )
        );
        let cats: i64 = conn
            .query_row("SELECT count(*) FROM category", [], |r| r.get(0))
            .unwrap();
        assert_eq!(cats, 40);
        assert_eq!(last_refresh(&conn), Some(1_700_000_000));
        let fts: i64 = conn
            .query_row(
                "SELECT count(*) FROM channel_fts WHERE channel_fts MATCH 'channel'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(fts, 3);
    }

    #[test]
    fn reimport_replaces_previous_channels() {
        let (_dir, mut conn) = db();
        import(&mut conn, Fixture::new(10)).unwrap();
        import(&mut conn, Fixture::new(4)).unwrap();
        assert_eq!(count(&conn), 4);
        let fts: i64 = conn
            .query_row("SELECT count(*) FROM channel_fts", [], |r| r.get(0))
            .unwrap();
        assert_eq!(fts, 4);
    }

    #[test]
    fn bad_response_rolls_back() {
        let (_dir, mut conn) = db();
        import(&mut conn, Fixture::new(5)).unwrap();

        let mut full = Vec::new();
        Fixture::new(5_000).read_to_end(&mut full).unwrap();
        let truncated = &full[..full.len() / 2];
        let bodies: [&[u8]; 4] = [
            truncated,
            b"{\"user_info\":{\"auth\":0}}",
            b"[{\"stream_id\":1,}]",
            b"",
        ];
        for body in bodies {
            let err = import(&mut conn, body).unwrap_err();
            assert!(err.contains("invalid get_live_streams"), "{err}");
            assert_eq!(count(&conn), 5);
            assert_eq!(last_refresh(&conn), Some(1_700_000_000));
        }
    }

    #[test]
    fn failed_download_rolls_back() {
        let (_dir, mut conn) = db();
        import(&mut conn, Fixture::new(5)).unwrap();
        let (tx, rx) = mpsc::channel(4);
        tx.blocking_send(Ok(Bytes::from_static(
            b"[{\"stream_id\":1,\"name\":\"a\"},",
        )))
        .unwrap();
        tx.blocking_send(Err("connection reset".into())).unwrap();
        drop(tx);
        let err = import(&mut conn, ChunkReader::new(rx)).unwrap_err();
        assert!(
            err.contains("interrupted") && err.contains("connection reset"),
            "{err}"
        );
        assert_eq!(count(&conn), 5);
    }

    /// The UI's read connection keeps seeing the old channels mid-import, and
    /// the new ones after commit.
    #[test]
    fn reader_sees_snapshot_during_import() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("v.db");
        let mut writer = store::open(&path).unwrap();
        import(&mut writer, Fixture::new(5)).unwrap();
        let reader = store::open(&path).unwrap();

        let mut body = Vec::new();
        Fixture::new(2_000).read_to_end(&mut body).unwrap();
        let (tx, rx) = mpsc::channel(1);
        let job = std::thread::spawn(move || import(&mut writer, ChunkReader::new(rx)));
        let (first, rest) = body.split_at(body.len() / 2);
        tx.blocking_send(Ok(Bytes::copy_from_slice(first))).unwrap();
        // With capacity 1, this returns once the writer has taken the first
        // half, i.e. it is inside its transaction and inserting.
        tx.blocking_send(Ok(Bytes::from_static(b" "))).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(100));
        assert_eq!(count(&reader), 5);

        tx.blocking_send(Ok(Bytes::copy_from_slice(rest))).unwrap();
        drop(tx);
        assert_eq!(job.join().unwrap(), Ok(2_000));
        assert_eq!(count(&reader), 2_000);
    }

    /// Peak heap during an import must not grow with the list. SQLite's own
    /// page cache is outside this count and capped by `cache_size`.
    #[test]
    fn peak_memory_does_not_scale_with_list_size() {
        let (_dir, mut conn) = db();
        // Warm up statement caches so both runs start equal.
        import(&mut conn, Fixture::new(10)).unwrap();
        let (n, small) = peak_during(|| import(&mut conn, Fixture::new(5_000)).unwrap());
        assert_eq!(n, 5_000);
        let (n, large) = peak_during(|| import(&mut conn, Fixture::new(50_000)).unwrap());
        assert_eq!(n, 50_000);
        eprintln!("peak heap during import: 5k channels {small} B, 50k channels {large} B");
        assert!(large < small + 64 * 1024, "5k: {small} B, 50k: {large} B");
    }

    /// A `get_vod_streams` body made on the fly, as [`Fixture`] is, with
    /// the fields the user's provider sends (SPEC 6.1): numbers as strings
    /// on odd ones, and empty or missing ones on every third.
    struct Movies {
        next: usize,
        total: usize,
        buf: Vec<u8>,
        pos: usize,
    }

    impl Movies {
        fn new(total: usize) -> Self {
            Self {
                next: 0,
                total,
                buf: b"[".to_vec(),
                pos: 0,
            }
        }
    }

    impl Read for Movies {
        fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
            if self.pos == self.buf.len() {
                self.buf.clear();
                self.pos = 0;
                let i = self.next;
                if i > self.total {
                    return Ok(0);
                }
                self.next += 1;
                if i == self.total {
                    self.buf.extend_from_slice(b"]");
                } else {
                    let sep = if i == 0 { "" } else { "," };
                    let id = 20_000 + i;
                    let (id, num) = if i.is_multiple_of(2) {
                        (format!("{id}"), format!("{}", i + 1))
                    } else {
                        (format!("\"{id}\""), format!("\"{}\"", i + 1))
                    };
                    let extra = if i.is_multiple_of(3) {
                        r#""rating":"","stream_icon":"""#.to_string()
                    } else {
                        format!(
                            r#""rating":"7.{}","rating_5based":3.5,"stream_icon":"http://img/m{i}.jpg","added":"1700000000","container_extension":"mkv","tmdb":"","trailer":"","is_adult":0,"custom_sid":"","direct_source":"""#,
                            i % 10
                        )
                    };
                    self.buf.extend_from_slice(
                        format!(
                            r#"{sep}{{"num":{num},"name":"The Quiet Year {i}","stream_type":"movie","stream_id":{id},"category_id":"{}","category_ids":[{}],{extra}}}"#,
                            i % 40,
                            i % 40
                        )
                        .as_bytes(),
                    );
                }
            }
            let n = out.len().min(self.buf.len() - self.pos);
            out[..n].copy_from_slice(&self.buf[self.pos..self.pos + n]);
            self.pos += n;
            Ok(n)
        }
    }

    fn import_movies(conn: &mut Connection, body: impl Read) -> Result<usize, String> {
        write_movies(conn, ("p", "Provider"), &cats(), body, NOW)
    }

    fn titles(conn: &Connection, table: &str) -> i64 {
        conn.query_row(&format!("SELECT count(*) FROM {table}"), [], |r| r.get(0))
            .unwrap()
    }

    #[test]
    fn imports_movie_fields_as_numbers_strings_or_missing() {
        let (_dir, mut conn) = db();
        assert_eq!(import_movies(&mut conn, Movies::new(3)), Ok(3));
        type Row = (
            i64,
            Option<i64>,
            String,
            Option<String>,
            Option<f64>,
            Option<String>,
            Option<String>,
            Option<i64>,
        );
        let rows: Vec<Row> = conn
            .prepare(
                "SELECT stream_id, num, name, category_id, rating, poster_url, extension, added
                 FROM movie ORDER BY stream_id",
            )
            .unwrap()
            .query_map([], |r| {
                Ok((
                    r.get(0)?,
                    r.get(1)?,
                    r.get(2)?,
                    r.get(3)?,
                    r.get(4)?,
                    r.get(5)?,
                    r.get(6)?,
                    r.get(7)?,
                ))
            })
            .unwrap()
            .collect::<rusqlite::Result<_>>()
            .unwrap();
        assert_eq!(
            rows,
            [
                // Empty rating and poster, the rest missing.
                (
                    20_000,
                    Some(1),
                    "The Quiet Year 0".into(),
                    Some("0".into()),
                    None,
                    None,
                    None,
                    None
                ),
                // Ids as strings.
                (
                    20_001,
                    Some(2),
                    "The Quiet Year 1".into(),
                    Some("1".into()),
                    Some(7.1),
                    Some("http://img/m1.jpg".into()),
                    Some("mkv".into()),
                    Some(1_700_000_000)
                ),
                (
                    20_002,
                    Some(3),
                    "The Quiet Year 2".into(),
                    Some("2".into()),
                    Some(7.2),
                    Some("http://img/m2.jpg".into()),
                    Some("mkv".into()),
                    Some(1_700_000_000)
                ),
            ]
        );
        let (cats, refreshed): (i64, Option<i64>) = conn
            .query_row(
                "SELECT (SELECT count(*) FROM category WHERE kind = 'movie'), last_movies_refresh
                 FROM provider",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        assert_eq!((cats, refreshed), (40, Some(NOW)));
        // Nothing of live's is touched.
        assert_eq!(titles(&conn, "category WHERE kind = 'live'"), 0);
        assert_eq!(last_refresh(&conn), None);
    }

    #[test]
    fn imports_series_fields_as_numbers_strings_or_missing() {
        let (_dir, mut conn) = db();
        let body = r#"[
            {"num":1,"name":"Harbour Watch","series_id":10,"cover":"http://img/s10.jpg","plot":"A port town.","cast":"A, B","director":"C","genre":"Crime","releaseDate":"2021-03-04","release_date":"2021-03-04","last_modified":"1700000000","rating":"8","rating_5based":"4","backdrop_path":[],"youtube_trailer":"","episode_run_time":"45","tmdb":"12","category_id":"7","category_ids":[7]},
            {"num":"2","name":"Coastal Lives","series_id":"11","release_date":"","rating":8.5,"episode_run_time":30,"last_modified":1700000001,"backdrop_path":null,"category_id":7},
            {"name":"Untitled","series_id":12,"releaseDate":"1999"},
            {"name":"No id"}
        ]"#;
        let n = write_series(&mut conn, ("p", "Provider"), &cats(), body.as_bytes(), NOW);
        assert_eq!(n, Ok(3));
        type Row = (
            i64,
            Option<i64>,
            String,
            Option<String>,
            Option<i64>,
            Option<f64>,
            Option<String>,
            Option<String>,
        );
        let rows: Vec<Row> = conn
            .prepare(
                "SELECT series_id, num, name, category_id, year, rating, cover_url, genre
                 FROM series ORDER BY series_id",
            )
            .unwrap()
            .query_map([], |r| {
                Ok((
                    r.get(0)?,
                    r.get(1)?,
                    r.get(2)?,
                    r.get(3)?,
                    r.get(4)?,
                    r.get(5)?,
                    r.get(6)?,
                    r.get(7)?,
                ))
            })
            .unwrap()
            .collect::<rusqlite::Result<_>>()
            .unwrap();
        assert_eq!(
            rows,
            [
                (
                    10,
                    Some(1),
                    "Harbour Watch".into(),
                    Some("7".into()),
                    Some(2021),
                    Some(8.0),
                    Some("http://img/s10.jpg".into()),
                    Some("Crime".into())
                ),
                (
                    11,
                    Some(2),
                    "Coastal Lives".into(),
                    Some("7".into()),
                    None,
                    Some(8.5),
                    None,
                    None
                ),
                (
                    12,
                    None,
                    "Untitled".into(),
                    None,
                    Some(1999),
                    None,
                    None,
                    None
                ),
            ]
        );
        type Rest = (String, String, String, i64, i64);
        let rest: Rest = conn
            .query_row(
                "SELECT plot, actors, director, episode_run_time, last_modified FROM series
                 WHERE series_id = 10",
                [],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
            )
            .unwrap();
        assert_eq!(
            rest,
            (
                "A port town.".into(),
                "A, B".into(),
                "C".into(),
                45,
                1_700_000_000
            )
        );
        let run_time: Option<i64> = conn
            .query_row(
                "SELECT episode_run_time FROM series WHERE series_id = 11",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(run_time, Some(30));
    }

    #[test]
    fn cut_movie_or_series_body_rolls_back() {
        let (_dir, mut conn) = db();
        import_movies(&mut conn, Movies::new(5)).unwrap();
        let series = r#"[{"series_id":1,"name":"Harbour Watch","category_id":"1"}]"#;
        write_series(
            &mut conn,
            ("p", "Provider"),
            &cats(),
            series.as_bytes(),
            NOW,
        )
        .unwrap();

        let mut full = Vec::new();
        Movies::new(5_000).read_to_end(&mut full).unwrap();
        let err = import_movies(&mut conn, &full[..full.len() / 2]).unwrap_err();
        assert!(err.contains("invalid get_vod_streams"), "{err}");
        let err = write_series(
            &mut conn,
            ("p", "Provider"),
            &[],
            &series.as_bytes()[..30],
            NOW + 1,
        )
        .unwrap_err();
        assert!(err.contains("invalid get_series"), "{err}");

        let (tx, rx) = mpsc::channel(4);
        tx.blocking_send(Ok(Bytes::copy_from_slice(&full[..4096])))
            .unwrap();
        tx.blocking_send(Err("connection reset".into())).unwrap();
        drop(tx);
        let err = import_movies(&mut conn, ChunkReader::new(rx)).unwrap_err();
        assert!(
            err.contains("movie download interrupted") && err.contains("connection reset"),
            "{err}"
        );

        assert_eq!(titles(&conn, "movie"), 5);
        assert_eq!(titles(&conn, "series"), 1);
        assert_eq!(titles(&conn, "category WHERE kind = 'series'"), 40);
        let last: (Option<i64>, Option<i64>) = store::last_vod_refreshes(&conn, "p").unwrap();
        assert_eq!(last, (Some(NOW), Some(NOW)));
    }

    #[test]
    fn empty_movie_or_series_list_keeps_a_stored_library() {
        let (_dir, mut conn) = db();
        let p = ("p", "Provider");
        assert_eq!(write_series(&mut conn, p, &[], &b"[]"[..], NOW), Ok(0));
        import_movies(&mut conn, Movies::new(5)).unwrap();
        let series = r#"[{"series_id":1,"name":"Harbour Watch","category_id":"1"}]"#;
        write_series(&mut conn, p, &cats(), series.as_bytes(), NOW).unwrap();

        let err = write_movies(&mut conn, p, &[], &b"[]"[..], NOW + 1).unwrap_err();
        assert!(err.contains("empty movie list"), "{err}");
        let err = write_series(&mut conn, p, &[], &b"[]"[..], NOW + 1).unwrap_err();
        assert!(err.contains("empty series list"), "{err}");

        assert_eq!(titles(&conn, "movie"), 5);
        assert_eq!(titles(&conn, "series"), 1);
        assert_eq!(titles(&conn, "category WHERE kind = 'series'"), 40);
        let last: (Option<i64>, Option<i64>) = store::last_vod_refreshes(&conn, "p").unwrap();
        assert_eq!(last, (Some(NOW), Some(NOW)));
    }

    /// Peak heap during a movie import must not grow with the list (7.1).
    #[test]
    fn movie_import_peak_memory_does_not_scale_with_list_size() {
        let (_dir, mut conn) = db();
        import_movies(&mut conn, Movies::new(10)).unwrap();
        let (n, small) = peak_during(|| import_movies(&mut conn, Movies::new(5_000)).unwrap());
        assert_eq!(n, 5_000);
        let (n, large) = peak_during(|| import_movies(&mut conn, Movies::new(50_000)).unwrap());
        assert_eq!(n, 50_000);
        eprintln!("peak heap during import: 5k movies {small} B, 50k movies {large} B");
        assert!(large < small + 64 * 1024, "5k: {small} B, 50k: {large} B");
    }

    pub(crate) const NOW: i64 = 1_700_000_000;

    /// Generates an XMLTV document on the fly: `channels` channels, each with
    /// hour-long programmes from two days before [`NOW`] to five days after,
    /// with times in +01:00.
    struct Xmltv {
        channels: usize,
        /// Every ninth programme a fixture (about 11 %, SPEC 6.1), each on
        /// two channels: [`Self::with_fixtures`].
        fixtures: bool,
        /// Fixture sides named in letters (`Team Bc v Side Bc Bd`), not
        /// digits, so they have a team key, and no away side twice (sports
        /// hub ticket 16): [`Self::lettered`].
        lettered: bool,
        next: usize,
        buf: Vec<u8>,
        pos: usize,
    }

    const PER_CHANNEL: usize = 7 * 24;

    fn slot_start(k: usize) -> i64 {
        NOW - NOW % 3600 - 2 * 86_400 + k as i64 * 3600
    }

    impl Xmltv {
        fn new(channels: usize) -> Self {
            Self {
                channels,
                fixtures: false,
                lettered: false,
                next: 0,
                buf: br#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE tv SYSTEM "xmltv.dtd">
<tv generator-info-name="fixture">
"#
                .to_vec(),
                pos: 0,
            }
        }

        fn with_fixtures(self) -> Self {
            Self {
                fixtures: true,
                ..self
            }
        }

        fn lettered(self) -> Self {
            Self {
                lettered: true,
                ..self
            }
        }

        /// Programmes a correct import keeps.
        fn expected(&self) -> usize {
            let kept = (0..PER_CHANNEL)
                .filter(|&k| slot_start(k) + 3600 > NOW - 3600 && slot_start(k) < NOW + 3 * 86_400)
                .count();
            kept * self.channels
        }
    }

    /// `n` in base 26 as lowercase letters after a capital `B`, so no two
    /// numbers share a name: 0 is `B`, 1 is `Bb`, 27 is `Bbb`.
    fn letters(mut n: usize) -> String {
        let mut s = String::from("B");
        while n > 0 {
            s.push((b'a' + (n % 26) as u8) as char);
            n /= 26;
        }
        s
    }

    impl Read for Xmltv {
        fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
            if self.pos == self.buf.len() {
                self.buf.clear();
                self.pos = 0;
                let i = self.next;
                let (channels, programmes) = (self.channels, self.channels * PER_CHANNEL);
                if i > channels + programmes {
                    return Ok(0);
                }
                self.next += 1;
                let text = if i < channels {
                    format!(
                        "<channel id=\"ch{i}.uk\"><display-name>Channel {i}</display-name></channel>\n"
                    )
                } else if i < channels + programmes {
                    let (c, k) = ((i - channels) % channels, (i - channels) / channels);
                    let start = slot_start(k);
                    let title = if self.fixtures && k % 9 == 0 && self.lettered {
                        format!(
                            "League {}: Team {} v Side {} {} (HD)",
                            c / 2 % 40,
                            letters(c / 2),
                            letters(c / 2),
                            letters(k)
                        )
                    } else if self.fixtures && k % 9 == 0 {
                        format!("League {}: Team {} v Team {k} (HD)", c / 2 % 40, c / 2)
                    } else {
                        format!("Show {c}/{k} &amp; friends")
                    };
                    format!(
                        "<programme start=\"{}\" stop=\"{}\" channel=\"ch{c}.uk\"><title lang=\"en\">{title}</title><desc lang=\"en\">Episode {k}.</desc><category>News</category></programme>\n",
                        xmltv_stamp(start, 60),
                        xmltv_stamp(start + 3600, 60),
                    )
                } else {
                    "</tv>\n".into()
                };
                self.buf.extend_from_slice(text.as_bytes());
            }
            let n = out.len().min(self.buf.len() - self.pos);
            out[..n].copy_from_slice(&self.buf[self.pos..self.pos + n]);
            self.pos += n;
            Ok(n)
        }
    }

    fn epg_import(conn: &mut Connection, body: impl Read) -> Result<usize, String> {
        write_epg(conn, "p", body, 0, NOW)
    }

    fn programmes(conn: &Connection) -> i64 {
        conn.query_row(
            "SELECT count(*) FROM programme WHERE provider_id = 'p'",
            [],
            |r| r.get(0),
        )
        .unwrap()
    }

    fn last_epg(conn: &Connection) -> Option<i64> {
        store::last_refreshes(conn, "p").unwrap().1
    }

    /// A database with channels ch0.uk .. ch4.uk (stream ids 100000 up),
    /// even ones only, as `Fixture` gives odd ones no EPG id.
    fn db_with_channels() -> (tempfile::TempDir, Connection) {
        let (dir, mut conn) = db();
        import(&mut conn, Fixture::new(5)).unwrap();
        (dir, conn)
    }

    #[test]
    fn xmltv_times_convert_to_utc() {
        assert_eq!(xmltv_time("20231114221320 +0000"), Some(NOW));
        assert_eq!(xmltv_time("20231114231320 +0100"), Some(NOW));
        assert_eq!(xmltv_time("20231114171320 -0500"), Some(NOW));
        assert_eq!(xmltv_time("20231114231320+0100"), Some(NOW));
        assert_eq!(xmltv_time("20231114221320"), Some(NOW));
        assert_eq!(xmltv_time("202311142213 Z"), Some(NOW - 20));
        assert_eq!(xmltv_time("20240229000000 +0000"), Some(1_709_164_800));
        for bad in [
            "",
            "2023111422",
            "20231314221320 +0000",
            "20231114221320 +01",
            "2023111422132x",
        ] {
            assert_eq!(xmltv_time(bad), None, "{bad}");
        }
        for t in [NOW, 0, 951_782_400, 4_102_444_800] {
            assert_eq!(xmltv_time(&xmltv_stamp(t, -330)), Some(t));
        }
    }

    #[test]
    fn imports_programme_fields() {
        let (_dir, mut conn) = db_with_channels();
        let doc = format!(
            r#"<?xml version="1.0"?><tv>
<programme start="{s}" stop="{e}" channel="ch0.uk">
  <title lang="en">Fish &amp; Chips &#x2764;</title><title lang="fr">Poisson</title>
  <desc><![CDATA[<b>Raw</b> text]]></desc>
</programme>
<programme start="{s}" channel="ch2.uk"><title>No stop</title></programme>
<programme start="{s}" stop="{e}" channel="ch2.uk"><desc>No title</desc></programme>
<programme start="{s}" stop="{e}" channel="ch2.uk"/>
<programme start="garbage" stop="{e}" channel="ch2.uk"><title>Bad time</title></programme>
</tv>"#,
            s = xmltv_stamp(NOW - 600, 0),
            e = xmltv_stamp(NOW + 1200, 0),
        );
        assert_eq!(epg_import(&mut conn, doc.as_bytes()), Ok(1));
        let row: (String, i64, i64, String, Option<String>) = conn
            .query_row(
                "SELECT epg_channel_id, start, stop, title, description FROM programme",
                [],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
            )
            .unwrap();
        assert_eq!(
            row,
            (
                "ch0.uk".into(),
                NOW - 600,
                NOW + 1200,
                "Fish & Chips ❤".into(),
                Some("<b>Raw</b> text".into())
            )
        );
        assert_eq!(last_epg(&conn), Some(NOW));
    }

    #[test]
    fn large_epg_import_keeps_only_the_window() {
        let (_dir, mut conn) = db();
        let fixture = Xmltv::new(200);
        let expected = fixture.expected();
        assert!(expected > 0 && expected < 200 * PER_CHANNEL);
        assert_eq!(epg_import(&mut conn, fixture), Ok(expected));
        assert_eq!(programmes(&conn), expected as i64);
        let (min_stop, max_start): (i64, i64) = conn
            .query_row("SELECT min(stop), max(start) FROM programme", [], |r| {
                Ok((r.get(0)?, r.get(1)?))
            })
            .unwrap();
        assert!(min_stop > NOW - 3600, "{min_stop}");
        assert!(max_start < NOW + 3 * 86_400, "{max_start}");
    }

    /// Channels `(stream_id, guide id, archive days)`, as `get_live_streams`
    /// sends them.
    fn archive_channels(list: &[(i64, &str, i64)]) -> String {
        let items: Vec<String> = list
            .iter()
            .map(|(id, epg, days)| {
                format!(
                    r#"{{"stream_id":{id},"name":"Channel {id}","category_id":"1","epg_channel_id":"{epg}","tv_archive":{},"tv_archive_duration":"{days}"}}"#,
                    i64::from(*days > 0)
                )
            })
            .collect();
        format!("[{}]", items.join(","))
    }

    #[test]
    fn imported_channels_keep_their_archive_days() {
        let (_dir, mut conn) = db();
        let body = archive_channels(&[(1, "a", 3), (2, "b", 0)]);
        import(&mut conn, body.as_bytes()).unwrap();
        let days: Vec<i64> = conn
            .prepare("SELECT archive_days FROM channel ORDER BY stream_id")
            .unwrap()
            .query_map([], |r| r.get(0))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        assert_eq!(days, [3, 0]);
    }

    /// Each guide id keeps past programmes as far back as its longest
    /// archive, or 1 h without one.
    #[test]
    fn past_programmes_are_kept_per_archive() {
        let (_dir, mut conn) = db();
        // ch0: 3 days. ch1: none. ch2: shared by a 1-day and a 7-day
        // channel. ch3: 2 days. ch4 has no channel at all.
        let body = archive_channels(&[
            (1, "ch0.uk", 3),
            (2, "ch1.uk", 0),
            (3, "ch2.uk", 1),
            (4, "ch2.uk", 7),
            (5, "ch3.uk", 2),
        ]);
        import(&mut conn, body.as_bytes()).unwrap();
        epg_import(&mut conn, Xmltv::new(5)).unwrap();

        // The fixture reaches 2 days back.
        let oldest = |conn: &Connection, guide: &str| -> i64 {
            conn.query_row(
                "SELECT min(stop) FROM programme WHERE epg_channel_id = ?1",
                [guide],
                |r| r.get(0),
            )
            .unwrap()
        };
        let first_stop = slot_start(0) + 3600;
        assert_eq!(oldest(&conn, "ch0.uk"), first_stop, "3 days: all of it");
        assert_eq!(
            oldest(&conn, "ch2.uk"),
            first_stop,
            "the longer of 1 and 7 days"
        );
        assert_eq!(oldest(&conn, "ch3.uk"), first_stop, "2 days, to the hour");
        for guide in ["ch1.uk", "ch4.uk"] {
            let stop = oldest(&conn, guide);
            assert!(stop > NOW - 3600 && stop <= NOW, "{guide}: {stop}");
        }

        // A 1-day archive alone: from a day back.
        import(&mut conn, archive_channels(&[(3, "ch2.uk", 1)]).as_bytes()).unwrap();
        epg_import(&mut conn, Xmltv::new(5)).unwrap();
        let stop = oldest(&conn, "ch2.uk");
        assert!(stop > NOW - 86_400 && stop <= NOW - 86_400 + 3600, "{stop}");
        // Nothing reaches further ahead for having an archive.
        let latest: i64 = conn
            .query_row("SELECT max(start) FROM programme", [], |r| r.get(0))
            .unwrap();
        assert!(latest < NOW + 3 * 86_400, "{latest}");
    }

    /// An XMLTV document of `(guide id, start, stop)`s.
    fn guide_doc(progs: &[(&str, i64, i64)]) -> String {
        let items: String = progs
            .iter()
            .map(|(id, a, b)| {
                format!(
                    r#"<programme start="{}" stop="{}" channel="{id}"><title>Guide</title></programme>"#,
                    xmltv_stamp(*a, 0),
                    xmltv_stamp(*b, 0)
                )
            })
            .collect();
        format!("<tv>{items}</tv>")
    }

    /// Older days from a channel's table (catch-up ticket 06) go before
    /// the guide's first programme, and a later import keeps them until
    /// they leave the archive.
    #[test]
    fn older_programmes_from_a_table_outlive_imports_within_the_archive() {
        let (_dir, mut conn) = db();
        import(
            &mut conn,
            archive_channels(&[(1, "a", 3), (2, "b", 0)]).as_bytes(),
        )
        .unwrap();
        let (h, day) = (3600, 86_400);
        let t0 = NOW - NOW % h;
        let guide = |now: i64| guide_doc(&[("a", now - day, now + day), ("b", now - h, now + day)]);
        write_epg(&mut conn, "p", guide(t0).as_bytes(), 0, t0).unwrap();

        // Hourly from 4 days back to now, flagged within 3 days.
        let table: Vec<store::TableProgramme> = (0..4 * 24)
            .map(|k| {
                let start = t0 - 4 * day + k * h;
                store::TableProgramme {
                    start,
                    stop: start + h,
                    title: format!("Table {k}"),
                    description: None,
                    archive: Some(start >= t0 - 3 * day),
                }
            })
            .collect();
        let added = store::add_table(&mut conn, "p", "a", 3, &table, t0).unwrap();
        // Before the guide's start, a day back, and within 3 days.
        assert_eq!(added, 48);
        let rows = |conn: &Connection, id: &str| -> Vec<(i64, i64, Option<bool>)> {
            conn.prepare(
                "SELECT start, stop, archive FROM programme WHERE epg_channel_id = ?1 ORDER BY start",
            )
            .unwrap()
            .query_map([id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap()
        };
        let a = rows(&conn, "a");
        assert_eq!(a.len(), 49);
        assert_eq!(a[0].1, t0 - 3 * day + h, "the first ends within 3 days");
        assert_eq!(a[47].1, t0 - day, "the last ends where the guide starts");
        // The guide's own programme takes only the table's flag.
        assert_eq!(a[48], (t0 - day, t0 + day, Some(true)));

        // Half a day on, the guide reaches half a day less far back: the
        // table's programmes stay where it no longer reaches, and those
        // that left the archive go. Without an archive nothing stays.
        let later = t0 + 12 * h;
        write_epg(&mut conn, "p", guide(later).as_bytes(), 0, later).unwrap();
        let a = rows(&conn, "a");
        assert_eq!(a.len(), 36 + 1);
        assert_eq!(a[0].1, later - 3 * day + h);
        assert_eq!(a[35].1, t0 - day);
        assert_eq!(a[35].2, Some(true), "flags are kept");
        assert_eq!(a[36].0, later - day);
        assert_eq!(rows(&conn, "b").len(), 1);

        // A guide reaching back over them replaces them.
        let over = guide_doc(&[("a", later - 2 * day, later + day)]);
        write_epg(&mut conn, "p", over.as_bytes(), 0, later).unwrap();
        let a = rows(&conn, "a");
        assert_eq!(a.len(), 24 + 1, "half a day left in the archive before it");
        assert_eq!(a[24].0, later - 2 * day);

        // The channel loses its archive: its older days go.
        import(&mut conn, archive_channels(&[(1, "a", 0)]).as_bytes()).unwrap();
        write_epg(&mut conn, "p", guide(later).as_bytes(), 0, later).unwrap();
        assert_eq!(rows(&conn, "a").len(), 1);
    }

    #[test]
    fn gzipped_epg_is_detected() {
        use flate2::{Compression, read::GzEncoder};
        let (_dir, mut conn) = db();
        let fixture = Xmltv::new(3);
        let expected = fixture.expected();
        assert_eq!(
            epg_import(&mut conn, GzEncoder::new(fixture, Compression::fast())),
            Ok(expected)
        );
    }

    #[test]
    fn xz_epg_is_detected() {
        let (_dir, mut conn) = db();
        let mut fixture = Xmltv::new(3);
        let expected = fixture.expected();
        let mut full = Vec::new();
        fixture.read_to_end(&mut full).unwrap();
        assert_eq!(epg_import(&mut conn, &xz(&full)[..]), Ok(expected));
        // Its magic split over the first chunks, as a download may be.
        let (tx, rx) = mpsc::channel(1024);
        for chunk in xz(&full).chunks(3) {
            tx.blocking_send(Ok(Bytes::copy_from_slice(chunk))).unwrap();
        }
        drop(tx);
        assert_eq!(epg_import(&mut conn, ChunkReader::new(rx)), Ok(expected));
    }

    /// Fixtures (sports hub ticket 03): marked as they are written, one
    /// row across channels, and a changed feed's import drops the gone
    /// ones and marks the new ones.
    #[test]
    fn epg_import_marks_fixtures() {
        let (_dir, mut conn) = db();
        import(
            &mut conn,
            archive_channels(&[(1, "a", 0), (2, "b", 0)]).as_bytes(),
        )
        .unwrap();
        let feed = |progs: &[(&str, i64, &str)]| {
            let progs: String = progs
                .iter()
                .map(|(ch, at, title)| {
                    let start = NOW + at * 3600;
                    format!(
                        r#"<programme start="{}" stop="{}" channel="{ch}"><title>{title}</title></programme>"#,
                        xmltv_stamp(start, 0),
                        xmltv_stamp(start + 7200, 0),
                    )
                })
                .collect();
            format!("<tv>{progs}</tv>")
        };
        let marked = |conn: &Connection| -> Vec<(String, i64, String, Option<String>)> {
            conn.prepare(
                "SELECT epg_channel_id, start, fixture, competition FROM programme
                 WHERE fixture IS NOT NULL ORDER BY start, epg_channel_id",
            )
            .unwrap()
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap()
        };
        let body = feed(&[
            ("a", 1, "Coastal League: Northwind v Juniper"),
            ("b", 1, "Coastal League | NORTHWIND vs.  Juniper"),
            ("a", 3, "Evening News"),
            ("b", 3, "Harbour Town @ Juniper"),
            ("b", 5, "Cup Highlights @ 19:45"),
        ]);
        epg_import(&mut conn, body.as_bytes()).unwrap();
        // The key is the teams (ticket 09): the competition and its
        // separator are not in it, and `@` reads as `v`.
        let key = "juniper v northwind".to_string();
        let league = Some("Coastal League".to_string());
        let at = |h: i64| NOW + h * 3600;
        assert_eq!(
            marked(&conn),
            [
                ("a".into(), at(1), key.clone(), league.clone()),
                ("b".into(), at(1), key.clone(), league.clone()),
                ("b".into(), at(3), "harbour town v juniper".into(), None),
            ]
        );

        // The two channels show one fixture when their titles fold alike.
        let body = feed(&[
            ("a", 1, "Coastal League: Northwind v Juniper"),
            ("b", 1, "Coastal League:  northwind VS Juniper"),
            ("b", 3, "Evening News"),
            ("a", 7, "Juniper v Harbour Town"),
        ]);
        epg_import(&mut conn, body.as_bytes()).unwrap();
        assert_eq!(
            marked(&conn),
            [
                ("a".into(), at(1), key.clone(), league.clone()),
                ("b".into(), at(1), key.clone(), league.clone()),
                ("a".into(), at(7), "harbour town v juniper".into(), None),
            ]
        );
        let rows = store::fixtures(&conn, "p", NOW, NOW + 48 * 3600, None, 0, 10).unwrap();
        assert_eq!(
            rows.iter()
                .map(|r| (r.start, r.key.as_str(), r.channels))
                .collect::<Vec<_>>(),
            [
                (at(1), key.as_str(), 2),
                (at(7), "harbour town v juniper", 1)
            ]
        );
        assert!(
            rows[0].title.starts_with("Coastal League:"),
            "{}",
            rows[0].title
        );
        assert_eq!(rows[0].competition, league);
    }

    /// A provider with channels `e1` to `e3` and the guide `progs`, each
    /// `(channel, hours from NOW, title)`, 2 h long, and one listed event
    /// of a followed competition, `fake:cup`, at `listed` hours with
    /// sides `home` and `away` (sports hub ticket 16), matched.
    fn listed_hub(
        progs: &[(i64, i64, &str)],
        listed: i64,
        home: &[&str],
        away: &[&str],
    ) -> (tempfile::TempDir, Connection) {
        let progs: Vec<_> = progs
            .iter()
            .map(|&(ch, at, title)| (ch, at * 60, 120, title))
            .collect();
        listed_hub_with(&progs, "Football", &[(listed * 60, home, away)])
    }

    /// [`listed_hub`] in minutes: the guide `progs`, each `(channel,
    /// minutes from NOW, length in minutes, title)`, and `events` of
    /// `fake:cup`, of `sport`, each `(minutes from NOW, home, away)`, with
    /// ids from 1.
    fn listed_hub_with(
        progs: &[(i64, i64, i64, &str)],
        sport: &str,
        events: &[(i64, &[&str], &[&str])],
    ) -> (tempfile::TempDir, Connection) {
        let (dir, mut conn) = db();
        let chans: Vec<String> = (1..=3)
            .map(|id| {
                format!(
                    r#"{{"stream_id":{id},"name":"Channel {id}","category_id":"1","epg_channel_id":"e{id}"}}"#
                )
            })
            .collect();
        import(&mut conn, format!("[{}]", chans.join(",")).as_bytes()).unwrap();
        let body: String = progs
            .iter()
            .map(|(ch, at, len, title)| {
                let start = NOW + at * 60;
                format!(
                    r#"<programme start="{}" stop="{}" channel="e{ch}"><title>{title}</title></programme>"#,
                    xmltv_stamp(start, 0),
                    xmltv_stamp(start + len * 60, 0),
                )
            })
            .collect();
        epg_import(&mut conn, format!("<tv>{body}</tv>").as_bytes()).unwrap();
        let names = |n: &[&str]| n.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let listing = crate::schedule::Listing {
            name: Some("Harbour Cup".into()),
            short: None,
            events: (1..)
                .zip(events)
                .map(|(id, (at, home, away))| crate::schedule::Event {
                    id: id.to_string(),
                    start: NOW + at * 60,
                    title: format!("{} v {}", home[0], away[0]),
                    home: names(home),
                    away: names(away),
                })
                .collect(),
        };
        store::save_listing(&conn, "fake:cup", sport, "fake://cup/1", &listing, NOW).unwrap();
        store::match_listed(&conn, "p", NOW).unwrap();
        (dir, conn)
    }

    /// The schedule-first hub's rows: `(hours from NOW, title, channels,
    /// best channel)`.
    fn listed_rows(conn: &Connection) -> Vec<(i64, String, i64, String)> {
        let names = std::collections::HashMap::new();
        store::listed_fixtures(conn, "p", NOW, NOW + 48 * 3600, None, 0, 10, &names)
            .unwrap()
            .into_iter()
            .map(|r| ((r.start - NOW) / 3600, r.title, r.channels, r.best.name))
            .collect()
    }

    /// A provider with channels `e1` to `e3` and listed events of several
    /// followed competitions (sports hub ticket 19): each `(follow, sport,
    /// hours from NOW, home, away)` is listed and airs 2 h from its start,
    /// on the channels in turn, matched.
    pub(crate) fn sectioned_hub(
        events: &[(&str, &str, i64, &str, &str)],
    ) -> (tempfile::TempDir, Connection) {
        let (dir, mut conn) = db();
        let chans: Vec<String> = (1..=3)
            .map(|id| {
                format!(
                    r#"{{"stream_id":{id},"name":"Channel {id}","category_id":"1","epg_channel_id":"e{id}"}}"#
                )
            })
            .collect();
        import(&mut conn, format!("[{}]", chans.join(",")).as_bytes()).unwrap();
        let body: String = events
            .iter()
            .enumerate()
            .map(|(i, (_, _, at, home, away))| {
                let start = NOW + at * 3600;
                format!(
                    r#"<programme start="{}" stop="{}" channel="e{}"><title>{home} v {away}</title></programme>"#,
                    xmltv_stamp(start, 0),
                    xmltv_stamp(start + 7200, 0),
                    i % 3 + 1,
                )
            })
            .collect();
        epg_import(&mut conn, format!("<tv>{body}</tv>").as_bytes()).unwrap();
        let mut follows: Vec<(&str, &str)> = events.iter().map(|e| (e.0, e.1)).collect();
        follows.sort_unstable();
        follows.dedup();
        for (follow, sport) in follows {
            let listing = crate::schedule::Listing {
                name: None,
                short: None,
                events: events
                    .iter()
                    .enumerate()
                    .filter(|(_, e)| e.0 == follow)
                    .map(|(i, (_, _, at, home, away))| crate::schedule::Event {
                        id: i.to_string(),
                        start: NOW + at * 3600,
                        title: format!("{home} v {away}"),
                        home: vec![home.to_string()],
                        away: vec![away.to_string()],
                    })
                    .collect(),
            };
            let url = format!("fake://{follow}");
            store::save_listing(&conn, follow, sport, &url, &listing, NOW).unwrap();
        }
        store::match_listed(&conn, "p", NOW).unwrap();
        (dir, conn)
    }

    /// Ticket 17: darts and snooker sessions from the guide. A darts
    /// session on two channels is one row with both; a snooker session is
    /// one row; a replay, highlights and an event channel's run make none.
    #[test]
    fn guide_sessions_are_rows() {
        let (_dir, mut conn) = db();
        // Channel 5 shares channel 1's guide: its title counts twice
        // (ticket 23).
        let chans: Vec<String> = (1..=5)
            .map(|id| {
                let guide = if id == 5 { 1 } else { id };
                format!(
                    r#"{{"stream_id":{id},"name":"Channel {id}","category_id":"1","epg_channel_id":"e{guide}"}}"#
                )
            })
            .collect();
        import(&mut conn, format!("[{}]", chans.join(",")).as_bytes()).unwrap();
        let prog = |ch: i64, h: i64, len: i64, title: &str| {
            let start = NOW + h * 3600;
            format!(
                r#"<programme start="{}" stop="{}" channel="e{ch}"><title>{title}</title></programme>"#,
                xmltv_stamp(start, 0),
                xmltv_stamp(start + len * 3600, 0),
            )
        };
        let mut body = [
            prog(1, 2, 4, "Live: Harbour Darts Masters"),
            prog(2, 2, 4, "Live Harbour Darts"),
            prog(3, 3, 2, "Live Snooker: Coast Open"),
            prog(3, 10, 2, "Live Darts Replay"),
            prog(3, 12, 1, "Live Darts Highlights"),
        ]
        .concat();
        for i in 0..4 {
            body.push_str(&prog(4, 20 + i * 6, 6, "Live | Darts | Day 1"));
        }
        epg_import(&mut conn, format!("<tv>{body}</tv>").as_bytes()).unwrap();
        for (f, name, sport, short) in [
            ("guide:darts", "Darts", "Darts", "PDC"),
            ("guide:snooker", "Snooker", "Snooker", "WST"),
        ] {
            store::follow_unfetched(
                &conn,
                f,
                &crate::schedule::Competition {
                    id: "",
                    short,
                    name,
                    sport,
                },
            )
            .unwrap();
        }
        // Twice: the second rebuilds in place of the first.
        store::match_listed(&conn, "p", NOW).unwrap();
        assert_eq!(store::match_listed(&conn, "p", NOW).unwrap(), 3);
        let names = std::collections::HashMap::new();
        let until = NOW + 48 * 3600;
        // The competition's name is its sport's here.
        let rows: Vec<(i64, String, i64, Option<String>)> =
            store::listed_fixtures(&conn, "p", NOW, until, None, 0, 10, &names)
                .unwrap()
                .into_iter()
                .inspect(|r| assert_eq!(r.sport, r.competition))
                .map(|r| ((r.start - NOW) / 3600, r.title, r.channels, r.competition))
                .collect();
        let row = |h, title: &str, n, name: &str| (h, title.to_string(), n, Some(name.to_string()));
        assert_eq!(
            rows,
            [
                row(2, "Harbour Darts Masters", 3, "Darts"),
                row(3, "Snooker: Coast Open", 1, "Snooker"),
            ]
        );
        let darts = format!("guide:darts\tp/{}", NOW + 2 * 3600);
        let (channels, n) = store::listed_channels(&conn, "p", NOW, &darts, 8).unwrap();
        assert_eq!(n, 3);
        assert_eq!(channels[0].fixture, "");
        assert_eq!(channels[0].slot, NOW + 2 * 3600);
        let texts = store::listed_texts(&conn, "p", NOW, until, &names).unwrap();
        assert_eq!(texts[0].channels, ["Channel 1", "Channel 2", "Channel 5"]);
        assert_eq!(
            store::listed_count(&conn, "p", NOW, until, None).unwrap(),
            2
        );
        // Snooker no longer followed: its session goes.
        store::prune_listed(&conn, &["guide:darts".into()], NOW - 86_400).unwrap();
        store::match_listed(&conn, "p", NOW).unwrap();
        assert_eq!(
            store::listed_count(&conn, "p", NOW, until, None).unwrap(),
            1
        );
    }

    /// Three sports' matches, a hockey one live.
    pub(crate) const SECTIONED: [(&str, &str, i64, &str, &str); 6] = [
        ("fake:cup", "Football", 10, "Harbour Rovers", "Summit City"),
        (
            "fake:hoops",
            "Basketball",
            20,
            "Redwood Hawks",
            "Bluefin Kings",
        ),
        ("fake:ice", "Ice hockey", 30, "Cascade Owls", "Willow Bears"),
        ("fake:cup", "Football", 3, "Quarry United", "Lodestar Town"),
        (
            "fake:hoops",
            "Basketball",
            2,
            "Pinnacle Comets",
            "Vantage Pines",
        ),
        (
            "fake:ice",
            "Ice hockey",
            -1,
            "Halcyon Foxes",
            "Mariner Lions",
        ),
    ];

    /// Ticket 19: the schedule-first hub's rows are in sections per sport,
    /// ordered by their first start, so the sport of a live match comes
    /// first; each section's rows in start order.
    #[test]
    fn listed_rows_are_in_sections_by_first_start() {
        let (_dir, conn) = sectioned_hub(&SECTIONED);
        let until = NOW + 48 * 3600;
        let names = std::collections::HashMap::new();
        let rows: Vec<(String, i64)> =
            store::listed_fixtures(&conn, "p", NOW, until, None, 0, 10, &names)
                .unwrap()
                .into_iter()
                .map(|r| (r.sport.unwrap(), (r.start - NOW) / 3600))
                .collect();
        let row = |sport: &str, h| (sport.to_string(), h);
        assert_eq!(
            rows,
            [
                row("Ice hockey", -1),
                row("Ice hockey", 30),
                row("Basketball", 2),
                row("Basketball", 20),
                row("Football", 3),
                row("Football", 10),
            ]
        );
        let sections = store::listed_sections(&conn, "p", NOW, until).unwrap();
        let section = |sport: &str, h: i64, place: i64, rows| store::ListedSection {
            sport: sport.into(),
            first: NOW + h * 3600,
            place,
            rows,
        };
        assert_eq!(
            sections,
            [
                section("Ice hockey", -1, -(NOW - 3600), 2),
                section("Basketball", 2, NOW + 2 * 3600, 2),
                section("Football", 3, NOW + 3 * 3600, 2),
            ]
        );
        // The filter's texts are in the same order, with their sport.
        let texts = store::listed_texts(&conn, "p", NOW, until, &names).unwrap();
        let sports: Vec<&str> = texts.iter().map(|t| t.sport.as_deref().unwrap()).collect();
        assert_eq!(
            sports,
            [
                "Ice hockey",
                "Ice hockey",
                "Basketball",
                "Basketball",
                "Football",
                "Football"
            ]
        );
    }

    /// Ticket 19: pages of 3 seek across a section's end with no row
    /// twice or lost, and a row's place counts the rows before it.
    #[test]
    fn listed_pages_cross_sections() {
        let (_dir, conn) = sectioned_hub(&SECTIONED);
        let until = NOW + 48 * 3600;
        let names = std::collections::HashMap::new();
        let all = store::listed_fixtures(&conn, "p", NOW, until, None, 0, 10, &names).unwrap();
        let sections = store::listed_sections(&conn, "p", NOW, until).unwrap();
        let place = |sport: &str| sections.iter().find(|s| s.sport == sport).unwrap().place;
        let mut read = Vec::new();
        loop {
            let after = read.last().map(|r: &store::FixtureRow| {
                let sport = r.sport.as_deref().unwrap();
                (place(sport), sport, r.start, r.key.as_str())
            });
            let page = store::listed_fixtures(&conn, "p", NOW, until, after, 0, 3, &names).unwrap();
            if page.is_empty() {
                break;
            }
            read.extend(page);
        }
        assert_eq!(read, all);
        assert_eq!(
            store::listed_count(&conn, "p", NOW, until, None).unwrap(),
            6
        );
        let r = &all[3];
        let sport = r.sport.as_deref().unwrap();
        let at = (place(sport), sport, r.start, r.key.as_str());
        assert_eq!(
            store::listed_count(&conn, "p", NOW, until, Some(at)).unwrap(),
            3
        );
    }

    /// Ticket 22: sections with a live row first, latest live start
    /// first, then those with none by next start; in each, live rows
    /// latest start first, then those to come by start. Pages of 1 read
    /// each row once, and a row's place counts the rows before it. A
    /// match that goes live takes its section to the top.
    #[test]
    fn listed_live_rows_newest_first() {
        let (_dir, conn) = sectioned_hub(&[
            ("fake:cup", "Football", -1, "Harbour Rovers", "Summit City"),
            ("fake:cup", "Football", 3, "Quarry United", "Lodestar Town"),
            (
                "fake:hoops",
                "Basketball",
                -1,
                "Redwood Hawks",
                "Bluefin Kings",
            ),
            (
                "fake:hoops",
                "Basketball",
                5,
                "Pinnacle Comets",
                "Vantage Pines",
            ),
            (
                "fake:hoops",
                "Basketball",
                0,
                "Granite Stags",
                "Meadow Larks",
            ),
            ("fake:hoops", "Basketball", 2, "Ember Wolves", "Tidal Crows"),
            ("fake:ice", "Ice hockey", 1, "Cascade Owls", "Willow Bears"),
            (
                "fake:ice",
                "Ice hockey",
                30,
                "Halcyon Foxes",
                "Mariner Lions",
            ),
        ]);
        let names = std::collections::HashMap::new();
        let read = |now: i64| -> Vec<(String, i64)> {
            store::listed_fixtures(&conn, "p", now, now + 48 * 3600, None, 0, 10, &names)
                .unwrap()
                .into_iter()
                .map(|r| (r.sport.unwrap(), (r.start - NOW) / 3600))
                .collect()
        };
        let row = |sport: &str, h| (sport.to_string(), h);
        assert_eq!(
            read(NOW),
            [
                row("Basketball", 0),
                row("Basketball", -1),
                row("Basketball", 2),
                row("Basketball", 5),
                row("Football", -1),
                row("Football", 3),
                row("Ice hockey", 1),
                row("Ice hockey", 30),
            ]
        );
        let until = NOW + 48 * 3600;
        let sections = store::listed_sections(&conn, "p", NOW, until).unwrap();
        let order: Vec<(&str, i64)> = sections
            .iter()
            .map(|s| (s.sport.as_str(), (s.first - NOW) / 3600))
            .collect();
        assert_eq!(
            order,
            [("Basketball", -1), ("Football", -1), ("Ice hockey", 1)]
        );
        let place = |sport: &str| sections.iter().find(|s| s.sport == sport).unwrap().place;
        let all = store::listed_fixtures(&conn, "p", NOW, until, None, 0, 10, &names).unwrap();
        let mut paged = Vec::new();
        loop {
            let after = paged.last().map(|r: &store::FixtureRow| {
                let sport = r.sport.as_deref().unwrap();
                (place(sport), sport, r.start, r.key.as_str())
            });
            let page = store::listed_fixtures(&conn, "p", NOW, until, after, 0, 1, &names).unwrap();
            if page.is_empty() {
                break;
            }
            paged.extend(page);
        }
        assert_eq!(paged, all);
        for (n, r) in all.iter().enumerate() {
            let sport = r.sport.as_deref().unwrap();
            let at = (place(sport), sport, r.start, r.key.as_str());
            assert_eq!(
                store::listed_count(&conn, "p", NOW, until, Some(at)).unwrap(),
                n
            );
        }
        // An hour on, the ice hockey match has just gone live: its section
        // is first, and Basketball's 2 h match is still to come.
        assert_eq!(
            read(NOW + 3600),
            [
                row("Ice hockey", 1),
                row("Ice hockey", 30),
                row("Basketball", 0),
                row("Basketball", -1),
                row("Basketball", 2),
                row("Basketball", 5),
                row("Football", -1),
                row("Football", 3),
            ]
        );
    }

    /// Ticket 16: a listed match with a live airing and a rerun 6 h later
    /// is one row at the listed start; the rerun is not one of its
    /// airings.
    #[test]
    fn a_listed_match_leaves_its_rerun_out() {
        let title = "Coast League: Northwind Rovers v Juniper Athletic";
        let (_dir, conn) = listed_hub(
            &[(1, 0, title), (2, 6, title)],
            0,
            &["Northwind Rovers", "Northwind"],
            &["Juniper Athletic"],
        );
        let row = |h, ch: &str| {
            (
                h,
                "Northwind Rovers v Juniper Athletic".to_string(),
                1,
                ch.to_string(),
            )
        };
        assert_eq!(listed_rows(&conn), [row(0, "Channel 1")]);
        let key = "fake:cup\t1";
        let (channels, n) = store::listed_channels(&conn, "p", NOW, key, 8).unwrap();
        assert_eq!(n, 1);
        assert_eq!(channels[0].fixture, "juniper athletic v northwind rovers");
        assert_eq!(
            store::listed_count(&conn, "p", NOW, NOW + 48 * 3600, None).unwrap(),
            1
        );
        // The guide-first hub also has one row: ticket 09 folds a rerun
        // into the earlier airing it can see.
        assert_eq!(
            store::fixtures(&conn, "p", NOW, NOW + 48 * 3600, None, 0, 10)
                .unwrap()
                .len(),
            1
        );
    }

    /// Ticket 16: one side spelled otherwise and the other exact, at the
    /// listed start, is the match; the same airing at another time is no
    /// row.
    #[test]
    fn one_exact_side_at_the_listed_start_is_the_match() {
        let title = "N. Rovers v Juniper Athletic";
        let (_dir, conn) = listed_hub(
            &[(1, 1, title), (2, 30, title)],
            2,
            &["Northwind Rovers"],
            &["Juniper Athletic", "Juniper"],
        );
        assert_eq!(
            listed_rows(&conn),
            [(
                2,
                "Northwind Rovers v Juniper Athletic".into(),
                1,
                "Channel 1".into()
            )]
        );
    }

    /// The schedule-first hub's rows at `now`: `(minutes from NOW, minutes
    /// long, channels)`.
    fn listed_rows_at(conn: &Connection, now: i64) -> Vec<(i64, i64, i64)> {
        let names = std::collections::HashMap::new();
        store::listed_fixtures(conn, "p", now, now + 48 * 3600, None, 0, 10, &names)
            .unwrap()
            .into_iter()
            .map(|r| ((r.start - NOW) / 60, (r.stop - r.start) / 60, r.channels))
            .collect()
    }

    /// Ticket 21: an airing 2 h after the listed start is a delayed
    /// showing, not the match; the row ends at the sport's length, not at
    /// an airing still on then.
    #[test]
    fn a_listed_match_ends_on_time() {
        let title = "Northwind Rovers v Juniper Athletic";
        let (_dir, conn) = listed_hub_with(
            &[(1, 0, 360, title), (2, 120, 165, title)],
            "Football",
            &[(0, &["Northwind Rovers"], &["Juniper Athletic"])],
        );
        let (channels, n) = store::listed_channels(&conn, "p", NOW, "fake:cup\t1", 8).unwrap();
        assert_eq!(n, 1);
        assert_eq!(channels[0].name, "Channel 1");
        assert_eq!(listed_rows_at(&conn, NOW + 2 * 3600), [(0, 135, 1)]);
        // Channel 1's slot still runs: the row has ended.
        assert!(listed_rows_at(&conn, NOW + 150 * 60).is_empty());
        assert_eq!(
            store::listed_count(&conn, "p", NOW + 150 * 60, NOW + 48 * 3600, None).unwrap(),
            0
        );
    }

    /// Ticket 21: a row stays until its sport's length when its airings
    /// end sooner, the ended airing still its best channel.
    #[test]
    fn a_listed_row_outlasts_a_shorter_airing() {
        let (_dir, conn) = listed_hub_with(
            &[(1, 0, 120, "Northwind Rovers v Juniper Athletic")],
            "American football",
            &[(0, &["Northwind Rovers"], &["Juniper Athletic"])],
        );
        let at = NOW + 150 * 60;
        assert_eq!(listed_rows_at(&conn, at), [(0, 210, 1)]);
        let (channels, n) = store::listed_channels(&conn, "p", at, "fake:cup\t1", 8).unwrap();
        assert_eq!((n, channels[0].name.as_str()), (1, "Channel 1"));
        let texts = store::listed_texts(
            &conn,
            "p",
            at,
            at + 48 * 3600,
            &std::collections::HashMap::new(),
        )
        .unwrap();
        assert_eq!(texts[0].channels, ["Channel 1"]);
        assert!(listed_rows_at(&conn, NOW + 210 * 60).is_empty());
    }

    /// Ticket 21's ended airings stay in the panel but are never the best
    /// channel while another still airs the match (SPEC 8.2).
    #[test]
    fn an_ended_airing_is_not_the_best_channel() {
        let (_dir, conn) = listed_hub_with(
            &[
                (1, 0, 60, "Northwind Rovers v Juniper Athletic"),
                (2, 0, 120, "Northwind Rovers v Juniper Athletic"),
            ],
            "Football",
            &[(0, &["Northwind Rovers"], &["Juniper Athletic"])],
        );
        let at = NOW + 90 * 60;
        let (channels, n) = store::listed_channels(&conn, "p", at, "fake:cup\t1", 8).unwrap();
        let names: Vec<&str> = channels.iter().map(|c| c.name.as_str()).collect();
        assert_eq!((n, names), (2, vec!["Channel 2", "Channel 1"]));
    }

    /// Ticket 21: an event channel's slot from 2 h after the start, titled
    /// live, is not the match.
    #[test]
    fn a_late_event_channel_slot_is_not_the_match() {
        let (_dir, conn) = listed_hub_with(
            &[
                (1, 0, 120, "Northwind Rovers v Juniper Athletic"),
                (2, 120, 360, "LIVE: Northwind Rovers v Juniper Athletic"),
            ],
            "Football",
            &[(0, &["Northwind Rovers"], &["Juniper Athletic"])],
        );
        let (channels, n) = store::listed_channels(&conn, "p", NOW, "fake:cup\t1", 8).unwrap();
        assert_eq!((n, channels[0].name.as_str()), (1, "Channel 1"));
        assert!(listed_rows_at(&conn, NOW + 135 * 60).is_empty());
    }

    /// Ticket 21: one side named exactly with the other another listed
    /// event's team is neither match; with the other spelled otherwise it
    /// is the match, as before.
    #[test]
    fn one_side_named_and_another_listed_team_is_no_match() {
        let (_dir, conn) = listed_hub_with(
            &[
                (1, 0, 120, "Northwind Rovers v Harbour Town"),
                (2, 0, 120, "Northwind Rovers v J. Athletic"),
            ],
            "Football",
            &[
                (0, &["Northwind Rovers"], &["Juniper Athletic"]),
                (0, &["Harbour Town"], &["Summit City"]),
            ],
        );
        let (channels, n) = store::listed_channels(&conn, "p", NOW, "fake:cup\t1", 8).unwrap();
        assert_eq!((n, channels[0].name.as_str()), (1, "Channel 2"));
        let (_, n) = store::listed_channels(&conn, "p", NOW, "fake:cup\t2", 8).unwrap();
        assert_eq!(n, 0);
        assert_eq!(listed_rows_at(&conn, NOW), [(0, 135, 1)]);
    }

    /// Ticket 21: each sport's row ends at its own length; a sport with
    /// none at `MATCH_LENGTH`.
    #[test]
    fn listed_rows_end_at_their_sport_length() {
        for (sport, minutes) in [
            ("Football", 135),
            ("Basketball", 150),
            ("Ice hockey", 165),
            ("Baseball", 195),
            ("American football", 210),
            ("Rugby", store::MATCH_LENGTH / 60),
        ] {
            let (_dir, conn) = listed_hub_with(
                &[(1, 0, 360, "Northwind Rovers v Juniper Athletic")],
                sport,
                &[(0, &["Northwind Rovers"], &["Juniper Athletic"])],
            );
            assert_eq!(listed_rows_at(&conn, NOW), [(0, minutes, 1)], "{sport}");
            let end = NOW + minutes * 60;
            assert_eq!(listed_rows_at(&conn, end - 60).len(), 1, "{sport}");
            assert!(listed_rows_at(&conn, end).is_empty(), "{sport}");
        }
    }

    /// Ticket 16: a guide match between other sides, in a followed
    /// competition's words, is not a row of the schedule-first hub.
    #[test]
    fn a_guide_match_not_listed_is_no_row() {
        let (_dir, conn) = listed_hub(
            &[(1, 2, "Coast League: Harbour Town v Summit")],
            2,
            &["Northwind Rovers"],
            &["Juniper Athletic"],
        );
        assert!(listed_rows(&conn).is_empty());
        assert_eq!(
            store::listed_count(&conn, "p", NOW, NOW + 48 * 3600, None).unwrap(),
            0
        );
        let texts = store::listed_texts(
            &conn,
            "p",
            NOW,
            NOW + 48 * 3600,
            &std::collections::HashMap::new(),
        )
        .unwrap();
        assert!(texts.is_empty());
        // The guide-first hub has it.
        assert_eq!(
            store::fixtures(&conn, "p", NOW, NOW + 48 * 3600, None, 0, 10)
                .unwrap()
                .len(),
            1
        );
    }

    /// Ticket 16: categories marked sport (ticket 10) leave the
    /// schedule-first hub alone; the guide-first hub still uses them.
    #[test]
    fn listed_rows_ignore_marked_categories() {
        let (_dir, conn) = listed_hub(
            &[(1, 0, "Northwind Rovers v Juniper Athletic")],
            0,
            &["Northwind Rovers"],
            &["Juniper Athletic"],
        );
        conn.execute_batch(
            "INSERT INTO category (provider_id, kind, category_id, name, sort)
                 VALUES ('p', 'live', 'sport', 'Sport', 0);",
        )
        .unwrap();
        assert!(store::toggle_sport(&conn, "p", "sport").unwrap());
        let until = NOW + 48 * 3600;
        assert_eq!(listed_rows(&conn).len(), 1);
        assert_eq!(
            store::listed_count(&conn, "p", NOW, until, None).unwrap(),
            1
        );
        let (channels, n) = store::listed_channels(&conn, "p", NOW, "fake:cup\t1", 8).unwrap();
        assert_eq!((channels.len(), n), (1, 1));
        let names = std::collections::HashMap::new();
        let texts = store::listed_texts(&conn, "p", NOW, until, &names).unwrap();
        assert_eq!(texts[0].channels, ["Channel 1"]);
        assert!(
            store::fixtures(&conn, "p", NOW, until, None, 0, 10)
                .unwrap()
                .is_empty()
        );
    }

    /// Ticket 16: both sides named beat one, and the filter's texts carry
    /// the row's channels and competition name.
    #[test]
    fn listed_texts_carry_channels_and_competition() {
        let (_dir, conn) = listed_hub(
            &[
                (1, 0, "Northwind Rovers v Juniper Athletic"),
                (3, 0, "Cup: Northwind v Juniper Athletic"),
            ],
            0,
            &["Northwind Rovers", "Northwind"],
            &["Juniper Athletic"],
        );
        let names =
            std::collections::HashMap::from([("fake:cup".to_string(), "Harbour Cup".to_string())]);
        let texts = store::listed_texts(&conn, "p", NOW, NOW + 48 * 3600, &names).unwrap();
        assert_eq!(texts.len(), 1);
        assert_eq!(texts[0].channels, ["Channel 1", "Channel 3"]);
        assert_eq!(texts[0].competition.as_deref(), Some("Harbour Cup"));
        assert_eq!(listed_rows(&conn)[0].2, 2);
    }

    /// The sports hub's window (ticket 04): live and 48 h ahead, ended
    /// rows out, fixtures only on hidden channels out, in start order, the
    /// best channel a favourite, then the provider's order.
    #[test]
    fn hub_window_leaves_out_ended_and_hidden() {
        let (_dir, mut conn) = db();
        let chans: Vec<String> = (1..=5)
            .map(|id| {
                let cat = if id == 5 { 2 } else { 1 };
                format!(
                    r#"{{"stream_id":{id},"name":"Channel {id}","category_id":"{cat}","epg_channel_id":"e{id}"}}"#
                )
            })
            .collect();
        import(&mut conn, format!("[{}]", chans.join(",")).as_bytes()).unwrap();
        // Category 2 hidden, channel 3 hidden by a rule.
        let hidden = conn
            .execute(
                "UPDATE category SET shown = 0 WHERE provider_id = 'p' AND category_id = '2'",
                [],
            )
            .unwrap();
        assert_eq!(hidden, 1);
        store::toggle_channel_rule(&mut conn, "p", "channel 3").unwrap();
        let progs = [
            (1, -3, "Old v Gone"),
            (1, -1, "Live v Now"),
            (2, -1, "Live vs Now"),
            (3, 1, "Cup: North v South"),
            (4, 1, "Cup: North v South"),
            (3, 2, "Hidden v Only"),
            (5, 3, "Category v Hidden"),
            // An earlier airing on a hidden channel hides no row (milestone
            // review): by a rule, then by its category.
            (3, 5, "Rule v Early"),
            (1, 6, "Rule v Early"),
            (5, 9, "Cat v Early"),
            (4, 10, "Cat v Early"),
            (1, 47, "Late v Kick"),
            (1, 49, "Too v Far"),
        ];
        let body: String = progs
            .iter()
            .map(|(ch, at, title)| {
                let start = NOW + at * 3600;
                format!(
                    r#"<programme start="{}" stop="{}" channel="e{ch}"><title>{title}</title></programme>"#,
                    xmltv_stamp(start, 0),
                    xmltv_stamp(start + 7200, 0),
                )
            })
            .collect();
        epg_import(&mut conn, format!("<tv>{body}</tv>").as_bytes()).unwrap();
        let until = NOW + 48 * 3600;
        let hub = |conn: &Connection| -> Vec<(i64, String, i64, String)> {
            store::fixtures(conn, "p", NOW, until, None, 0, 10)
                .unwrap()
                .into_iter()
                .map(|r| (r.start - NOW, r.key, r.channels, r.best.name))
                .collect()
        };
        let row =
            |h: i64, key: &str, n: i64, ch: &str| (h * 3600, key.to_string(), n, ch.to_string());
        assert_eq!(
            hub(&conn),
            [
                row(-1, "live v now", 2, "Channel 1"),
                row(1, "north v south", 1, "Channel 4"),
                row(6, "early v rule", 1, "Channel 1"),
                row(10, "cat v early", 1, "Channel 4"),
                row(47, "kick v late", 1, "Channel 1"),
            ]
        );
        assert_eq!(
            store::fixture_count(&conn, "p", NOW, until, None).unwrap(),
            5
        );

        // A favourite comes first.
        store::toggle_favourite(&conn, "p", Kind::Live, 2).unwrap();
        assert_eq!(hub(&conn)[0], row(-1, "live v now", 2, "Channel 2"));
        // The detail panel's list, in the same order, with each guide.
        let carrying: Vec<(String, String)> =
            store::fixture_channels(&conn, "p", NOW, (NOW - 3600, NOW + 3600, "live v now"), 8)
                .unwrap()
                .0
                .into_iter()
                .map(|c| (c.name, c.guide_id))
                .collect();
        assert_eq!(
            carrying,
            [
                ("Channel 2".to_string(), "e2".to_string()),
                ("Channel 1".to_string(), "e1".to_string())
            ]
        );

        // A row's place, and a page after a held one or skipping ahead.
        let first = hub(&conn).remove(0);
        let second = (NOW + 3600, "north v south");
        assert_eq!(
            store::fixture_count(&conn, "p", NOW, until, Some(second)).unwrap(),
            1
        );
        let page = |after, skip| {
            store::fixtures(&conn, "p", NOW, until, after, skip, 1)
                .unwrap()
                .into_iter()
                .map(|r| r.key)
                .collect::<Vec<_>>()
        };
        assert_eq!(
            page(Some((NOW + first.0, first.1.as_str())), 0),
            ["north v south"]
        );
        assert_eq!(page(None, 4), ["kick v late"]);
        assert_eq!(
            page(Some((NOW + first.0, first.1.as_str())), 3),
            ["kick v late"]
        );
        assert!(page(None, 5).is_empty());
    }

    /// Ticket 22: live rows first, latest start first, at one start in
    /// reverse key order, then the rows to come by start. Pages of 1, read after
    /// the row before or skipping ahead, read each row once, and a row's
    /// place counts the rows before it. A match that goes live between two
    /// reads moves to the top.
    #[test]
    fn hub_live_rows_newest_first() {
        let (_dir, mut conn) = db();
        let chans: Vec<String> = (1..=5)
            .map(|id| {
                format!(
                    r#"{{"stream_id":{id},"name":"Channel {id}","category_id":"1","epg_channel_id":"e{id}"}}"#
                )
            })
            .collect();
        import(&mut conn, format!("[{}]", chans.join(",")).as_bytes()).unwrap();
        // Minutes from now.
        let progs = [
            (1, -80, "Early v Live"),
            (2, -10, "Late v Live"),
            (5, -10, "Same v Start"),
            (3, 60, "Hour v Away"),
            (4, 30, "Half v Hour"),
        ];
        let body: String = progs
            .iter()
            .map(|(ch, at, title)| {
                let start = NOW + at * 60;
                format!(
                    r#"<programme start="{}" stop="{}" channel="e{ch}"><title>{title}</title></programme>"#,
                    xmltv_stamp(start, 0),
                    xmltv_stamp(start + 7200, 0),
                )
            })
            .collect();
        epg_import(&mut conn, format!("<tv>{body}</tv>").as_bytes()).unwrap();
        let until = NOW + 48 * 3600;
        let page = |now: i64, after: Option<&store::FixtureRow>, skip, limit| {
            store::fixtures(
                &conn,
                "p",
                now,
                until,
                after.map(|r| (r.start, r.key.as_str())),
                skip,
                limit,
            )
            .unwrap()
        };
        let keys = |rows: &[store::FixtureRow]| -> Vec<String> {
            rows.iter().map(|r| r.key.clone()).collect()
        };
        let all = page(NOW, None, 0, 10);
        assert_eq!(
            keys(&all),
            [
                "same v start",
                "late v live",
                "early v live",
                "half v hour",
                "away v hour"
            ]
        );
        // After each row, and skipping 0 to 3 from the top or a row.
        let mut paged = Vec::new();
        while let Some(r) = page(NOW, paged.last(), 0, 1).pop() {
            paged.push(r);
        }
        assert_eq!(paged, all);
        for skip in 0..5 {
            assert_eq!(page(NOW, None, skip, 1), all[skip..=skip]);
            assert!(page(NOW, None, 5, 1).is_empty());
            for (n, r) in all.iter().enumerate() {
                let want = all.get(n + 1 + skip).map(|r| r.key.clone());
                assert_eq!(page(NOW, Some(r), skip, 1).pop().map(|r| r.key), want);
            }
        }
        for (n, r) in all.iter().enumerate() {
            assert_eq!(
                store::fixture_count(&conn, "p", NOW, until, Some((r.start, &r.key))).unwrap(),
                n
            );
        }
        // At 30 min, the half-hour match has just gone live: it is first,
        // its place 0.
        let later = NOW + 30 * 60;
        assert_eq!(
            keys(&page(later, None, 0, 10)),
            [
                "half v hour",
                "same v start",
                "late v live",
                "early v live",
                "away v hour"
            ]
        );
        let half = &all[3];
        assert_eq!(
            store::fixture_count(&conn, "p", later, until, Some((half.start, &half.key))).unwrap(),
            0
        );
    }

    /// Sport categories (ticket 10): with none marked the hub lists every
    /// category's fixtures; with some, only those on their channels, and a
    /// match on two channels keeps the marked one alone, even when the
    /// other airs it first. Counted and paged
    /// over those rows. The marks survive an import that renames, reorders
    /// or renumbers the categories.
    #[test]
    fn hub_lists_only_marked_sport_categories() {
        let (_dir, mut conn) = db();
        let channels = |conn: &mut Connection, cats: &[(&str, &str)], of: [&str; 4]| {
            let cats: Vec<(String, String)> = cats
                .iter()
                .map(|(id, name)| (id.to_string(), name.to_string()))
                .collect();
            let chans: Vec<String> = (1..=4)
                .map(|id| {
                    format!(
                        r#"{{"stream_id":{id},"name":"Channel {id}","category_id":"{}","epg_channel_id":"e{id}"}}"#,
                        of[id - 1]
                    )
                })
                .collect();
            let body = format!("[{}]", chans.join(","));
            write_channels(conn, ("p", "Provider"), &cats, body.as_bytes(), "ts", NOW).unwrap();
        };
        let cats = [("1", "Talk"), ("2", "Sport"), ("3", "Ice Hockey")];
        channels(&mut conn, &cats, ["1", "2", "2", "3"]);
        let progs = [
            (1, 1, "Court v Case"),
            (1, 2, "North v South"),
            (2, 2, "North v South"),
            (3, 3, "East v West"),
            // An hour earlier on an unmarked channel: with marks it hides
            // no row (review).
            (4, 2, "East v West"),
            (4, 4, "Up v Down"),
        ];
        let body: String = progs
            .iter()
            .map(|(ch, at, title)| {
                let start = NOW + at * 3600;
                format!(
                    r#"<programme start="{}" stop="{}" channel="e{ch}"><title>{title}</title></programme>"#,
                    xmltv_stamp(start, 0),
                    xmltv_stamp(start + 7200, 0),
                )
            })
            .collect();
        epg_import(&mut conn, format!("<tv>{body}</tv>").as_bytes()).unwrap();
        let until = NOW + 48 * 3600;
        let hub = |conn: &Connection| -> Vec<(String, i64, String)> {
            store::fixtures(conn, "p", NOW, until, None, 0, 10)
                .unwrap()
                .into_iter()
                .map(|r| (r.key, r.channels, r.best.name))
                .collect()
        };
        let row = |key: &str, n: i64, ch: &str| (key.to_string(), n, ch.to_string());
        let count = |conn: &Connection| store::fixture_count(conn, "p", NOW, until, None).unwrap();
        let every = [
            row("case v court", 1, "Channel 1"),
            row("east v west", 2, "Channel 4"),
            row("north v south", 2, "Channel 1"),
            row("down v up", 1, "Channel 4"),
        ];
        assert_eq!(hub(&conn), every);
        assert!(!store::any_sport(&conn, "p").unwrap());

        assert!(store::toggle_sport(&conn, "p", "2").unwrap());
        assert!(store::any_sport(&conn, "p").unwrap());
        let marked = [
            row("north v south", 1, "Channel 2"),
            row("east v west", 1, "Channel 3"),
        ];
        assert_eq!(hub(&conn), marked);
        assert_eq!(count(&conn), 2);
        let north = (NOW + 2 * 3600, "north v south");
        assert_eq!(
            store::fixture_count(&conn, "p", NOW, until, Some(north)).unwrap(),
            0
        );
        let page = |after, skip| {
            store::fixtures(&conn, "p", NOW, until, after, skip, 1)
                .unwrap()
                .into_iter()
                .map(|r| r.key)
                .collect::<Vec<_>>()
        };
        assert_eq!(page(None, 1), ["east v west"]);
        assert_eq!(page(Some(north), 0), ["east v west"]);
        assert!(page(None, 2).is_empty());
        let carrying: Vec<String> =
            store::fixture_channels(&conn, "p", NOW, (north.0, north.0 + 7200, north.1), 8)
                .unwrap()
                .0
                .into_iter()
                .map(|c| c.name)
                .collect();
        assert_eq!(carrying, ["Channel 2"]);

        // Renamed and reordered, then renumbered: the mark follows.
        channels(
            &mut conn,
            &[("3", "Ice Hockey"), ("2", "SPORT"), ("1", "Talk")],
            ["1", "2", "2", "3"],
        );
        assert_eq!(hub(&conn), marked);
        channels(
            &mut conn,
            &[("1", "Talk"), ("20", "Sport"), ("3", "Ice Hockey")],
            ["1", "20", "20", "3"],
        );
        assert_eq!(hub(&conn), marked);
        let sport: Vec<String> =
            store::managed_categories(&conn, "p", Kind::Live, store::Order::Provider)
                .unwrap()
                .into_iter()
                .filter(|c| c.sport)
                .map(|c| c.id)
                .collect();
        assert_eq!(sport, ["20"]);

        // Unmarked again, every category lists.
        assert!(!store::toggle_sport(&conn, "p", "20").unwrap());
        assert_eq!(hub(&conn), every);
        assert_eq!(count(&conn), 4);
    }

    /// A dated title in one slot, such as a replay days later, is not an
    /// event channel's run: its row is the programme, as in ticket 04.
    #[test]
    fn a_dated_fixture_in_one_slot_is_its_programme() {
        let (_dir, mut conn) = db();
        import(
            &mut conn,
            &br#"[{"stream_id":1,"name":"Channel 1","category_id":"1","epg_channel_id":"e1"}]"#[..],
        )
        .unwrap();
        let start = NOW + 3600;
        let body = format!(
            r#"<tv><programme start="{}" stop="{}" channel="e1"><title>Coastal League: Juniper v Summit Nov 10 7:30 PM ET</title></programme></tv>"#,
            xmltv_stamp(start, 0),
            xmltv_stamp(start + 5400, 0)
        );
        epg_import(&mut conn, body.as_bytes()).unwrap();
        let rows: Vec<(i64, i64)> = store::fixtures(&conn, "p", NOW, NOW + 48 * 3600, None, 0, 10)
            .unwrap()
            .into_iter()
            .map(|r| (r.start, r.stop))
            .collect();
        assert_eq!(rows, [(start, start + 5400)]);
    }

    /// One hub row per match (ticket 07): an event channel's back-to-back
    /// run of a fixture is one row at its title's kick-off, `LIVE` from
    /// it and gone 2 h after; a run without one is a row at its last
    /// slot; the same match on two event channels is one row; a fixture
    /// on an ordinary channel is as before. Counted and paged as one.
    #[test]
    fn hub_has_one_row_per_match() {
        let (_dir, mut conn) = db();
        let chans: Vec<String> = (1..=7)
            .map(|id| {
                format!(
                    r#"{{"stream_id":{id},"name":"Channel {id}","category_id":"1","epg_channel_id":"e{id}"}}"#
                )
            })
            .collect();
        import(&mut conn, format!("[{}]", chans.join(",")).as_bytes()).unwrap();
        // NOW is 2023-11-14 22:13 UTC, 17:13 in New York (EST, UTC-5).
        let day = 1_699_920_000; // 2023-11-14 00:00 UTC
        let run = |ch: i64, from: i64, slots: i64, title: &str| {
            (0..slots)
                .map(|i| {
                    (
                        ch,
                        from + i * 7200,
                        from + (i + 1) * 7200,
                        title.to_string(),
                    )
                })
                .collect::<Vec<_>>()
        };
        let mut progs = Vec::new();
        // Five slots from 18:00 UTC, the match at 19:45 New York, 00:45 UTC.
        progs.extend(run(
            1,
            day + 18 * 3600,
            5,
            "Event 1 | Northwind v Juniper (2023-11-14 19:45:00)",
        ));
        // No time: its last slot, 00:00 UTC.
        progs.extend(run(2, day + 18 * 3600, 4, "Event 2 | Harbour v Summit"));
        // One match on two event channels, at 12:00 New York, 17:00 UTC.
        let both = "Coastal Cup: Northwind @ Harbour (2023-11-15 12:00:00)";
        progs.extend(run(3, day + 16 * 3600, 3, both));
        progs.extend(run(4, day + 20 * 3600, 6, both));
        // An ordinary channel's fixture, one slot of 90 min.
        progs.push((
            5,
            NOW + 3600,
            NOW + 3600 + 5400,
            "Coastal League: Juniper v Summit".into(),
        ));
        // Played four days ago, and in a week: out of the window.
        progs.extend(run(
            6,
            day + 18 * 3600,
            3,
            "Event 6 | Old v Gone (2023-11-10 20:00:00)",
        ));
        progs.extend(run(
            7,
            day + 18 * 3600,
            3,
            "Event 7 | Far v Off (2023-11-21 20:00:00)",
        ));
        let body: String = progs
            .iter()
            .map(|(ch, start, stop, title)| {
                format!(
                    r#"<programme start="{}" stop="{}" channel="e{ch}"><title>{title}</title></programme>"#,
                    xmltv_stamp(*start, 0),
                    xmltv_stamp(*stop, 0),
                )
            })
            .collect();
        epg_import(&mut conn, format!("<tv>{body}</tv>").as_bytes()).unwrap();

        let kickoff = day + 24 * 3600 + 45 * 60;
        let hub = |now: i64| -> Vec<(i64, i64, String, i64)> {
            store::fixtures(&conn, "p", now, now + 48 * 3600, None, 0, 10)
                .unwrap()
                .into_iter()
                .map(|r| (r.start, r.stop, r.best.name, r.channels))
                .collect()
        };
        let row = |start: i64, stop: i64, ch: &str, n: i64| (start, stop, ch.to_string(), n);
        assert_eq!(
            hub(NOW),
            [
                row(NOW + 3600, NOW + 3600 + 5400, "Channel 5", 1),
                row(day + 24 * 3600, day + 26 * 3600, "Channel 2", 1),
                row(kickoff, kickoff + 7200, "Channel 1", 1),
                row(day + 41 * 3600, day + 43 * 3600, "Channel 3", 2),
            ]
        );
        // Not live while its slots air before the match; live from it.
        assert!(hub(kickoff - 60).iter().any(|r| r.0 == kickoff));
        assert!(hub(kickoff + 60).iter().any(|r| r.0 == kickoff));
        // Gone once the match has ended, though a slot still airs.
        assert!(!hub(kickoff + 7200).iter().any(|r| r.0 == kickoff));
        assert!(kickoff + 7200 < day + 28 * 3600);

        // The panel's description is the carrying channel's last slot.
        let carrying = store::fixture_channels(
            &conn,
            "p",
            NOW,
            (
                day + 41 * 3600,
                day + 43 * 3600,
                &store::fixtures(&conn, "p", NOW, NOW + 48 * 3600, None, 3, 1).unwrap()[0].key,
            ),
            8,
        )
        .unwrap()
        .0;
        assert_eq!(
            carrying
                .iter()
                .map(|c| (c.name.as_str(), c.slot))
                .collect::<Vec<_>>(),
            [
                ("Channel 3", day + 20 * 3600),
                ("Channel 4", day + 30 * 3600)
            ]
        );

        // Counted and paged as rows, not slots.
        let until = NOW + 48 * 3600;
        assert_eq!(
            store::fixture_count(&conn, "p", NOW, until, None).unwrap(),
            4
        );
        let rows = store::fixtures(&conn, "p", NOW, until, None, 0, 10).unwrap();
        let third = (rows[2].start, rows[2].key.as_str());
        assert_eq!(
            store::fixture_count(&conn, "p", NOW, until, Some(third)).unwrap(),
            2
        );
        let page = |after: Option<(i64, &str)>, skip| {
            store::fixtures(&conn, "p", NOW, until, after, skip, 1)
                .unwrap()
                .into_iter()
                .map(|r| r.start)
                .collect::<Vec<_>>()
        };
        assert_eq!(page(Some(third), 0), [day + 41 * 3600]);
        assert_eq!(page(None, 2), [kickoff]);
        assert!(page(None, 4).is_empty());
    }

    /// One hub row per match across its airings (ticket 09): the same
    /// match under two competitions at one time is one row; a match aired
    /// again later is one row at its earliest airing, gone when that ends,
    /// with an airing beside it listed and its reruns not; replays and
    /// highlights are no row, and do not make the match a rerun; the same
    /// teams with title kick-offs a day apart are two matches. Counted
    /// and paged as rows.
    #[test]
    fn hub_has_one_row_per_match_across_airings() {
        let (_dir, mut conn) = db();
        let chans: Vec<String> = (1..=6)
            .map(|id| {
                format!(
                    r#"{{"stream_id":{id},"name":"Channel {id}","category_id":"1","epg_channel_id":"e{id}"}}"#
                )
            })
            .collect();
        import(&mut conn, format!("[{}]", chans.join(",")).as_bytes()).unwrap();
        let m = |minutes: i64| NOW + minutes * 60;
        // NOW is 2023-11-14 22:13 UTC; these kick-offs are 12:00 in New
        // York (17:00 UTC) on the 15th and the 16th.
        let day = 1_699_920_000;
        let (bay1, bay2) = (day + 41 * 3600, day + 65 * 3600);
        let progs = [
            (1, m(60), "Coastal Cup: Northwind v Juniper"),
            (2, m(60), "Coastal Cup - Final: Northwind vs Juniper"),
            (3, m(180), "Harbour v Summit"),
            (5, m(210), "League: Harbour v Summit"),
            // A second airing beside it on the same channel.
            (5, m(270), "Harbour v Summit"),
            (4, m(480), "Harbour v Summit"),
            (3, m(1020), "Harbour v Summit"),
            (6, m(120), "Replay: Quarry v Ridge"),
            (6, m(240), "Quarry v Ridge (Highlights)"),
            (6, m(360), "HL: Quarry v Ridge"),
            (6, m(600), "2022: Quarry v Ridge"),
            (1, m(720), "Quarry v Ridge"),
            (2, bay1, "Bay v Cove (2023-11-15 12:00:00)"),
            (2, bay2, "Bay v Cove (2023-11-16 12:00:00)"),
        ];
        let body: String = progs
            .iter()
            .map(|(ch, start, title)| {
                format!(
                    r#"<programme start="{}" stop="{}" channel="e{ch}"><title>{title}</title></programme>"#,
                    xmltv_stamp(*start, 0),
                    xmltv_stamp(start + 7200, 0),
                )
            })
            .collect();
        epg_import(&mut conn, format!("<tv>{body}</tv>").as_bytes()).unwrap();
        let hub = |now: i64| -> Vec<(i64, String, i64)> {
            store::fixtures(&conn, "p", now, now + 48 * 3600, None, 0, 10)
                .unwrap()
                .into_iter()
                .map(|r| (r.start, r.key, r.channels))
                .collect()
        };
        let row = |start: i64, key: &str, n: i64| (start, key.to_string(), n);
        assert_eq!(
            hub(NOW),
            [
                row(m(60), "juniper v northwind", 2),
                row(m(180), "harbour v summit", 2),
                row(m(720), "quarry v ridge", 1),
                row(bay1, "bay v cove", 1),
                row(bay2, "bay v cove", 1),
            ]
        );

        // The panel: the earliest airing and the one beside it, each at
        // its time; the next first until both air, then a favourite.
        store::toggle_favourite(&conn, "p", Kind::Live, 5).unwrap();
        let airings = |now: i64| -> Vec<(String, i64)> {
            store::fixture_channels(&conn, "p", now, (m(180), m(300), "harbour v summit"), 8)
                .unwrap()
                .0
                .into_iter()
                .map(|c| (c.name, c.start))
                .collect()
        };
        assert_eq!(
            airings(NOW),
            [("Channel 3".into(), m(180)), ("Channel 5".into(), m(210))]
        );
        assert_eq!(
            airings(m(225)),
            [("Channel 5".into(), m(210)), ("Channel 3".into(), m(180))]
        );
        // A channel with two airings shows its earliest, and that one's
        // slot (for the description), not the other's.
        let (five, _) =
            store::fixture_channels(&conn, "p", NOW, (m(180), m(300), "harbour v summit"), 8)
                .unwrap();
        assert!(five.iter().all(|c| c.slot == c.start), "{five:?}");
        // Once the earliest airing ends the match leaves: the later ones
        // are reruns.
        assert!(!hub(m(301)).iter().any(|r| r.1 == "harbour v summit"));

        // Counted and paged as rows.
        let until = NOW + 48 * 3600;
        assert_eq!(
            store::fixture_count(&conn, "p", NOW, until, None).unwrap(),
            5
        );
        assert_eq!(
            store::fixture_count(&conn, "p", NOW, until, Some((bay1, "bay v cove"))).unwrap(),
            3
        );
        let page = |after: Option<(i64, &str)>, skip| {
            store::fixtures(&conn, "p", NOW, until, after, skip, 1)
                .unwrap()
                .into_iter()
                .map(|r| r.start)
                .collect::<Vec<_>>()
        };
        assert_eq!(page(None, 3), [bay1]);
        assert_eq!(page(Some((m(180), "harbour v summit")), 0), [m(720)]);
        assert_eq!(page(Some((m(180), "harbour v summit")), 2), [bay2]);
        assert!(page(None, 5).is_empty());
    }

    /// Accents and filler words (ticket 09, the user's check): an
    /// accented and a plain spelling at one time are one row, and a rerun
    /// under another spelling is not a row.
    #[test]
    fn hub_folds_accents_and_fillers() {
        let (_dir, mut conn) = db();
        let chans: Vec<String> = (1..=3)
            .map(|id| {
                format!(
                    r#"{{"stream_id":{id},"name":"Channel {id}","category_id":"1","epg_channel_id":"e{id}"}}"#
                )
            })
            .collect();
        import(&mut conn, format!("[{}]", chans.join(",")).as_bytes()).unwrap();
        let m = |minutes: i64| NOW + minutes * 60;
        let progs = [
            (1, m(60), "Northwind Atletico de Coast v Harbour City"),
            (2, m(60), "Cup: Northwind Atlético de Coast v Harbour City"),
            (3, m(300), "Northwind Atlético Coast v Harbour City"),
        ];
        let body: String = progs
            .iter()
            .map(|(ch, start, title)| {
                format!(
                    r#"<programme start="{}" stop="{}" channel="e{ch}"><title>{title}</title></programme>"#,
                    xmltv_stamp(*start, 0),
                    xmltv_stamp(start + 7200, 0),
                )
            })
            .collect();
        epg_import(&mut conn, format!("<tv>{body}</tv>").as_bytes()).unwrap();
        let hub = |now: i64| -> Vec<(i64, String, i64)> {
            store::fixtures(&conn, "p", now, now + 48 * 3600, None, 0, 10)
                .unwrap()
                .into_iter()
                .map(|r| (r.start, r.key, r.channels))
                .collect()
        };
        assert_eq!(
            hub(NOW),
            [(
                m(60),
                "harbour city v northwind atletico coast".to_string(),
                2
            )]
        );
        // Once the live airing ends, the rerun is not a row.
        assert!(hub(m(181)).is_empty());
    }

    /// Channels `ch0.uk` .. for the fixture benchmarks, each with a guide.
    fn bench_channels(conn: &mut Connection, n: usize) {
        let ids: Vec<String> = (0..n).map(|i| format!("ch{i}.uk")).collect();
        let list: Vec<(i64, &str, i64)> =
            (0..).zip(&ids).map(|(i, id)| (i, id.as_str(), 0)).collect();
        import(conn, archive_channels(&list).as_bytes()).unwrap();
    }

    const BENCH_CHANNELS: usize = 15_000;

    /// Sports hub ticket 03, for `docs/perf/sports-hub.md`: a guide of
    /// 15k channels (about 1.1M programmes kept, 11 % fixtures) from the
    /// body to the commit, three times, and the detection alone:
    /// `cargo test --release fixture_import_time -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn fixture_import_time() {
        let (_dir, mut conn) = db();
        bench_channels(&mut conn, BENCH_CHANNELS);
        for _ in 0..3 {
            let t = std::time::Instant::now();
            let n = epg_import(&mut conn, Xmltv::new(BENCH_CHANNELS).with_fixtures()).unwrap();
            eprintln!("{n} programmes in {} ms", t.elapsed().as_millis());
        }
        let titles: Vec<String> = conn
            .prepare("SELECT title FROM programme")
            .unwrap()
            .query_map([], |r| r.get(0))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        let t = std::time::Instant::now();
        let found = titles
            .iter()
            .filter(|t| crate::fixture::detect(t, NOW).is_some())
            .count();
        eprintln!(
            "detect: {found} fixtures in {} titles, {} ms",
            titles.len(),
            t.elapsed().as_millis()
        );
    }

    /// Sports hub ticket 16, for `docs/perf/sports-hub.md`: the stress
    /// guide above, sides in letters, with 400 listed events made from
    /// fixtures spread over the window (a sixth with one side respelled),
    /// in three competitions of three sports, so the rows are in sections
    /// (ticket 19), and darts followed from the guide (ticket 17);
    /// the match, and the
    /// schedule-first hub read by pages of 100, three times:
    /// `cargo test --release listed_read_time -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn listed_read_time() {
        let (_dir, mut conn) = db();
        bench_channels(&mut conn, BENCH_CHANNELS);
        epg_import(
            &mut conn,
            Xmltv::new(BENCH_CHANNELS).with_fixtures().lettered(),
        )
        .unwrap();
        let until = NOW + 48 * 3600;
        let pairs: Vec<(String, i64)> = conn
            .prepare(
                "SELECT DISTINCT fixture, kickoff FROM programme
                 WHERE fixture LIKE '% v %' AND kickoff >= ?1 AND kickoff < ?2
                 ORDER BY kickoff, fixture",
            )
            .unwrap()
            .query_map([NOW, until], |r| Ok((r.get(0)?, r.get(1)?)))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        // 400 spread over the window, as followed competitions would be.
        let step = (pairs.len() / 400).max(1);
        let pairs: Vec<(String, i64)> = pairs.into_iter().step_by(step).take(400).collect();
        let events: Vec<crate::schedule::Event> = pairs
            .iter()
            .enumerate()
            .map(|(i, (key, kickoff))| {
                let (a, b) = key.split_once(" v ").unwrap();
                let home = if i % 6 == 0 {
                    format!("{a} x")
                } else {
                    a.to_owned()
                };
                crate::schedule::Event {
                    id: i.to_string(),
                    start: kickoff + 600,
                    title: key.clone(),
                    home: vec![home],
                    away: vec![b.to_owned()],
                }
            })
            .collect();
        for (n, (follow, sport)) in [
            ("fake:cup", "Football"),
            ("fake:hoops", "Basketball"),
            ("fake:ice", "Ice hockey"),
        ]
        .into_iter()
        .enumerate()
        {
            let listing = crate::schedule::Listing {
                name: None,
                short: None,
                events: events
                    .iter()
                    .enumerate()
                    .filter(|(i, _)| i % 3 == n)
                    .map(|(_, e)| e.clone())
                    .collect(),
            };
            let url = format!("fake://{follow}");
            store::save_listing(&conn, follow, sport, &url, &listing, NOW).unwrap();
        }
        // Ticket 17: a sport followed from the guide, so each match scans
        // the guide's titles for its sessions.
        store::follow_unfetched(
            &conn,
            "guide:darts",
            crate::schedule::source("guide")
                .unwrap()
                .catalogue()
                .first()
                .unwrap(),
        )
        .unwrap();
        let plan: Vec<String> = conn
            .prepare(&format!("EXPLAIN QUERY PLAN {}", store::listed_query()))
            .unwrap()
            .query_map(
                rusqlite::params!["p", NOW, until, 0, "", 0, "", 100, 0],
                |r| r.get(3),
            )
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        eprintln!("plan: {plan:#?}");
        let names = std::collections::HashMap::new();
        for _ in 0..3 {
            let t = std::time::Instant::now();
            let n = store::match_listed(&conn, "p", NOW).unwrap();
            let matched = t.elapsed().as_secs_f64() * 1000.0;
            let t = std::time::Instant::now();
            let count = store::listed_count(&conn, "p", NOW, until, None).unwrap();
            let counted = t.elapsed().as_secs_f64() * 1000.0;
            let (mut pages, mut after) = (Vec::new(), None::<(i64, String, i64, String)>);
            let t = std::time::Instant::now();
            let sections = store::listed_sections(&conn, "p", NOW, until).unwrap();
            let sectioned = t.elapsed().as_secs_f64() * 1000.0;
            loop {
                let p = std::time::Instant::now();
                let page = store::listed_fixtures(
                    &conn,
                    "p",
                    NOW,
                    until,
                    after
                        .as_ref()
                        .map(|(f, sp, s, k)| (*f, sp.as_str(), *s, k.as_str())),
                    0,
                    100,
                    &names,
                )
                .unwrap();
                pages.push(p.elapsed().as_secs_f64() * 1000.0);
                match page.last() {
                    Some(r) => {
                        let sport = r.sport.clone().unwrap();
                        let place = sections.iter().find(|s| s.sport == sport).unwrap().place;
                        after = Some((place, sport, r.start, r.key.clone()))
                    }
                    None => break,
                }
            }
            let t = std::time::Instant::now();
            let texts = store::listed_texts(&conn, "p", NOW, until, &names).unwrap();
            let filter = t.elapsed().as_secs_f64() * 1000.0;
            pages.sort_by(f64::total_cmp);
            eprintln!(
                "match: {n} airings in {matched:.1} ms; {count} rows, counted in {counted:.1} ms; \
                 {} sections in {sectioned:.1} ms; \
                 pages median {:.2} ms, max {:.2} ms; filter texts {} in {filter:.1} ms",
                sections.len(),
                pages[pages.len() / 2],
                pages[pages.len() - 1],
                texts.len()
            );
        }
    }

    /// Sports hub ticket 22: the guide-first hub read by pages of 100
    /// while every fixture of a slot of the stress guide is live, 7.4k
    /// rows at one kick-off; the jump to the last page, the count, and a
    /// live row's place, as the minute tick reads it, three times:
    /// `cargo test --release fixture_read_live_time -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn fixture_read_live_time() {
        let (_dir, mut conn) = db();
        bench_channels(&mut conn, BENCH_CHANNELS);
        epg_import(&mut conn, Xmltv::new(BENCH_CHANNELS).with_fixtures()).unwrap();
        // Half an hour into the first fixture slot after NOW.
        let now = slot_start(54) + 1800;
        let until = now + 48 * 3600;
        let ms = |t: std::time::Instant| t.elapsed().as_secs_f64() * 1000.0;
        for _ in 0..3 {
            let (mut after, mut pages, mut live) = (None::<(i64, String)>, Vec::new(), 0);
            loop {
                let t = std::time::Instant::now();
                let page = store::fixtures(
                    &conn,
                    "p",
                    now,
                    until,
                    after.as_ref().map(|(s, k)| (*s, k.as_str())),
                    0,
                    100,
                )
                .unwrap();
                pages.push(ms(t));
                live += page.iter().filter(|r| r.start <= now).count();
                let Some(last) = page.last() else { break };
                after = Some((last.start, last.key.clone()));
            }
            pages.sort_by(f64::total_cmp);
            let t = std::time::Instant::now();
            let count = store::fixture_count(&conn, "p", now, until, None).unwrap();
            let counted = ms(t);
            let t = std::time::Instant::now();
            let last = store::fixtures(&conn, "p", now, until, None, count - 100, 100).unwrap();
            let jump = ms(t);
            assert_eq!(last.len(), 100);
            let middle = &store::fixtures(&conn, "p", now, until, None, live / 2, 1).unwrap()[0];
            let t = std::time::Instant::now();
            let place =
                store::fixture_count(&conn, "p", now, until, Some((middle.start, &middle.key)))
                    .unwrap();
            let placed = ms(t);
            assert_eq!(place, live / 2);
            eprintln!(
                "{count} rows, {live} live, {} pages: median {:.2} ms, max {:.2} ms; \
                 count {counted:.1} ms; last page {jump:.1} ms; a live row's place {placed:.1} ms",
                pages.len(),
                pages[pages.len() / 2],
                pages[pages.len() - 1],
            );
        }
    }

    /// Sports hub ticket 03: the hub's window (live and 48 h) read by pages
    /// of 100 from the import above, about 40k rows:
    /// `cargo test --release fixture_read_time -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn fixture_read_time() {
        let (_dir, mut conn) = db();
        bench_channels(&mut conn, BENCH_CHANNELS);
        epg_import(&mut conn, Xmltv::new(BENCH_CHANNELS).with_fixtures()).unwrap();
        let until = NOW + 48 * 3600;
        let plan: Vec<String> = conn
            .prepare(&format!(
                "EXPLAIN QUERY PLAN {}",
                store::fixtures_query(true, false)
            ))
            .unwrap()
            .query_map(rusqlite::params!["p", 0, 1, 0, "", 100, 0], |r| r.get(3))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        eprintln!("plan: {plan:?}");
        for _ in 0..3 {
            let (mut rows, mut pages, mut slowest) = (0, Vec::new(), 0.0f64);
            // Each page's sport icons (ticket 13), told as the rows are built.
            let mut sports = Vec::new();
            let mut after: Option<(i64, String)> = None;
            let t = std::time::Instant::now();
            loop {
                let p = std::time::Instant::now();
                let page = store::fixtures(
                    &conn,
                    "p",
                    NOW,
                    until,
                    after.as_ref().map(|(s, k)| (*s, k.as_str())),
                    0,
                    100,
                )
                .unwrap();
                let ms = p.elapsed().as_secs_f64() * 1000.0;
                slowest = slowest.max(ms);
                pages.push(ms);
                let p = std::time::Instant::now();
                for r in &page {
                    std::hint::black_box(crate::fixture::sport([
                        r.best.category.as_deref().unwrap_or_default(),
                        r.competition.as_deref().unwrap_or_default(),
                        &r.best.name,
                        &r.title,
                    ]));
                }
                sports.push(p.elapsed().as_secs_f64() * 1000.0);
                let Some(last) = page.last() else { break };
                after = Some((last.start, last.key.clone()));
                rows += page.len();
            }
            pages.sort_by(f64::total_cmp);
            sports.sort_by(f64::total_cmp);
            eprintln!(
                "{rows} rows in {} pages, {} ms in all; page median {:.2} ms, max {slowest:.2} ms; \
                 a page's sports median {:.3} ms, max {:.3} ms",
                pages.len(),
                t.elapsed().as_millis(),
                pages[pages.len() / 2],
                sports[sports.len() / 2],
                sports[sports.len() - 1],
            );
            // What opening the hub reads (ticket 04): the count, the first
            // page, and the last page by offset from the top, as `G` does.
            let t = std::time::Instant::now();
            let count = store::fixture_count(&conn, "p", NOW, until, None).unwrap();
            let counted = t.elapsed();
            let t = std::time::Instant::now();
            store::fixtures(&conn, "p", NOW, until, None, 0, 100).unwrap();
            let first = t.elapsed();
            let t = std::time::Instant::now();
            let last = store::fixtures(&conn, "p", NOW, until, None, count - 50, 100).unwrap();
            assert_eq!(last.len(), 50);
            eprintln!(
                "count {count} in {:.1} ms, first page {:.2} ms, last page by offset {:.1} ms",
                counted.as_secs_f64() * 1000.0,
                first.as_secs_f64() * 1000.0,
                t.elapsed().as_secs_f64() * 1000.0,
            );
            // The filter (ticket 06): its texts read on `/`, then a match
            // per keystroke.
            let t = std::time::Instant::now();
            let hub = crate::search::Fixtures::read(&conn, "p", NOW, until).unwrap();
            assert_eq!(hub.rows.len(), count);
            eprint!(
                "filter texts in {:.1} ms;",
                t.elapsed().as_secs_f64() * 1000.0
            );
            let mut search = crate::search::Search::new();
            for query in ["t", "te", "team 9", "league 4 team 27", "channel 1234"] {
                let t = std::time::Instant::now();
                let n = hub.matching(&mut search, query).len();
                let ms = t.elapsed().as_secs_f64() * 1000.0;
                eprint!(" {query:?} {n} in {ms:.1} ms;");
            }
            eprintln!();
        }
    }

    #[test]
    fn epg_reimport_replaces_previous_programmes() {
        let (_dir, mut conn) = db();
        epg_import(&mut conn, Xmltv::new(10)).unwrap();
        let fixture = Xmltv::new(2);
        let expected = fixture.expected();
        epg_import(&mut conn, fixture).unwrap();
        assert_eq!(programmes(&conn), expected as i64);
    }

    #[test]
    fn failed_epg_import_rolls_back() {
        let (_dir, mut conn) = db_with_channels();
        let first = Xmltv::new(3);
        let kept = first.expected() as i64;
        epg_import(&mut conn, first).unwrap();

        let mut full = Vec::new();
        Xmltv::new(50).read_to_end(&mut full).unwrap();
        let mut gz = Vec::new();
        flate2::read::GzEncoder::new(&full[..], flate2::Compression::fast())
            .read_to_end(&mut gz)
            .unwrap();
        let xz = xz(&full);
        let cases: [(&[u8], &str); 7] = [
            // Cut mid-tag or mid-text, depending on where half falls.
            (&full[..full.len() / 2], "invalid XMLTV|incomplete"),
            // Cut exactly after a programme: well-formed so far, but no `</tv>`.
            (&full[..full.len() - "</tv>\n".len()], "incomplete"),
            (&gz[..gz.len() / 2], "interrupted"),
            // xz cut short, or cut just before its last bytes, the index
            // and footer, where the XML may be whole.
            (&xz[..xz.len() / 2], "interrupted"),
            (&xz[..xz.len() - 12], "interrupted|incomplete"),
            (b"<tv><programme></title></tv>", "invalid XMLTV"),
            (b"", "incomplete"),
        ];
        for (body, why) in cases {
            let err = epg_import(&mut conn, body).unwrap_err();
            assert!(why.split('|').any(|w| err.contains(w)), "{why}: {err}");
            assert_eq!(programmes(&conn), kept);
            assert_eq!(last_epg(&conn), Some(NOW));
        }

        let (tx, rx) = mpsc::channel(4);
        tx.blocking_send(Ok(Bytes::copy_from_slice(&full[..4096])))
            .unwrap();
        tx.blocking_send(Err("connection reset".into())).unwrap();
        drop(tx);
        let err = epg_import(&mut conn, ChunkReader::new(rx)).unwrap_err();
        assert!(
            err.contains("interrupted") && err.contains("connection reset"),
            "{err}"
        );
        assert_eq!(programmes(&conn), kept);
    }

    /// Peak heap during an EPG import must not grow with the guide.
    #[test]
    fn epg_peak_memory_does_not_scale_with_guide_size() {
        let (_dir, mut conn) = db();
        // Every guide id has an archive, so both runs read the same map.
        let ids: Vec<String> = (0..500).map(|i| format!("ch{i}.uk")).collect();
        let list: Vec<(i64, &str, i64)> =
            (0..).zip(&ids).map(|(i, id)| (i, id.as_str(), 3)).collect();
        import(&mut conn, archive_channels(&list).as_bytes()).unwrap();
        epg_import(&mut conn, Xmltv::new(2)).unwrap();
        let (small_n, small) = peak_during(|| epg_import(&mut conn, Xmltv::new(50)).unwrap());
        let (large_n, large) = peak_during(|| epg_import(&mut conn, Xmltv::new(500)).unwrap());
        assert_eq!(large_n, small_n * 10);
        eprintln!(
            "peak heap during EPG import: {small_n} programmes {small} B, {large_n} programmes {large} B"
        );
        assert!(
            large < small + 64 * 1024,
            "small: {small} B, large: {large} B"
        );
    }

    #[test]
    fn channel_rows_show_what_is_on_now() {
        let (_dir, mut conn) = db_with_channels();
        epg_import(&mut conn, Xmltv::new(3)).unwrap();
        let rowid = |stream_id: i64| -> i64 {
            conn.query_row(
                "SELECT rowid FROM channel WHERE stream_id = ?1",
                [stream_id],
                |r| r.get(0),
            )
            .unwrap()
        };
        let current = (NOW - slot_start(0)) as usize / 3600;
        let row = store::channel(&conn, rowid(100_002), NOW).unwrap().unwrap();
        let on_now = row.now.unwrap();
        assert_eq!(on_now.title, format!("Show 2/{current} & friends"));
        assert!(on_now.start <= NOW && NOW < on_now.stop);
        // A programme boundary: the new one is on.
        let row = store::channel(&conn, rowid(100_002), on_now.stop)
            .unwrap()
            .unwrap();
        assert_eq!(row.now.unwrap().start, on_now.stop);
        // No EPG id, or an id the guide doesn't cover, or past the guide's end.
        assert!(
            store::channel(&conn, rowid(100_001), NOW)
                .unwrap()
                .unwrap()
                .now
                .is_none()
        );
        assert!(
            store::channel(&conn, rowid(100_004), NOW)
                .unwrap()
                .unwrap()
                .now
                .is_none()
        );
        let past_end = slot_start(PER_CHANNEL) + 10 * 86_400;
        assert!(
            store::channel(&conn, rowid(100_002), past_end)
                .unwrap()
                .unwrap()
                .now
                .is_none()
        );
    }

    #[test]
    fn later_is_rest_of_day_with_at_least_a_next() {
        let (_dir, mut conn) = db();
        epg_import(&mut conn, Xmltv::new(1)).unwrap();
        let hour = NOW - NOW % 3600;
        let starts = |until| -> Vec<i64> {
            store::later(&conn, "p", "ch0.uk", NOW, until)
                .unwrap()
                .iter()
                .map(|p| p.start)
                .collect()
        };
        assert_eq!(starts(hour + 3 * 3600), [hour + 3600, hour + 7200]);
        // Nothing else before `until`: the next one still shows.
        assert_eq!(starts(hour + 60), [hour + 3600]);
        assert!(
            store::later(&conn, "p", "nope", NOW, hour + 60)
                .unwrap()
                .is_empty()
        );
    }

    fn import_playlist(conn: &mut Connection, body: &str) -> Result<(usize, usize), String> {
        write_playlist(conn, ("p", "Provider"), body.as_bytes(), None, NOW)
    }

    /// `(stream_id, name, category, url)` in number order.
    fn playlist_rows(conn: &Connection) -> Vec<(i64, String, String, String)> {
        conn.prepare("SELECT stream_id, name, category_id, url FROM channel WHERE provider_id = 'p' ORDER BY num")
            .unwrap()
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap()
    }

    /// Each tolerated form, as SPEC 6.4 lists them.
    const PLAYLIST: &str = concat!(
        "\u{feff}#EXTM3U url-tvg=\"http://g.example/guide.xml\"\r\n",
        "#EXTINF:-1 tvg-id=\"harbour.uk\" tvg-name=\"Harbour One\" tvg-logo=\"http://l/1.png\" group-title=\"News;UK\",Harbour One, London\r\n",
        "\r\n",
        "# a comment\r\n",
        "#EXTVLCOPT:http-user-agent=Example/1.0\r\n",
        "http://s.example/1.ts?token=a\r\n",
        "#EXTINF:0 tvg-id=kestrel.uk group-title='Drama' tvg-chno=\"12\",Kestrel\n",
        "http://s.example/2.ts|User-Agent=Example\n",
        "#EXT-X-CREDENTIALS:none\n",
        "http://s.example/live/juniper.m3u8?token=t\n",
        "#EXTINF:-1,Lost\n",
        "#EXTINF:-1 tvg-name=\"Cobalt\",\n",
        "rtmp://s.example/cobalt\n",
    );

    #[test]
    fn playlist_imports_all_fields() {
        let (_dir, mut conn) = db();
        assert_eq!(import_playlist(&mut conn, PLAYLIST), Ok((4, 1)));
        type Row = (
            Option<i64>,
            String,
            String,
            Option<String>,
            Option<String>,
            Option<String>,
            String,
        );
        let row: Row = conn
            .query_row(
                "SELECT num, name, category_id, epg_channel_id, icon_url, tvg_name, url FROM channel WHERE name_norm LIKE 'harbour%'",
                [],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?)),
            )
            .unwrap();
        assert_eq!(
            row,
            (
                Some(1),
                "Harbour One, London".into(),
                "News".into(),
                Some("harbour.uk".into()),
                Some("http://l/1.png".into()),
                Some("Harbour One".into()),
                "http://s.example/1.ts?token=a".into()
            )
        );
        let rows = playlist_rows(&conn);
        let named: Vec<(&str, &str)> = rows
            .iter()
            .map(|(_, n, c, _)| (n.as_str(), c.as_str()))
            .collect();
        // File order, `tvg-chno` 12 last; a URL with no `#EXTINF` named
        // after its file, an empty title after its `tvg-name`.
        assert_eq!(
            named,
            [
                ("Harbour One, London", "News"),
                ("juniper.m3u8", "Uncategorised"),
                ("Cobalt", "Uncategorised"),
                ("Kestrel", "Drama")
            ]
        );
        assert_eq!(rows[3].3, "http://s.example/2.ts");
        // Headers from an option and from a `|` suffix (M3U ticket 03).
        let agents: Vec<Option<String>> = rows
            .iter()
            .map(|(id, ..)| {
                let stream = store::channel_stream(&conn, "p", *id).unwrap().unwrap();
                stream.headers.user_agent
            })
            .collect();
        assert_eq!(
            agents,
            [
                Some("Example/1.0".into()),
                None,
                None,
                Some("Example".into())
            ]
        );
        let cats: Vec<(String, i64)> = conn
            .prepare("SELECT name, sort FROM category WHERE provider_id = 'p' ORDER BY sort")
            .unwrap()
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        assert_eq!(
            cats,
            [
                ("News".into(), 0),
                ("Drama".into(), 1),
                ("Uncategorised".into(), 2)
            ]
        );
        assert_eq!(last_refresh(&conn), Some(NOW));
        // The header's feed is kept for the guide (M3U ticket 05), apart.
        assert_eq!(
            store::playlist_guides(&conn, "p").unwrap(),
            ["http://g.example/guide.xml"]
        );
        // No playlist URL, guide feed or token in the name or stamps.
        let dump: String = conn
            .query_row(
                "SELECT group_concat(coalesce(name, '') || coalesce(last_channels_refresh, '')) FROM provider",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert!(!dump.contains("g.example"), "{dump}");
    }

    #[test]
    fn each_playlist_reject_keeps_the_old_channels() {
        let (_dir, mut conn) = db();
        import_playlist(&mut conn, PLAYLIST).unwrap();
        let before = playlist_rows(&conn);
        for (body, why) in [
            ("<html>sign in</html>\n", "#EXTM3U"),
            ("", "#EXTM3U"),
            ("#EXTM3U\n", "no channels"),
            ("#EXTM3U\n#EXTINF:-1,One\n", "no channels"),
            (
                "#EXTM3U\n#EXT-X-TARGETDURATION:6\n#EXTINF:6.0,\nseg1.ts\n",
                "a stream",
            ),
            (
                "#EXTM3U\n#EXTINF:-1,One\nhttp://s/1\n#EXT-X-STREAM-INF:BANDWIDTH=1\nlow.m3u8\n",
                "a stream",
            ),
        ] {
            let err = import_playlist(&mut conn, body).unwrap_err();
            assert!(err.contains(why), "{body:?}: {err}");
            assert_eq!(playlist_rows(&conn), before);
            assert_eq!(last_refresh(&conn), Some(NOW));
            assert_eq!(store::playlist_guides(&conn, "p").unwrap().len(), 1);
        }
        // A download cut short.
        let (tx, rx) = mpsc::channel(4);
        tx.blocking_send(Ok(Bytes::from_static(
            b"#EXTM3U\n#EXTINF:-1,One\nhttp://s/1\n",
        )))
        .unwrap();
        tx.blocking_send(Err("Fake: download cut short, 30 of 900 bytes".into()))
            .unwrap();
        drop(tx);
        let err = write_playlist(
            &mut conn,
            ("p", "Provider"),
            ChunkReader::new(rx),
            None,
            NOW,
        )
        .unwrap_err();
        assert!(err.contains("cut short"), "{err}");
        assert_eq!(playlist_rows(&conn), before);
    }

    #[test]
    fn playlist_ids_are_stable() {
        let (_dir, mut conn) = db();
        let list = |entries: &[(&str, &str, &str)]| {
            let mut s = String::from("#EXTM3U\n");
            for (attrs, title, url) in entries {
                s += &format!("#EXTINF:-1 {attrs},{title}\n{url}\n");
            }
            s
        };
        let ids = |conn: &Connection| -> Vec<(String, String, i64)> {
            let mut v: Vec<_> = playlist_rows(conn)
                .into_iter()
                .map(|(id, name, cat, _)| (name, cat, id))
                .collect();
            v.sort();
            v
        };
        let entries = [
            (
                "tvg-id=\"harbour.uk\" group-title=\"News\"",
                "Harbour One",
                "http://s/h?token=a",
            ),
            // One stream in two groups: the same key and URL.
            (
                "tvg-id=\"kestrel.uk\" group-title=\"Drama\"",
                "Kestrel",
                "http://s/k?token=a",
            ),
            (
                "tvg-id=\"kestrel.uk\" group-title=\"Films\"",
                "Kestrel",
                "http://s/k?token=a",
            ),
            // Two streams under one key.
            (
                "tvg-id=\"juniper.uk\" group-title=\"News\"",
                "Juniper",
                "http://s/j1",
            ),
            (
                "tvg-id=\"juniper.uk\" group-title=\"News\"",
                "Juniper HD",
                "http://s/j2",
            ),
            ("tvg-name=\"Cobalt\"", "Cobalt Films", "http://s/c"),
        ];
        import_playlist(&mut conn, &list(&entries)).unwrap();
        let first = ids(&conn);
        assert_eq!(first.len(), 6);
        let mut distinct: Vec<i64> = first.iter().map(|r| r.2).collect();
        distinct.sort();
        distinct.dedup();
        assert_eq!(distinct.len(), 6, "{first:?}");
        assert!(distinct.iter().all(|&id| id >= 0));

        // Again, as it was.
        import_playlist(&mut conn, &list(&entries)).unwrap();
        assert_eq!(ids(&conn), first);

        // Reordered, with a channel added before them; entries that share
        // a key keep their order among themselves.
        let mut moved = entries.to_vec();
        moved.rotate_left(1);
        moved.insert(0, ("tvg-id=\"solstice.uk\"", "Solstice", "http://s/s"));
        import_playlist(&mut conn, &list(&moved)).unwrap();
        let after: Vec<_> = ids(&conn)
            .into_iter()
            .filter(|(name, ..)| name != "Solstice")
            .collect();
        assert_eq!(after, first);

        // A backup added after a channel leaves the channel's id alone.
        let mut backed = entries.to_vec();
        backed.insert(
            1,
            (
                "tvg-id=\"harbour.uk\" group-title=\"News\"",
                "Harbour One",
                "http://s/h2",
            ),
        );
        import_playlist(&mut conn, &list(&backed)).unwrap();
        let harbour = |v: &[(String, String, i64)]| -> Vec<i64> {
            v.iter()
                .filter(|r| r.0 == "Harbour One")
                .map(|r| r.2)
                .collect()
        };
        let now = ids(&conn);
        assert_eq!(now.len(), 7);
        assert!(harbour(&now).contains(&harbour(&first)[0]), "{now:?}");

        // A rotated token keeps a channel whose key is its own.
        let rotated: Vec<_> = entries
            .iter()
            .map(|&(a, t, u)| {
                (
                    a,
                    t,
                    if t == "Harbour One" {
                        "http://s/h?token=b"
                    } else {
                        u
                    },
                )
            })
            .collect();
        import_playlist(&mut conn, &list(&rotated)).unwrap();
        assert_eq!(ids(&conn), first);
    }

    #[test]
    fn favourites_survive_a_playlist_refresh() {
        let (_dir, mut conn) = db();
        let body = |token: &str| {
            format!(
                "#EXTM3U\n#EXTINF:-1 tvg-id=\"harbour.uk\",Harbour One\nhttp://s/h\n\
                 #EXTINF:-1 tvg-id=\"juniper.uk\",Juniper\nhttp://s/j1?token={token}\n\
                 #EXTINF:-1 tvg-id=\"juniper.uk\",Juniper Plus\nhttp://s/j2?token={token}\n"
            )
        };
        import_playlist(&mut conn, &body("a")).unwrap();
        let rows = playlist_rows(&conn);
        for (id, ..) in &rows {
            assert!(store::toggle_favourite(&conn, "p", store::Kind::Live, *id).unwrap());
        }
        // A plain refresh keeps them all.
        import_playlist(&mut conn, &body("a")).unwrap();
        assert!(favourites(&conn).iter().all(|&(_, available)| available));
        // A rotated token gives the later duplicate a new id; it follows by
        // name.
        import_playlist(&mut conn, &body("b")).unwrap();
        let now: Vec<i64> = playlist_rows(&conn).iter().map(|r| r.0).collect();
        assert_ne!(now, rows.iter().map(|r| r.0).collect::<Vec<_>>());
        let favs = favourites(&conn);
        assert_eq!(favs.len(), 3);
        assert!(
            favs.iter()
                .all(|&(id, available)| available && now.contains(&id)),
            "{favs:?}"
        );
    }

    /// An M3U playlist made on the fly, as [`Fixture`] is: double-quoted
    /// attributes, a group in 40, a duplicate `tvg-id` on every tenth.
    struct Playlist {
        next: usize,
        total: usize,
        buf: Vec<u8>,
        pos: usize,
    }

    impl Playlist {
        fn new(total: usize) -> Self {
            Self {
                next: 0,
                total,
                buf: b"#EXTM3U\n".to_vec(),
                pos: 0,
            }
        }
    }

    impl Read for Playlist {
        fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
            if self.pos == self.buf.len() {
                self.buf.clear();
                self.pos = 0;
                let i = self.next;
                if i == self.total {
                    return Ok(0);
                }
                self.next += 1;
                let id = if i % 10 == 9 { i - 1 } else { i };
                self.buf.extend_from_slice(
                    format!(
                        "#EXTINF:-1 tvg-id=\"ch{id}.uk\" tvg-name=\"Channel {i}\" tvg-logo=\"http://img/{i}.png\" group-title=\"Group {}\",UK: Channel {i} ᴴᴰ\nhttp://s.example/live/{i}.ts?token=abcdef\n",
                        i % 40
                    )
                    .as_bytes(),
                );
            }
            let n = out.len().min(self.buf.len() - self.pos);
            out[..n].copy_from_slice(&self.buf[self.pos..self.pos + n]);
            self.pos += n;
            Ok(n)
        }
    }

    /// Peak heap during an M3U import must not grow with the list (7.1).
    #[test]
    fn m3u_import_peak_memory_does_not_scale_with_list_size() {
        let (_dir, mut conn) = db();
        let mut import =
            |n| write_playlist(&mut conn, ("p", "Provider"), Playlist::new(n), None, NOW);
        import(10).unwrap();
        let (n, small) = peak_during(|| import(5_000).unwrap());
        assert_eq!(n, (5_000, 0));
        let (n, large) = peak_during(|| import(50_000).unwrap());
        assert_eq!(n, (50_000, 0));
        eprintln!("peak heap during import: 5k entries {small} B, 50k entries {large} B");
        assert!(large < small + 64 * 1024, "5k: {small} B, 50k: {large} B");
    }

    /// 50k entries from the body to the commit, for `docs/perf/v1.md`:
    /// `cargo test --release m3u_import_time -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn m3u_import_time() {
        let (_dir, mut conn) = db();
        write_playlist(
            &mut conn,
            ("p", "Provider"),
            Playlist::new(50_000),
            None,
            NOW,
        )
        .unwrap();
        let t = std::time::Instant::now();
        let n = write_playlist(
            &mut conn,
            ("p", "Provider"),
            Playlist::new(50_000),
            None,
            NOW,
        )
        .unwrap();
        eprintln!("{n:?} in {} ms", t.elapsed().as_millis());
    }

    /// M3U ticket 06: the form's check counts a playlist's channels, by
    /// URL or path, refuses one an import would, and tells a refused
    /// fetch apart.
    #[tokio::test(flavor = "multi_thread")]
    async fn the_form_checks_a_playlist_without_storing_it() {
        use crate::config::Source;
        use crate::fake_xtream::FakeXtream;
        let fake = FakeXtream::start(|target| match target {
            "/tv.m3u" => (
                200,
                "#EXTM3U\n#EXTINF:-1,Harbour One\nhttp://s/h\nhttp://s/juniper\n".into(),
            ),
            "/empty.m3u" => (200, "#EXTM3U\n#EXTINF:-1,Lost\n".into()),
            "/page.html" => (200, "<html></html>".into()),
            _ => (884, String::new()),
        })
        .await;
        let check = |url: String| async move {
            let provider = Provider {
                id: "lists".into(),
                name: "Lists".into(),
                url,
                username: String::new(),
                password: String::new(),
                epg: Vec::new(),
                source: Source::M3u,
                user_agent: None,
            };
            check_playlist(&Client::new(provider)).await
        };
        assert_eq!(
            check(format!("{}/tv.m3u", fake.url())).await,
            PlaylistCheck::Channels(2)
        );
        assert_eq!(
            check(format!("{}/empty.m3u", fake.url())).await,
            PlaylistCheck::Rejected("the playlist has no channels".into())
        );
        assert_eq!(
            check(format!("{}/page.html", fake.url())).await,
            PlaylistCheck::Rejected("not an M3U playlist: it does not start with #EXTM3U".into())
        );
        let PlaylistCheck::Unreachable(e) =
            check(format!("{}/get.php?username=u&password=p", fake.url())).await
        else {
            panic!("a refused fetch is unreachable");
        };
        assert!(e.starts_with("Lists: ") && e.contains("884"), "{e}");

        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("tv.m3u");
        std::fs::write(&file, "#EXTM3U\nhttp://s/a\n").unwrap();
        assert_eq!(
            check(file.display().to_string()).await,
            PlaylistCheck::Channels(1)
        );
        let gone = dir.path().join("gone.m3u").display().to_string();
        assert!(matches!(check(gone).await, PlaylistCheck::Unreachable(_)));
    }
}
