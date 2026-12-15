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
    let version = times.iter().flatten().fold(0xcbf2_9ce4_8422_2325u64, |h, (s, e)| (h ^ (*s as u64)).wrapping_mul(0x100_0000_01b3) ^ (*e as u64)) & ((1 << 53) - 1);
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
        (true, Some(s)) => s.status,
        // Not running: say what the clock says.
        (true, None) => match sched.locate(lens, zone, now) {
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
