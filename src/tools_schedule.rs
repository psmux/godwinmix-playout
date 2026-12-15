//! The `schedule` tool: read the schedule and every item's start and end, or
//! check a new one before it is saved.
//!
//! The schedule is saved in the playlist's params, like the list, so the
//! project file keeps it and a restart finds it. Setting and clearing it is
//! therefore `source.set`, which merges: `{"params": {"schedule": {...}}}`
//! sets it, `{"params": {"schedule": null}}` clears it. This tool answers
//! that exact request with every answer, so an agent can go from a check to
//! a save in one step.

use crate::report_schedule::preview;
use crate::schedule::{LocalZone, Schedule, Zone};
use crate::source::Playout;
use crate::state;
use godwinmix_sdk::prelude::*;
use serde_json::{json, Value};

pub fn call(p: &Playout, args: &Value) -> Result<Value, RpcError> {
    let source = args.get("source").and_then(Value::as_str).unwrap_or_default();
    let snap = state::read(&p.snapshot);
    let lens = match p.catalog.as_ref() {
        Some(c) => crate::report::schedule_lengths(&p.settings, c),
        None => vec![None; p.settings.items.len()],
    };
    let now = crate::schedule_zone::now_ms();
    if args.get("clear").and_then(Value::as_bool) == Some(true) {
        return Ok(json!({
            "said": "to clear the schedule, send the source_set request; the list then plays unscheduled",
            "source_set": {"id": source, "params": {"schedule": null}},
        }));
    }
    let Some(proposed) = args.get("check").filter(|v| v.is_object()) else {
        let mut out = match p.settings.schedule.as_ref() {
            Some(s) => preview(s, &p.settings, &lens, &LocalZone, now, &snap, None),
            None => json!({"status": "off"}),
        };
        out["said"] = json!(said(&out));
        return Ok(out);
    };
    let mut sched: Schedule = serde_json::from_value(proposed.clone())
        .map_err(|e| RpcError::new(codes::INVALID_PARAMS, format!("the schedule did not read: {e}. Check it against the schedule in schemas/playlist.json")))?;
    if sched.repeat == crate::schedule::SchedRepeat::Once && sched.date.is_empty() {
        sched.date = LocalZone.date_of(now).format("%Y-%m-%d").to_string();
    }
    if sched.since_ms == 0 {
        sched.since_ms = now;
    }
    if let Some(why) = sched.problem() {
        return Err(RpcError::new(codes::INVALID_PARAMS, why).with_data(json!({"retryable": false})));
    }
    let mut out = preview(&sched, &p.settings, &lens, &LocalZone, now, &Default::default(), None);
    out["said"] = json!(format!("checked, not saved. {} Send source_set to save it", said(&out)));
    out["source_set"] = json!({"id": source, "params": {"schedule": sched}});
    Ok(out)
}

fn said(s: &Value) -> String {
    let status = s.get("status").and_then(Value::as_str).unwrap_or("off");
    let text = |k: &str| s.get(k).and_then(Value::as_str).map(str::to_string);
    match (status, text("next_start"), text("pass_start"), text("ends")) {
        ("off", ..) => "no schedule".into(),
        ("waiting", Some(n), _, e) => format!("waiting; starts at {n}{}", e.map(|e| format!(", ends at {e}")).unwrap_or_default()),
        (st, _, Some(p), Some(e)) => format!("{st}; this run started at {p} and ends at {e}"),
        (st, ..) => st.to_string(),
    }
}
