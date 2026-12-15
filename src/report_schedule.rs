//! The schedule part of the `state` answer and of the `schedule` tool: the
//! settings, where the list is against the clock, and every item's start
//! and end.

use crate::catalog::Catalog;
use crate::schedule::{LocalZone, Schedule, Where, Zone};
use crate::settings::Settings;
use crate::state::{SchedStatus, Snapshot};
use chrono::{Local, TimeZone};
use serde_json::{json, Value};

/// A local clock time, `HH:MM:SS`, as the machine the mixer runs on reads it.
pub fn clock_at(ms: i64) -> String {
    Local.timestamp_millis_opt(ms).earliest().map_or_else(String::new, |t| t.format("%H:%M:%S").to_string())
}

/// `None` when the list has no schedule. `times_since` is the `version` of
/// an earlier answer: when the times have not moved since, `items` is left
/// out, which keeps a panel polling a long list cheap.
pub fn schedule(settings: &Settings, snap: &Snapshot, catalog: &Catalog, times_since: Option<u64>) -> Value {
    let Some(sched) = settings.schedule.as_ref() else { return Value::Null };
    let now = crate::schedule_zone::now_ms();
    let lens = crate::report::schedule_lengths(settings, catalog);
    preview(sched, settings, &lens, &LocalZone, now, snap, times_since)
}

pub fn preview(sched: &Schedule, settings: &Settings, lens: &[Option<u64>], zone: &dyn Zone, now: i64, snap: &Snapshot, since: Option<u64>) -> Value {
    let (pass, times) = sched.times(lens, zone, now);
    let version = times_version(settings.items.iter().map(|i| i.id.as_str()), &times);
    let unchanged = since == Some(version);
    let items: Vec<Value> = settings
        .items
        .iter()
        .zip(&times)
        .map(|(i, t)| match t {
            Some((s, e)) => json!({"id": i.id, "start_ms": s, "end_ms": e, "start": clock_at(*s), "end": clock_at(*e), "length_ms": e - s}),
            None => json!({"id": i.id, "start_ms": null, "end_ms": null}),
        })
        .collect();
    let status = match (sched.active(), snap.schedule.as_ref()) {
        (false, _) => SchedStatus::Off,
        (true, Some(s)) if s.status != SchedStatus::Off => s.status,
        // Not running yet, or the output has not looked at the new schedule
        // yet: say what the clock says, never "off" for a schedule that is on.
        (true, _) => match sched.locate(lens, zone, now) {
            Where::Playing { .. } => SchedStatus::Running,
            Where::Waiting { until: None, after: true } => SchedStatus::Ended,
            Where::Waiting { .. } => SchedStatus::Waiting,
            Where::Unknown => SchedStatus::Late,
        },
    };
    let ends = times.last().copied().flatten().map(|(_, e)| e);
    let next = sched.around(zone, now).1;
    json!({
        "settings": sched,
        "active": sched.active(),
        "problem": sched.problem(),
        "status": status,
        "late_ms": snap.schedule.as_ref().map(|s| s.late_ms),
        "on_index": snap.schedule.as_ref().and_then(|s| s.index),
        "pass_start_ms": pass,
        "pass_start": pass.map(clock_at),
        "ends_ms": ends,
        "ends": ends.map(clock_at),
        "next_start_ms": next,
        "next_start": next.map(clock_at),
        "unknown_lengths": lens.iter().filter(|l| l.is_none()).count(),
        "now_ms": now,
        "version": version,
        "items_unchanged": unchanged,
        "items": if unchanged { Value::Null } else { Value::Array(items) },
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::SchedSnap;

    #[test]
    fn a_schedule_that_is_on_never_reports_off() {
        let zone = LocalZone;
        let now = crate::schedule_zone::now_ms();
        let tomorrow = zone.date_of(now).succ_opt().unwrap();
        let sched = Schedule { enabled: true, start: "12:00".into(), date: tomorrow.format("%Y-%m-%d").to_string(), ..Default::default() };
        assert!(sched.active());
        // The output has not looked at the schedule yet and still says off.
        let snap = Snapshot { schedule: Some(SchedSnap::default()), ..Default::default() };
        let v = preview(&sched, &Settings::default(), &[], &zone, now, &snap, None);
        assert_eq!(v["status"], "waiting");
        let off = Schedule { enabled: false, ..sched };
        assert_eq!(preview(&off, &Settings::default(), &[], &zone, now, &snap, None)["status"], "off");
    }
}

/// A hash of every item's id, start and end, in list order, that a panel
/// sends back as `times_since`. Each value gets its own multiply: folding an
/// end and the next start into one step cancelled them, so only the first
/// start and the last end counted, and a reordered list kept its version
/// while the panel kept showing the old times.
pub fn times_version<'a>(ids: impl Iterator<Item = &'a str>, times: &[Option<(i64, i64)>]) -> u64 {
    const PRIME: u64 = 0x100_0000_01b3;
    let mix = |h: u64, v: u64| (h ^ v).wrapping_mul(PRIME);
    let mut h = 0xcbf2_9ce4_8422_2325u64;
    for (id, t) in ids.zip(times) {
        h = id.bytes().fold(h, |h, b| mix(h, u64::from(b)));
        let (s, e) = t.unwrap_or((-1, -1));
        h = mix(mix(h, s as u64), e as u64);
    }
    h & ((1 << 53) - 1)
}

#[cfg(test)]
mod version_tests {
    use super::times_version;

    fn back_to_back(lens: &[i64]) -> Vec<Option<(i64, i64)>> {
        let mut at = 1_797_369_180_000;
        lens.iter().map(|l| { let t = (at, at + l); at += l; Some(t) }).collect()
    }

    #[test]
    fn a_reordered_list_has_a_new_version() {
        let a = times_version(["a", "b", "c"].into_iter(), &back_to_back(&[27_237, 23_963, 32_670]));
        let b = times_version(["c", "b", "a"].into_iter(), &back_to_back(&[32_670, 23_963, 27_237]));
        assert_ne!(a, b);
    }

    #[test]
    fn swapping_two_items_of_one_length_has_a_new_version() {
        let t = back_to_back(&[30_000, 30_000]);
        assert_ne!(times_version(["a", "b"].into_iter(), &t), times_version(["b", "a"].into_iter(), &t));
    }

    #[test]
    fn the_same_times_keep_their_version() {
        let t = back_to_back(&[1_000, 2_000]);
        assert_eq!(times_version(["a", "b"].into_iter(), &t), times_version(["a", "b"].into_iter(), &t));
    }
}
