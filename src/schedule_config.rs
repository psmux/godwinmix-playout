//! The schedule as it is saved in the playlist's params.

use chrono::NaiveDate;
use serde::{Deserialize, Serialize};

/// Which days a schedule starts on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum SchedRepeat {
    /// Once, on `date`.
    #[default]
    Once,
    /// Every day.
    Daily,
    /// The weekdays named in `days`.
    Days,
}

/// What the source shows before the first item starts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Before {
    #[default]
    Black,
    /// The picture file in `picture`.
    Picture,
    /// The last frame the source showed.
    Last,
}

/// What happens after the last item of a scheduled run.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum SchedEnd {
    /// Black until the next start.
    #[default]
    Stop,
    /// The last frame until the next start.
    Hold,
    /// Round the list again, on the clock, until the next start.
    Loop,
}

pub const DAYS: [&str; 7] = ["mon", "tue", "wed", "thu", "fri", "sat", "sun"];

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(default)]
pub struct Schedule {
    /// Off keeps the settings but plays the list as an unscheduled one.
    pub enabled: bool,
    /// The first item's start, local time: `HH:MM` or `HH:MM:SS`.
    pub start: String,
    /// `YYYY-MM-DD`, for a schedule that runs once.
    pub date: String,
    pub repeat: SchedRepeat,
    /// For `repeat: days`: `mon` to `sun`.
    pub days: Vec<String>,
    /// A repeating start earlier than this (ms since 1970) is not counted,
    /// so a daily start set after today's time has passed waits for
    /// tomorrow. The panel and the skill set it to the time of the change.
    pub since_ms: i64,
    pub before: Before,
    /// The holding picture for `before: picture`.
    pub picture: String,
    pub at_end: SchedEnd,
}

impl Default for Schedule {
    fn default() -> Self {
        Schedule {
            enabled: true,
            start: String::new(),
            date: String::new(),
            repeat: SchedRepeat::Once,
            days: Vec::new(),
            since_ms: 0,
            before: Before::Black,
            picture: String::new(),
            at_end: SchedEnd::Stop,
        }
    }
}

impl Schedule {
    /// Seconds after local midnight.
    pub fn start_secs(&self) -> Option<u32> {
        let mut parts = self.start.trim().split(':').map(|p| p.parse::<u32>().ok());
        let (h, m) = (parts.next()??, parts.next()??);
        let s = parts.next().unwrap_or(Some(0))?;
        (h < 24 && m < 60 && s < 60 && parts.next().is_none()).then_some(h * 3600 + m * 60 + s)
    }

    pub fn date(&self) -> Option<NaiveDate> {
        NaiveDate::parse_from_str(self.date.trim(), "%Y-%m-%d").ok()
    }

    pub fn day_set(&self) -> [bool; 7] {
        let mut set = [false; 7];
        for d in &self.days {
            if let Some(i) = DAYS.iter().position(|n| d.trim().to_lowercase().starts_with(n)) {
                set[i] = true;
            }
        }
        set
    }

    /// Why this schedule cannot run, in words an operator can act on.
    pub fn problem(&self) -> Option<String> {
        if self.start_secs().is_none() {
            return Some(format!("the start time '{}' did not read. Give it as HH:MM or HH:MM:SS, for example 18:30", self.start));
        }
        if self.repeat == SchedRepeat::Once && self.date().is_none() {
            return Some(format!("a schedule that runs once needs its date as YYYY-MM-DD; '{}' did not read", self.date));
        }
        if self.repeat == SchedRepeat::Days && !self.day_set().contains(&true) {
            return Some("repeat on days needs at least one day in days, for example [\"mon\", \"fri\"]".into());
        }
        if self.before == Before::Picture && self.picture.trim().is_empty() {
            return Some("before: picture needs the picture's path in picture".into());
        }
        None
    }

    /// On and able to run.
    pub fn active(&self) -> bool {
        self.enabled && self.problem().is_none()
    }
}
