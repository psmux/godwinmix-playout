//! Starting an item now, from a command or the schedule.

use super::{Engine, Prepared};
use crate::item::ItemPlayer;
use crate::state::Mode;

impl Engine {
    /// Open `id` at `ms` from its in point, to take over as soon as it has a
    /// picture. The current item plays on until then.
    pub(super) fn play_now(&mut self, id: &str, ms: u64, wraps: bool) {
        let Some(item) = self.settings.items.iter().find(|i| i.id == id).cloned() else {
            self.warn(format!("there is no item '{id}' in this playlist"));
            return;
        };
        if ms == 0 && self.next.as_ref().is_some_and(|n| n.player.id == id && !n.again) {
            // Already open and drawing: take it as it is, which is instant.
            self.pending = self.next.take().map(|n| Prepared { wraps: wraps || n.wraps, ..n });
            if matches!(self.mode, Mode::Idle | Mode::Ended | Mode::Holding | Mode::Waiting) {
                self.mode = Mode::Playing;
            }
            return;
        }
        let before = self.pass_before(&item, ms);
        let start = item.in_ms * 1_000_000 + (ms - before) * 1_000_000;
        let player = ItemPlayer::open(&item, &self.settings, self.canvas, start, before * 1_000_000, self.software_only);
        self.pending = Some(Prepared { player, wraps, again: false });
        if matches!(self.mode, Mode::Idle | Mode::Ended | Mode::Holding | Mode::Waiting) {
            self.mode = Mode::Playing;
        }
    }

    /// `ms` into an item extended past its file's end can be on a later pass
    /// of the file: the play time before that pass.
    fn pass_before(&self, item: &crate::settings::Item, ms: u64) -> u64 {
        let pass = match (item.play_ms > 0, self.catalog.as_ref()) {
            (true, Some(c)) => crate::report::natural_ms(item, &self.settings, c).unwrap_or(0),
            _ => 0,
        };
        if pass == 0 || ms < pass {
            return 0;
        }
        ms / pass * pass
    }

    pub(super) fn current_id(&self) -> Option<String> {
        self.current.as_ref().map(|c| c.player.id.clone())
    }

    /// "Next" means the next item even when the list repeats one.
    pub(super) fn no_repeat_one(&self) -> crate::settings::Repeat {
        match self.settings.repeat {
            crate::settings::Repeat::One => crate::settings::Repeat::All,
            r => r,
        }
    }

    /// Open the first item that plays, to be ready on the start.
    pub(super) fn preroll_first(&mut self) {
        let Some(index) = self.sched.lens.iter().position(|l| *l != Some(0)) else { return };
        let item = self.settings.items[index].clone();
        if self.next.as_ref().is_some_and(|n| n.player.id == item.id && n.player.start_ns == item.in_ms * 1_000_000) {
            return;
        }
        let player = crate::item::ItemPlayer::open(&item, &self.settings, self.canvas, item.in_ms * 1_000_000, 0, self.software_only);
        self.next = Some(super::Prepared { player, wraps: true, again: false });
    }

    pub(super) fn start_scheduled(&mut self) {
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
}
