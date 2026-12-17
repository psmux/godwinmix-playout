//! When an item has run out, how long it runs, and letting it go.

use super::{ItemPlayer, Media, SLACK_NS};
use std::sync::atomic::Ordering;

/// Passes of a file shorter than this are not opened: an extended item that
/// is this close to its end time ends with the pass it is on.
const LAST_PASS_NS: u64 = 20_000_000;

/// Where in the file this pass stops: the item's out point, or sooner, where
/// its play length runs out.
pub(super) fn cut(in_ns: u64, file_out: Option<u64>, play: Option<u64>, before: u64) -> Option<u64> {
    let by_play = play.map(|p| in_ns + p.saturating_sub(before));
    match (file_out, by_play) {
        (Some(o), Some(p)) => Some(o.min(p)),
        (o, p) => o.or(p),
    }
}

impl ItemPlayer {
    /// How much of the item has played at `item_ns`, over every pass.
    pub fn played_ns(&self, item_ns: u64) -> u64 {
        self.before_ns + item_ns.saturating_sub(self.in_ns)
    }

    /// Count `before_ns` of play time before this pass, and move the cut.
    pub fn set_before(&mut self, before_ns: u64) {
        self.before_ns = before_ns;
        self.out_ns = cut(self.in_ns, self.file_out_ns, self.play_ns, before_ns);
    }

    /// Take a new play length while on air.
    pub fn set_play(&mut self, play_ms: u64) {
        self.play_ns = (play_ms > 0).then_some(play_ms * 1_000_000);
        self.set_before(self.before_ns);
    }

    /// Whether the play length has run out at `item_ns`.
    pub fn past_cut(&self, item_ns: u64) -> bool {
        self.out_ns.is_some_and(|o| item_ns >= o)
    }

    /// One pass of the file from its in point to its out point or end.
    fn pass_ns(&self) -> Option<u64> {
        let end = self.status().duration_ns?;
        let end = self.file_out_ns.map_or(end, |o| end.min(o));
        Some(end.saturating_sub(self.in_ns))
    }

    /// For an item extended past its file: the play time before the next
    /// pass, when another pass is due after this one. A picture never needs
    /// one, it just stays up.
    pub fn again(&self) -> Option<u64> {
        let play = self.play_ns?;
        if self.media()? == Media::Picture {
            return None;
        }
        let pass = self.pass_ns().filter(|p| *p > 0)?;
        let next = self.before_ns + pass;
        (play > next + LAST_PASS_NS).then_some(next)
    }

    /// Whether the item has run out at `item_ns`.
    pub fn ended(&mut self, item_ns: u64) -> bool {
        if self.out_ns.is_some_and(|o| item_ns >= o) {
            return true;
        }
        match self.media() {
            None => false,
            Some(Media::Picture) => item_ns >= self.in_ns + self.still_ns,
            Some(Media::Sound) => self.shared.audio.drained(),
            Some(Media::Video) => {
                let s = self.status();
                let last = s.last_pts.unwrap_or(0) + s.frame_ns.unwrap_or(0);
                s.video_done && item_ns + SLACK_NS >= last.max(self.start_ns)
            }
        }
    }

    /// How long the item runs from its start, when that is known.
    pub fn length_ns(&self) -> Option<u64> {
        let end = match self.media() {
            Some(Media::Picture) => Some(self.in_ns + self.still_ns),
            _ => self.status().duration_ns,
        };
        let end = match (end, self.out_ns) {
            (Some(e), Some(o)) => Some(e.min(o)),
            (e, o) => e.or(o),
        };
        end.map(|e| e.saturating_sub(self.in_ns))
    }
}

impl Drop for ItemPlayer {
    fn drop(&mut self) {
        self.shared.stop.store(true, Ordering::Relaxed);
        self.shared.audio.close();
        // Setting a pipeline to NULL can take a moment, and this runs on the
        // output thread: hand it to a thread of its own.
        let decoder = self.shared.decoder.lock().unwrap_or_else(|e| e.into_inner()).take();
        if let Some(d) = decoder {
            let _ = std::thread::Builder::new().name("playout-close".into()).spawn(move || d.close());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::cut;
    const S: u64 = 1_000_000_000;

    #[test]
    fn a_trim_cuts_the_file_at_its_play_length_from_the_in_point() {
        assert_eq!(cut(2 * S, None, Some(65 * S), 0), Some(67 * S));
        assert_eq!(cut(0, Some(50 * S), Some(65 * S), 0), Some(50 * S), "an out point sooner still wins");
        assert_eq!(cut(0, Some(50 * S), None, 0), Some(50 * S));
        assert_eq!(cut(0, None, None, 0), None);
    }

    #[test]
    fn a_later_pass_cuts_where_what_is_left_runs_out() {
        // A 30 s file played for 75 s: the third pass stops 15 s in.
        assert_eq!(cut(0, None, Some(75 * S), 60 * S), Some(15 * S));
        assert_eq!(cut(0, None, Some(75 * S), 80 * S), Some(0), "nothing left stops at once");
    }
}
