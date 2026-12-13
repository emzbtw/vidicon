//! A schedule source for screenshots (sports hub ticket 19), devtools
//! only: invented competitions whose matches are the demo provider's
//! (`tools/demo/`, on its usual port 47811). The demo answers in ESPN's
//! shape, so ESPN's parser reads it.

use super::espn::c;
use super::{Competition, DAY, Listing, Request, Source};
use std::ops::Range;

pub struct Demo;

/// The demo provider's origin (`tools/demo/`), which also serves its
/// schedules.
pub const ORIGIN: &str = "http://127.0.0.1:47811";

const CATALOGUE: [Competition; 5] = [
    c("coast-league", "CL", "Coast League", "Football"),
    c("continental", "CC", "Continental Champions", "Football"),
    c("basketball", "CBA", "Continental Basketball", "Basketball"),
    c("hockey", "NHC", "Northern Hockey Cup", "Ice hockey"),
    c("rugby", "CRL", "Coast Rugby League", "Rugby"),
];

impl Source for Demo {
    fn name(&self) -> &'static str {
        "demo"
    }

    fn label(&self) -> &'static str {
        "Demo"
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
                url: format!("{ORIGIN}/schedule/{competition}/scoreboard?dates={date}"),
                until: (d + 1) * DAY,
            }
        })
        .collect()
    }

    fn parse(&self, body: &[u8]) -> Result<Listing, String> {
        super::espn::Espn.parse(body)
    }
}
