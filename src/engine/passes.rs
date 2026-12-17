//! An item extended past its file's end plays the file again: each pass is
//! opened ahead of time like a next item, and takes over with no gap, but
//! it is the same item to the list, the panel and the schedule.

use super::{Current, Engine, Prepared};
use crate::item::ItemPlayer;

impl Engine {
    /// The pass after this one of the item on air, opened as next, when one
    /// is due. Answers whether it did.
    pub(super) fn prepare_pass(&mut self) -> bool {
        let pass = self.current.as_ref().and_then(|c| Some((c.player.id.clone(), c.player.again()?)));
        let Some((item, before)) = pass.and_then(|(id, b)| Some((self.settings.items.iter().find(|i| i.id == id)?.clone(), b))) else {
            return false;
        };
        let player = ItemPlayer::open(&item, &self.settings, self.canvas, item.in_ms * 1_000_000, before, self.software_only);
        self.next = Some(Prepared { player, wraps: false, again: true });
        true
    }

    /// Take `p` over as the next pass of the item on air, or hand it back
    /// when it is an item of its own.
    pub(super) fn take_pass(&mut self, mut p: Prepared) -> Option<Prepared> {
        let on_air = self.current.as_ref().filter(|c| c.player.id == p.player.id);
        let (true, Some(c)) = (p.again, on_air) else { return Some(p) };
        // Count what really played, so the item ends on its time however
        // long each pass ran.
        let played = c.player.played_ns(self.item_ns());
        self.log(format!("another pass of {} after {} ms of it", self.title_of(&p.player.id), played / 1_000_000));
        p.player.set_before(played);
        self.current = Some(Current { player: p.player, ticks: 0 });
        self.failures_in_row = 0;
        None
    }

    /// A pass opened ahead is dropped when the item on air changed, was
    /// edited, or no longer needs it.
    pub(super) fn drop_stale_pass(&mut self) {
        let Some(n) = self.next.as_ref() else { return };
        let same = self.current.as_ref().is_some_and(|c| c.player.id == n.player.id && c.player.again().is_some());
        if !same || !self.settings.items.contains(&n.player.item) {
            self.next = None;
        }
    }
}
