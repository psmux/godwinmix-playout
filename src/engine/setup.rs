//! Making the output thread's state from what `start` was given.

use super::{Cmd, Engine};
use crate::queue::Queue;
use crate::settings::Settings;
use crate::state::{Mode, SharedSnapshot};
use godwinmix_sdk::media::MediaWriter;
use godwinmix_sdk::prelude::Reporter;
use godwinmix_sdk::wire::Canvas;
use std::sync::mpsc::Receiver;
use crate::schedule::{LocalZone, Zone};
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::Arc;

pub struct Setup {
    pub canvas: Canvas,
    pub writer: Box<dyn MediaWriter>,
    pub reporter: Option<Reporter>,
    pub settings: Settings,
    pub cmds: Receiver<Cmd>,
    pub snapshot: SharedSnapshot,
    pub software_only: bool,
    /// Where file lengths come from, for a schedule.
    pub catalog: Option<crate::catalog::Catalog>,
    pub clock: Clock,
}

/// The wall clock and time zone a schedule follows. A test gives its own.
#[derive(Clone)]
pub struct Clock {
    fake: Option<Arc<AtomicI64>>,
    zone: Arc<dyn Zone + Send + Sync>,
}

impl Clock {
    pub fn wall() -> Clock {
        Clock { fake: None, zone: Arc::new(LocalZone) }
    }

    /// A clock that reads `at`, in ms since 1970, set by whoever holds it.
    pub fn fake(at: Arc<AtomicI64>, zone: Arc<dyn Zone + Send + Sync>) -> Clock {
        Clock { fake: Some(at), zone }
    }

    pub fn now(&self) -> i64 {
        self.fake.as_ref().map_or_else(crate::schedule_zone::now_ms, |a| a.load(Ordering::Relaxed))
    }

    pub fn zone(&self) -> &dyn Zone {
        &*self.zone
    }
}

impl Engine {
    pub fn new(s: Setup) -> Engine {
        let black = Arc::new(crate::media::still::black(s.canvas.width, s.canvas.height));
        let seed = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(1, |d| d.as_nanos() as u64);
        let mut queue = Queue::new(seed);
        queue.update(&s.settings.items, s.settings.shuffle, None);
        let mode = match s.settings.active_schedule() {
            Some(_) => Mode::Waiting,
            None if s.settings.autoplay && !s.settings.items.is_empty() => Mode::Playing,
            None => Mode::Idle,
        };
        Engine {
            canvas: s.canvas,
            writer: s.writer,
            reporter: s.reporter,
            settings: s.settings,
            queue,
            cmds: s.cmds,
            snapshot: s.snapshot,
            software_only: s.software_only,
            current: None,
            next: None,
            pending: None,
            mode,
            last: black.clone(),
            black,
            frame_no: 0,
            samples_out: 0,
            fifo: Default::default(),
            waited: 0,
            failures_in_row: 0,
            errors: Default::default(),
            changes: 0,
            repeats: 0,
            gave_up: false,
            catalog: s.catalog,
            clock: s.clock,
            sched: Default::default(),
        }
    }
}
