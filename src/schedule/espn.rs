//! ESPN's scoreboards (sports hub ticket 16, `research/fixtures-sources.md`):
//! unofficial and keyless, no documentation, no validators (no `ETag` or
//! `Last-Modified`, checked 2026-12-13). One request per league and day,
//! `site.api.espn.com/apis/site/v2/sports/<sport>/<league>/scoreboard
//! ?dates=YYYYMMDD`; it carries only the league and the date.

use super::{Competition, DAY, Event, Listing, Request, Source};
use serde::Deserialize;
use std::ops::Range;

pub struct Espn;

/// The competitions Settings offers (ids checked 2026-12-13). ESPN lists
/// no Turkish cup.
const CATALOGUE: [Competition; 32] = [
    c("soccer/eng.1", "Premier League", "Football"),
    c("soccer/esp.1", "LaLiga", "Football"),
    c("soccer/ita.1", "Serie A", "Football"),
    c("soccer/ger.1", "Bundesliga", "Football"),
    c("soccer/fra.1", "Ligue 1", "Football"),
    c("soccer/tur.1", "Süper Lig", "Football"),
    c("soccer/uefa.champions", "Champions League", "Football"),
    c("soccer/uefa.europa", "Europa League", "Football"),
    c("soccer/uefa.europa.conf", "Conference League", "Football"),
    c("soccer/eng.fa", "FA Cup", "Football"),
    c("soccer/eng.league_cup", "EFL Cup", "Football"),
    c("soccer/esp.copa_del_rey", "Copa del Rey", "Football"),
    c("soccer/ita.coppa_italia", "Coppa Italia", "Football"),
    c("soccer/ger.dfb_pokal", "DFB-Pokal", "Football"),
    c("soccer/fra.coupe_de_france", "Coupe de France", "Football"),
    c("soccer/fifa.world", "World Cup", "Football"),
    c(
        "soccer/fifa.worldq.uefa",
        "World Cup qualifying, UEFA",
        "Football",
    ),
    c("soccer/uefa.nations", "Nations League", "Football"),
    c("soccer/uefa.euro", "European Championship", "Football"),
    c(
        "soccer/uefa.euroq",
        "European Championship qualifying",
        "Football",
    ),
    c(
        "soccer/fifa.friendly",
        "International friendlies",
        "Football",
    ),
    c("soccer/eng.2", "Championship", "Football"),
    c("soccer/sco.1", "Scottish Premiership", "Football"),
    c("soccer/ned.1", "Eredivisie", "Football"),
    c("soccer/por.1", "Primeira Liga", "Football"),
    c("soccer/usa.1", "MLS", "Football"),
    c("football/nfl", "NFL", "American football"),
    c(
        "football/college-football",
        "College football",
        "American football",
    ),
    c("basketball/nba", "NBA", "Basketball"),
    c(
        "basketball/mens-college-basketball",
        "College basketball",
        "Basketball",
    ),
    c("hockey/nhl", "NHL", "Ice hockey"),
    c("baseball/mlb", "MLB", "Baseball"),
];

const fn c(id: &'static str, name: &'static str, sport: &'static str) -> Competition {
    Competition { id, name, sport }
}

/// ESPN's day is the league's own (US Eastern for US leagues): a day's
/// games can start up to this long after the UTC day ends.
const DAY_SPILL: i64 = 12 * 3600;

impl Source for Espn {
    fn name(&self) -> &'static str {
        "espn"
    }

    fn label(&self) -> &'static str {
        "ESPN"
    }

    fn catalogue(&self) -> &'static [Competition] {
        &CATALOGUE
    }

    fn requests(&self, competition: &str, days: Range<i64>) -> Vec<Request> {
        days.map(|d| {
            let date: String = crate::xtream::url_time(d * DAY)[..10]
                .chars()
                .filter(char::is_ascii_digit)
                .collect();
            Request {
                url: format!(
                    "https://site.api.espn.com/apis/site/v2/sports/{competition}/scoreboard?dates={date}"
                ),
                until: (d + 1) * DAY + DAY_SPILL,
            }
        })
        .collect()
    }

    fn parse(&self, body: &[u8]) -> Result<Listing, String> {
        let board: Board =
            serde_json::from_slice(body).map_err(|e| format!("ESPN's answer changed: {e}"))?;
        let soccer = board.leagues.first().is_some_and(|l| {
            l.slug
                .as_deref()
                .is_some_and(|s| s.contains('.') || s.starts_with("fifa"))
        });
        let events = board
            .events
            .into_iter()
            .filter_map(|e| event(e, soccer))
            .collect();
        Ok(Listing {
            name: board
                .leagues
                .into_iter()
                .next()
                .and_then(|l| l.abbreviation.or(l.name)),
            events,
        })
    }
}

/// A listed event from ESPN's, or none when postponed, cancelled, or
/// without two sides and a time. Football's is `Home v Away`, other
/// sports' `Away @ Home`.
fn event(e: EspnEvent, soccer: bool) -> Option<Event> {
    let comp = e.competitions.into_iter().next()?;
    let status = comp
        .status
        .as_ref()
        .and_then(|s| s.kind.as_ref())
        .and_then(|t| t.name.as_deref())
        .unwrap_or("");
    if matches!(
        status,
        "STATUS_POSTPONED" | "STATUS_CANCELED" | "STATUS_CANCELLED" | "STATUS_ABANDONED"
    ) {
        return None;
    }
    let side = |home: bool| {
        comp.competitors
            .iter()
            .find(|c| (c.home_away.as_deref() == Some("home")) == home)
            .map(|c| {
                let t = &c.team;
                let mut names: Vec<String> = Vec::new();
                for n in [&t.display_name, &t.short_display_name, &t.name]
                    .into_iter()
                    .flatten()
                {
                    if !n.trim().is_empty() && !names.contains(n) {
                        names.push(n.clone());
                    }
                }
                names
            })
            .filter(|n| !n.is_empty())
    };
    let (home, away) = (side(true)?, side(false)?);
    let start = utc(&e.date)?;
    let title = if soccer {
        format!("{} v {}", home[0], away[0])
    } else {
        format!("{} @ {}", away[0], home[0])
    };
    Some(Event {
        id: e.id,
        start,
        title,
        home,
        away,
    })
}

/// `2026-12-08T20:00Z` or with seconds, UTC.
fn utc(s: &str) -> Option<i64> {
    let n = |r: Range<usize>| s.get(r)?.parse::<i64>().ok();
    let days = crate::import::days_from_civil(n(0..4)?, n(5..7)?, n(8..10)?);
    let secs = if s.as_bytes().get(16) == Some(&b':') {
        n(17..19)?
    } else {
        0
    };
    Some(days * DAY + n(11..13)? * 3600 + n(14..16)? * 60 + secs)
}

#[derive(Deserialize)]
struct Board {
    #[serde(default)]
    leagues: Vec<League>,
    /// Required: a day with no events still sends `[]` (checked
    /// 2026-12-13), so an answer without it has changed shape and must
    /// not empty the stored events.
    events: Vec<EspnEvent>,
}

#[derive(Deserialize)]
struct League {
    name: Option<String>,
    abbreviation: Option<String>,
    slug: Option<String>,
}

#[derive(Deserialize)]
struct EspnEvent {
    id: String,
    date: String,
    #[serde(default)]
    competitions: Vec<Comp>,
}

#[derive(Deserialize)]
struct Comp {
    #[serde(default)]
    competitors: Vec<Competitor>,
    status: Option<Status>,
}

#[derive(Deserialize)]
struct Status {
    #[serde(rename = "type")]
    kind: Option<StatusType>,
}

#[derive(Deserialize)]
struct StatusType {
    name: Option<String>,
}

#[derive(Deserialize)]
struct Competitor {
    #[serde(rename = "homeAway")]
    home_away: Option<String>,
    team: Team,
}

#[derive(Deserialize)]
struct Team {
    #[serde(rename = "displayName")]
    display_name: Option<String>,
    #[serde(rename = "shortDisplayName")]
    short_display_name: Option<String>,
    name: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    /// ESPN's shape, cut down, with invented teams.
    const BOARD: &str = r#"{
      "leagues": [{"id": "1", "name": "Harbour Premier", "abbreviation": "Premier", "slug": "hbr.1"}],
      "events": [
        {"id": "11", "date": "2026-12-13T15:00Z", "competitions": [{
          "status": {"type": {"name": "STATUS_SCHEDULED"}},
          "competitors": [
            {"homeAway": "home", "team": {"displayName": "Northwind Rovers", "shortDisplayName": "Northwind", "name": "Northwind Rovers"}},
            {"homeAway": "away", "team": {"displayName": "Juniper Athletic", "shortDisplayName": "Juniper", "name": "Juniper Athletic"}}]}]},
        {"id": "12", "date": "2026-12-13T17:30Z", "competitions": [{
          "status": {"type": {"name": "STATUS_POSTPONED"}},
          "competitors": [
            {"homeAway": "home", "team": {"displayName": "Coast City"}},
            {"homeAway": "away", "team": {"displayName": "Glass Town"}}]}]}
      ]}"#;

    #[test]
    fn a_day_is_one_request_per_league() {
        let day = crate::import::days_from_civil(2026, 12, 13);
        let r = Espn.requests("soccer/hbr.1", day..day + 2);
        assert_eq!(r.len(), 2);
        assert_eq!(
            r[0].url,
            "https://site.api.espn.com/apis/site/v2/sports/soccer/hbr.1/scoreboard?dates=20261213"
        );
        assert!(r[1].url.ends_with("dates=20261214"));
        assert_eq!(r[0].until, (day + 1) * DAY + DAY_SPILL);
    }

    #[test]
    fn events_have_both_sides_names_and_start() {
        let l = Espn.parse(BOARD.as_bytes()).unwrap();
        assert_eq!(l.name.as_deref(), Some("Premier"));
        // The postponed one is left out.
        assert_eq!(l.events.len(), 1);
        let e = &l.events[0];
        assert_eq!(e.id, "11");
        assert_eq!(e.start, utc("2026-12-13T15:00:00Z").unwrap());
        assert_eq!(e.title, "Northwind Rovers v Juniper Athletic");
        assert_eq!(e.home, ["Northwind Rovers", "Northwind"]);
        assert_eq!(e.away, ["Juniper Athletic", "Juniper"]);
    }

    #[test]
    fn us_leagues_put_the_away_side_first() {
        let board = BOARD.replace("hbr.1", "nba");
        let l = Espn.parse(board.as_bytes()).unwrap();
        assert_eq!(l.events[0].title, "Juniper Athletic @ Northwind Rovers");
    }

    #[test]
    fn a_changed_answer_is_an_error() {
        assert!(Espn.parse(b"<html>").is_err());
        assert!(Espn.parse(br#"{"events": [{"id": 1}]}"#).is_err());
        assert!(Espn.parse(b"{}").is_err());
        assert_eq!(Espn.parse(br#"{"events": []}"#).unwrap().events, []);
    }
}
