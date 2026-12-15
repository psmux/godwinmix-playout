//! Local dates and times to instants, through the system's time zone, with
//! its daylight saving rules. Behind a trait so the tests can make their own.

use chrono::{Local, LocalResult, NaiveDate, TimeZone};

pub trait Zone {
    /// The instant, in ms since 1970, of `secs` after midnight on local date
    /// `d`. A time that a clock change skips moves on by the size of the
    /// skip (02:30 on a night that jumps from 02:00 to 03:00 is 03:30); a
    /// time a clock change repeats is the first of the two.
    fn instant(&self, d: NaiveDate, secs: u32) -> i64;
    /// The local date at an instant.
    fn date_of(&self, ms: i64) -> NaiveDate;
}

/// The machine's own time zone, read again on each call so a change to it
/// or a daylight saving change is followed without a restart.
pub struct LocalZone;

impl Zone for LocalZone {
    fn instant(&self, d: NaiveDate, secs: u32) -> i64 {
        let naive = d.and_hms_opt(0, 0, 0).unwrap_or_default() + chrono::Duration::seconds(secs as i64);
        match Local.from_local_datetime(&naive) {
            LocalResult::Single(t) | LocalResult::Ambiguous(t, _) => t.timestamp_millis(),
            LocalResult::None => {
                // In a gap: use the offset in force before it.
                let before = Local.from_local_datetime(&(naive - chrono::Duration::hours(3))).earliest();
                let off = before.map_or(0, |t| t.offset().local_minus_utc() as i64);
                naive.and_utc().timestamp_millis() - off * 1000
            }
        }
    }

    fn date_of(&self, ms: i64) -> NaiveDate {
        Local.timestamp_millis_opt(ms).earliest().map_or_else(NaiveDate::default, |t| t.date_naive())
    }
}

/// The wall clock, in ms since 1970.
pub fn now_ms() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64)
}
