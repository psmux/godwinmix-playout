//! What the control side asks of the output thread. Commands are read at the
//! top of a tick, never waited for.

use super::Engine;
use crate::settings::Settings;
use crate::state::Mode;

#[derive(Debug)]
pub enum Cmd {
    /// New params: the list, the loop, the shuffle.
    Settings(Settings),
    Play,
    Pause,
    /// Play the next item now.
    Next,
    Previous,
    /// Play this item now.
    PlayItem(String),
    /// Play this item after the current one, or forget the cue.
    Cue(Option<String>),
    /// Move in the current item, in milliseconds from its in point.
    Seek(u64),
}

impl Engine {
    pub(super) fn commands(&mut self) {
        while let Ok(cmd) = self.cmds.try_recv() {
            self.command(cmd);
        }
    }

    fn command(&mut self, cmd: Cmd) {
        // On a scheduled list anything but play and new settings is an
        // operator taking over, until play hands it back.
        let takes_over = !matches!(cmd, Cmd::Settings(_) | Cmd::Play);
        if takes_over && self.settings.active_schedule().is_some() {
            self.sched.manual = true;
            self.sched.changed(false);
        }
        match cmd {
            Cmd::Settings(s) => self.new_settings(s),
            Cmd::Play => self.play(),
            Cmd::Pause => {
                if self.mode == Mode::Playing {
                    self.mode = Mode::Paused;
                }
            }
            Cmd::Next => {
                let after = self.queue.after(self.current_id().as_deref(), self.no_repeat_one());
                if let Some(n) = after {
                    self.play_now(&n.id, 0, n.wraps);
                }
            }
            Cmd::Previous => self.previous(),
            Cmd::PlayItem(id) => self.play_now(&id, 0, false),
            Cmd::Cue(id) => {
                self.queue.cue(id);
                self.drop_stale_next();
            }
            Cmd::Seek(ms) => {
                if let Some(id) = self.current_id() {
                    self.play_now(&id, ms, false);
                }
            }
        }
    }

    fn new_settings(&mut self, s: Settings) {
        let current = self.current_id();
        self.queue.update(&s.items, s.shuffle, current.as_deref());
        let was_empty = self.settings.items.is_empty();
        if s.schedule != self.settings.schedule {
            self.sched.manual = false;
        }
        self.sched.changed(s.items != self.settings.items || s.still_seconds != self.settings.still_seconds);
        // A changed list gets every item another try.
        self.errors.clear();
        self.failures_in_row = 0;
        self.settings = s;
        // The item on air takes a new hold or picture time at once; a new in
        // or out point waits for its next play.
        if let Some(c) = self.current.as_mut() {
            if let Some(item) = self.settings.items.iter().find(|i| i.id == c.player.id) {
                c.player.hold = item.hold;
                c.player.still_ns = self.settings.still_ns(item);
                // A new end time counts at once, so the item on air ends on it.
                c.player.set_play(item.play_ms);
            }
        }
        self.drop_stale_next();
        if self.gave_up && !self.settings.items.is_empty() {
            self.gave_up = false;
            self.mode = Mode::Playing;
            self.queue.reset();
        }
        if was_empty && self.mode == Mode::Idle && self.settings.autoplay && !self.settings.items.is_empty() {
            self.mode = Mode::Playing;
        }
    }

    fn play(&mut self) {
        if self.settings.active_schedule().is_some() {
            // Back to the schedule, at the point the clock says.
            self.sched.manual = false;
            self.sched.changed(false);
            if self.mode == Mode::Paused {
                self.mode = Mode::Playing;
            }
            return;
        }
        match self.mode {
            Mode::Paused => self.mode = Mode::Playing,
            Mode::Holding => {
                self.mode = Mode::Playing;
                self.go_next();
            }
            Mode::Idle | Mode::Ended | Mode::Waiting => {
                self.mode = Mode::Playing;
                self.current = None;
                self.failures_in_row = 0;
                self.queue.reset();
            }
            Mode::Playing => {}
        }
    }

    fn previous(&mut self) {
        // Within the first three seconds, the item before; after that, the
        // start of this one, the way every player does it.
        let into = self.item_ns().saturating_sub(self.current.as_ref().map_or(0, |c| c.player.in_ns));
        let id = match self.current_id() {
            Some(c) if into > 3_000_000_000 => Some(c),
            current => self.queue.before(current.as_deref()).or(current),
        };
        if let Some(id) = id {
            self.play_now(&id, 0, false);
        }
    }
}
