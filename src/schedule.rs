//! When a scheduled list plays: pure math from a start time, the length of
//! every item and the wall clock. No media, no threads and no clock of its
//! own, so every rule is tested with a made up clock and time zone.
//!
//! The schedule follows the wall clock, never accumulated play time: asked
//! "where should the list be now?" it always answers from the run's start
//! instant and the item lengths, so drift, an edit or a restart mid run all
//! land on the right item at the right offset.

pub use crate::schedule_zone::{LocalZone, Zone};
use chrono::{Datelike, Days, NaiveDate};
use serde::Serialize;

#[path = "schedule_config.rs"]
mod config;
pub use config::{Before, SchedEnd, SchedRepeat, Schedule};

/// Where a scheduled list should be at one instant.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(tag = "at", rename_all = "lowercase")]
pub enum Where {
    /// Nothing plays. `until` is the next start, if there is one; `after` is
    /// true once a run has played out, so the end picture shows, not the
    /// one before the start.
    Waiting { until: Option<i64>, after: bool },
    /// Item `index` (in list order), `offset_ms` past its in point. `pass_ms`
    /// is the instant this pass of the list started.
    Playing { index: usize, offset_ms: u64, pass_ms: i64 },
    /// An item before the one playing now has no known length yet.
    Unknown,
}

/// Every local date a repeating schedule could start on near `now`.
fn dates_near(zone: &dyn Zone, now: i64) -> impl Iterator<Item = NaiveDate> {
    let today = zone.date_of(now);
    (0..17u64).filter_map(move |k| today.checked_sub_days(Days::new(8))?.checked_add_days(Days::new(k)))
}

impl Schedule {
    fn starts_on(&self, d: NaiveDate) -> bool {
        match self.repeat {
            SchedRepeat::Once => Some(d) == self.date(),
            SchedRepeat::Daily => true,
            SchedRepeat::Days => self.day_set()[d.weekday().num_days_from_monday() as usize],
        }
    }

    /// Start instants near `now`, in order. Repeating starts before
    /// `since_ms` do not count: a daily start set after today's time has
    /// passed waits for tomorrow.
    fn starts(&self, zone: &dyn Zone, now: i64) -> Vec<i64> {
        let Some(secs) = self.start_secs() else { return Vec::new() };
        if self.repeat == SchedRepeat::Once {
            return self.date().map(|d| zone.instant(d, secs)).into_iter().collect();
        }
        dates_near(zone, now)
            .filter(|d| self.starts_on(*d))
            .map(|d| zone.instant(d, secs))
            .filter(|t| *t >= self.since_ms)
            .collect()
    }

    /// The latest start at or before `now`, and the first after it.
    pub fn around(&self, zone: &dyn Zone, now: i64) -> (Option<i64>, Option<i64>) {
        let all = self.starts(zone, now);
        (all.iter().copied().filter(|t| *t <= now).max(), all.iter().copied().find(|t| *t > now))
    }

    /// Where the list should be at `now`. `lens` is each item's length in
    /// list order: `None` while unknown, zero for an item that will not play.
    pub fn locate(&self, lens: &[Option<u64>], zone: &dyn Zone, now: i64) -> Where {
        let (last, next) = self.around(zone, now);
        let Some(run) = last else { return Where::Waiting { until: next, after: false } };
        let elapsed = (now - run) as u64;
        let mut acc = 0u64;
        for (index, len) in lens.iter().enumerate() {
            let Some(len) = *len else { return Where::Unknown };
            if elapsed < acc + len {
                return Where::Playing { index, offset_ms: elapsed - acc, pass_ms: run };
            }
            acc += len;
        }
        if self.at_end == SchedEnd::Loop && acc > 0 {
            let passes = elapsed / acc;
            let pass_ms = run + (passes * acc) as i64;
            let mut into = elapsed % acc;
            for (index, len) in lens.iter().enumerate() {
                let len = len.unwrap_or(0);
                if into < len {
                    return Where::Playing { index, offset_ms: into, pass_ms };
                }
                into -= len;
            }
        }
        Where::Waiting { until: next, after: true }
    }

    /// Each item's start and end instants for the pass on air now, or the
    /// next one when nothing plays, or the last one once the list is over.
    /// An item after one with no known length has no times yet.
    pub fn times(&self, lens: &[Option<u64>], zone: &dyn Zone, now: i64) -> (Option<i64>, Vec<Option<(i64, i64)>>) {
        let pass = match self.locate(lens, zone, now) {
            Where::Playing { pass_ms, .. } => Some(pass_ms),
            Where::Waiting { until: Some(t), .. } => Some(t),
            _ => self.around(zone, now).0,
        };
        let Some(pass) = pass else { return (None, vec![None; lens.len()]) };
        let mut at = Some(pass);
        let times = lens
            .iter()
            .map(|len| {
                let start = at?;
                at = len.map(|l| start + l as i64);
                Some((start, at?))
            })
            .collect();
        (Some(pass), times)
    }
}

#[cfg(test)]
#[path = "schedule_tests.rs"]
mod tests;
