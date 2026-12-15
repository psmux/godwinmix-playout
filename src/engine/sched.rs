//! Playing a scheduled list on the wall clock.
//!
//! Costs next to nothing: one comparison of two integers a tick, a look at
//! the schedule once a second, and the item lengths worked out again only
//! when the list changes or a file has been looked at. The first item is
//! opened five seconds before its start and taken on the first tick at or
//! after it, so it starts on the clock to the frame.

use super::Engine;
use crate::schedule::{Schedule, Where};
use crate::state::{Mode, SchedStatus};

/// How far the list may be from where the clock says before it is moved.
/// Over this it jumps to the right item at the right point.
const TOLERANCE_MS: i64 = 1500;
/// Open the first item this long before its start.
const PREROLL_MS: i64 = 5000;
const LOOK_MS: i64 = 1000;

/// The schedule's side of the output thread.
#[derive(Default)]
pub struct SchedRun {
    pub(super) lens: Vec<Option<u64>>,
    pub(super) total: u64,
    /// The catalog's count of files looked at when `lens` was made; `None`
    /// after a change to the list.
    pub(super) probed: Option<u64>,
    /// The next wall clock time to look again.
    due: i64,
    /// A start the first item is open and waiting for.
    start_at: Option<i64>,
    pub(super) status: SchedStatus,
    /// An operator took over with next, seek, a cue or pause; play hands it back.
    pub(super) manual: bool,
    pub(super) late_ms: i64,
    pub(super) index: Option<usize>,
    pub(super) until: Option<i64>,
    pub(super) picture: super::sched_pic::HoldPicture,
}

impl SchedRun {
    /// Look again on the next tick, after a change.
    pub fn changed(&mut self, list: bool) {
        self.due = 0;
        if list {
            self.probed = None;
        }
    }
}

impl Engine {
    pub(super) fn schedule_tick(&mut self) {
        let Some(sched) = self.settings.active_schedule().cloned() else {
            if self.sched.status != SchedStatus::Off {
                self.unschedule();
            }
            return;
        };
        let now = self.clock.now();
        if self.sched.start_at.is_some_and(|t| now >= t) {
            self.sched.start_at = None;
            self.start_scheduled();
        }
        if now < self.sched.due {
            return;
        }
        self.sched.due = now + LOOK_MS;
        self.refresh_lengths();
        let place = sched.locate(&self.sched.lens, self.clock.zone(), now);
        self.sched.index = None;
        self.sched.until = None;
        match place {
            Where::Waiting { until, after } => self.wait(&sched, until, after, now),
            Where::Unknown => {
                self.sched.status = SchedStatus::Late;
                if self.mode == Mode::Idle {
                    self.mode = Mode::Waiting;
                }
            }
            Where::Playing { index, offset_ms, .. } => self.follow(index, offset_ms),
        }
    }

    fn wait(&mut self, sched: &Schedule, until: Option<i64>, after: bool, now: i64) {
        self.sched.until = until;
        self.sched.status = if until.is_none() && after { SchedStatus::Ended } else { SchedStatus::Waiting };
        if self.sched.manual {
            return;
        }
        if matches!(self.mode, Mode::Playing | Mode::Paused | Mode::Idle | Mode::Holding) {
            // Before the start, or past the end of a run that ran late.
            if after {
                self.last = if sched.at_end == crate::schedule::SchedEnd::Hold { self.last.clone() } else { self.black.clone() };
            }
            self.current = None;
            self.pending = None;
            self.mode = if after { Mode::Ended } else { Mode::Waiting };
        }
        let Some(t) = until else { return };
        if t - now <= PREROLL_MS {
            self.preroll_first();
            self.sched.start_at = Some(t);
        } else {
            self.sched.due = self.sched.due.min(t - PREROLL_MS);
        }
    }

    fn start_scheduled(&mut self) {
        if self.sched.manual {
            return;
        }
        self.log("the schedule starts the list".into());
        match self.next.take() {
            Some(n) => {
                self.current = None;
                self.pending = Some(n);
                self.mode = Mode::Playing;
            }
            None => self.sched.due = 0,
        }
    }

    /// Keep the list where the clock says it should be.
    fn follow(&mut self, index: usize, offset_ms: u64) {
        self.sched.index = Some(index);
        if self.sched.manual {
            self.sched.status = SchedStatus::Manual;
            return;
        }
        let want = self.settings.items[index].id.clone();
        if self.mode != Mode::Playing {
            self.log(format!("the schedule picks up {} at {}", self.title_of(&want), crate::tools::clock(offset_ms)));
            self.play_now(&want, offset_ms, true);
            self.sched.status = SchedStatus::Running;
            return;
        }
        if self.pending.is_some() || self.errors.contains_key(&want) {
            return;
        }
        let late = self.late_by(index, offset_ms);
        self.sched.late_ms = late.unwrap_or(0);
        if late.is_none_or(|l| l.abs() > TOLERANCE_MS) {
            self.log(format!("the list is {late:?} ms off the schedule; moving to {} at {}", self.title_of(&want), crate::tools::clock(offset_ms)));
            self.play_now(&want, offset_ms, false);
            self.sched.status = SchedStatus::Late;
        } else {
            self.sched.status = SchedStatus::Running;
        }
    }
}
