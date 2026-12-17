//! What a scheduled list shows while it waits, and the item lengths it
//! counts with.

use super::Engine;
use crate::schedule::Before;
use crate::state::Mode;
use std::sync::mpsc::{channel, Receiver};
use std::sync::Arc;

/// The holding picture, read once on its own thread so the output thread
/// never waits on a file.
#[derive(Default)]
pub struct HoldPicture {
    path: String,
    frame: Option<Arc<Vec<u8>>>,
    loading: Option<Receiver<Option<Vec<u8>>>>,
}

impl Engine {
    /// The picture while the list waits for its start.
    pub(super) fn waiting_picture(&mut self) -> Arc<Vec<u8>> {
        let Some(sched) = self.settings.active_schedule() else { return self.black.clone() };
        match sched.before {
            Before::Black => self.black.clone(),
            Before::Last => self.last.clone(),
            Before::Picture => {
                let path = sched.picture.clone();
                let fit = self.settings.fit;
                let canvas = (self.canvas.width, self.canvas.height);
                let p = &mut self.sched.picture;
                if p.path != path {
                    let (tx, rx) = channel();
                    let file = path.clone();
                    let _ = std::thread::Builder::new().name("playout-holding".into()).spawn(move || {
                        let _ = tx.send(crate::media::still::load(std::path::Path::new(&file), canvas, fit).ok());
                    });
                    *p = HoldPicture { path, frame: None, loading: Some(rx) };
                }
                if let Some(got) = p.loading.as_ref().and_then(|rx| rx.try_recv().ok()) {
                    p.loading = None;
                    p.frame = got.map(Arc::new);
                    if p.frame.is_none() {
                        let why = format!("the holding picture {} did not read; showing black. Check the path, or pick another picture", p.path);
                        self.warn(why);
                    }
                }
                self.sched.picture.frame.clone().unwrap_or_else(|| self.black.clone())
            }
        }
    }

    /// Work the lengths out again when the list changed or a file has been
    /// looked at since; otherwise keep them.
    pub(super) fn refresh_lengths(&mut self) {
        let Some(catalog) = self.catalog.as_ref() else { return };
        let probed = catalog.probes_done();
        if self.sched.probed == Some(probed) {
            return;
        }
        self.sched.probed = Some(probed);
        self.sched.lens = crate::report::schedule_lengths(&self.settings, catalog);
        self.sched.total = self.sched.lens.iter().map(|l| l.unwrap_or(0)).sum();
    }

    pub(super) fn schedule_snapshot(&self) -> Option<crate::state::SchedSnap> {
        self.settings.active_schedule()?;
        Some(crate::state::SchedSnap {
            status: self.sched.status,
            late_ms: self.sched.late_ms,
            index: self.sched.index,
            next_start_ms: self.sched.until,
        })
    }

    /// How far behind the clock the list is, in ms, or `None` when what
    /// plays is not in the schedule at all.
    pub(super) fn late_by(&self, index: usize, offset_ms: u64) -> Option<i64> {
        let c = self.current.as_ref()?;
        let at = self.settings.items.iter().position(|i| i.id == c.player.id)?;
        let into = c.player.played_ns(self.item_ns()) / 1_000_000;
        let start = |i: usize| self.sched.lens[..i].iter().map(|l| l.unwrap_or(0)).sum::<u64>() as i64;
        let mut late = start(index) + offset_ms as i64 - (start(at) + into as i64);
        let total = self.sched.total as i64;
        if self.settings.repeat == crate::settings::Repeat::All && total > 0 {
            // Going round: the end of one pass is next to the start of the next.
            late = (late + total / 2).rem_euclid(total) - total / 2;
        }
        Some(late)
    }

    /// The item the schedule moved to has taken over: move it on by the
    /// time it took to open, pictures and sound together, so it is where the
    /// clock is rather than that much behind.
    pub(super) fn catch_up(&mut self, now: i64) {
        let Some((id, asked)) = self.sched.jump.take() else { return };
        self.sched.grace_until = now + super::sched::SETTLE_MS;
        let fps = self.canvas.fps.max(1) as i64;
        let Some(c) = self.current.as_mut().filter(|c| c.player.id == id) else { return };
        let behind = (now - asked).clamp(0, 10_000);
        // The ticks it has played since it took over already count: add only
        // what is missing, or every pick up lands a frame ahead of the clock.
        let missing = ((behind * fps / 1000) as u64).saturating_sub(c.ticks);
        c.ticks += missing;
        c.player.audio().skip((missing * 48_000 / fps as u64) as usize);
    }

    pub(super) fn unschedule(&mut self) {
        self.sched = Default::default();
        if self.mode == Mode::Waiting {
            self.mode = if self.settings.autoplay && !self.settings.items.is_empty() { Mode::Playing } else { Mode::Idle };
        }
    }
}
