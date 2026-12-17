//! How long each item plays: its file's length between its in and out
//! points, or the play length an operator set by editing its end time. The
//! schedule works every start and end out from these, so an item keeps its
//! play length wherever it moves in the list.

use crate::catalog::Catalog;
use crate::media::probe::Probe;
use crate::settings::{Item, Settings};

/// How long `item` plays for, once its file has been looked at.
pub fn item_ms(item: &Item, settings: &Settings, catalog: &Catalog) -> Option<u64> {
    length(item, settings, &catalog.probe(&item.path)?)
}

/// Each item's length for the schedule, in list order: `None` while its
/// file has not been looked at, zero for one that will not play.
/// An item with a play length set has that length before its file has been
/// looked at, so the times after it are known at once.
pub fn schedule_lengths(settings: &Settings, catalog: &Catalog) -> Vec<Option<u64>> {
    lengths_with(settings, |path| catalog.probe(path))
}

/// `schedule_lengths` with the probes given, for a test.
pub fn lengths_with(settings: &Settings, probe: impl Fn(&str) -> Option<Probe>) -> Vec<Option<u64>> {
    settings
        .items
        .iter()
        .map(|i| match probe(&i.path) {
            Some(p) => Some(length(i, settings, &p).unwrap_or(0)),
            None => (i.play_ms > 0).then_some(i.play_ms),
        })
        .collect()
}

/// How long `item` plays: its play length when one is set, or else the
/// length of its file between its in and out points.
fn length(item: &Item, settings: &Settings, probe: &Probe) -> Option<u64> {
    if probe.error.is_some() {
        return None;
    }
    if item.play_ms > 0 {
        return Some(item.play_ms);
    }
    natural(item, settings, probe)
}

/// The length of the file between the item's in and out points, whatever
/// play length is set: what one pass of an extended item plays.
pub fn natural_ms(item: &Item, settings: &Settings, catalog: &Catalog) -> Option<u64> {
    let probe = catalog.probe(&item.path)?;
    if probe.error.is_some() {
        return None;
    }
    natural(item, settings, &probe)
}

fn natural(item: &Item, settings: &Settings, probe: &Probe) -> Option<u64> {
    if probe.kind == "picture" {
        let still = Item { play_ms: 0, ..item.clone() };
        return Some(settings.still_ns(&still) / 1_000_000);
    }
    let end = match (probe.duration_ms, item.out_ms) {
        (Some(d), 0) => d,
        (Some(d), o) => d.min(o),
        (None, 0) => return None,
        (None, o) => o,
    };
    Some(end.saturating_sub(item.in_ms))
}

#[cfg(test)]
#[path = "lengths_tests.rs"]
mod tests;
