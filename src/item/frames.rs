//! Taking an item's pictures at the output's pace.

use super::{Frame, ItemPlayer, Media, SLACK_NS};
use std::sync::mpsc::TryRecvError;
use std::sync::Arc;

impl ItemPlayer {
    /// Something to show, or a reason to give up, has arrived.
    pub fn ready(&mut self) -> bool {
        if self.error().is_some() {
            return true;
        }
        match self.media() {
            None => false,
            Some(Media::Sound) => self.shared.audio.frames() > 0 || self.shared.audio.is_done(),
            Some(_) => self.peek().is_some(),
        }
    }

    fn peek(&mut self) -> Option<&Frame> {
        if self.ahead.is_none() {
            match self.frames.try_recv() {
                Ok(f) => self.ahead = Some(f),
                Err(TryRecvError::Empty | TryRecvError::Disconnected) => {}
            }
        }
        self.ahead.as_ref()
    }

    /// The newest frame due at `item_ns`, when it differs from the last one
    /// given. The first frame of an item is given whatever its time, so an
    /// item never opens on the previous item's last picture.
    pub fn frame_at(&mut self, item_ns: u64) -> Option<Frame> {
        let mut chosen = None;
        while let Some(f) = self.peek() {
            if f.pts > item_ns + SLACK_NS && (self.shown_any || chosen.is_some()) {
                break;
            }
            if let Some(skipped) = std::mem::replace(&mut chosen, self.ahead.take()) {
                self.recycle(skipped);
            }
            self.shown_any = true;
        }
        chosen
    }

    /// Give a frame's memory back for the next one.
    pub fn recycle(&self, frame: Frame) {
        if let Ok(data) = Arc::try_unwrap(frame.data) {
            let mut spare = self.shared.spare.lock().unwrap_or_else(|e| e.into_inner());
            if spare.len() < 2 {
                spare.push(data);
            }
        }
    }
}
