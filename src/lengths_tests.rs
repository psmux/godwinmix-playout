//! The schedule math for an item with its own end: trimmed, extended, past
//! midnight, moved in the list, and reset.

use super::*;
use crate::schedule::{Schedule, Zone};
use chrono::NaiveDate;

const S: u64 = 1000;

/// UTC, so a clock time is the instant itself.
struct Utc;
impl Zone for Utc {
    fn instant(&self, d: NaiveDate, secs: u32) -> i64 {
        d.and_hms_opt(0, 0, 0).unwrap().and_utc().timestamp_millis() + secs as i64 * 1000
    }
    fn date_of(&self, ms: i64) -> NaiveDate {
        chrono::DateTime::from_timestamp_millis(ms).unwrap().date_naive()
    }
}

fn item(id: &str, play_ms: u64) -> Item {
    Item { id: id.into(), path: format!("{id}.mp4"), title: String::new(), in_ms: 0, out_ms: 0, still_ms: 0, hold: false, play_ms }
}

/// Files of 103 s, 60 s and 30 s.
fn probe(path: &str) -> Option<Probe> {
    let ms = match path {
        "a.mp4" => 103 * S,
        "b.mp4" => 60 * S,
        "c.mp4" => 30 * S,
        _ => return None,
    };
    Some(Probe { kind: "video".into(), duration_ms: Some(ms), ..Default::default() })
}

fn list(items: Vec<Item>) -> Settings {
    Settings { items, ..Default::default() }
}

/// Clock times of every start and end, as `HH:MM:SS`.
fn times(settings: &Settings, start: &str) -> Vec<(String, String)> {
    let sched = Schedule { enabled: true, start: start.into(), date: "2026-12-17".into(), ..Default::default() };
    let now = Utc.instant(NaiveDate::from_ymd_opt(2026, 12, 17).unwrap(), 0);
    let lens = lengths_with(settings, probe);
    let clock = |ms: i64| chrono::DateTime::from_timestamp_millis(ms).unwrap().format("%H:%M:%S").to_string();
    sched.times(&lens, &Utc, now).1.into_iter().map(|t| t.map(|(s, e)| (clock(s), clock(e))).unwrap()).collect()
}

fn pair(a: &str, b: &str) -> (String, String) {
    (a.into(), b.into())
}

#[test]
fn natural_lengths_run_back_to_back() {
    let t = times(&list(vec![item("a", 0), item("b", 0), item("c", 0)]), "17:58:25");
    assert_eq!(t, vec![pair("17:58:25", "18:00:08"), pair("18:00:08", "18:01:08"), pair("18:01:08", "18:01:38")]);
}

#[test]
fn an_earlier_end_trims_the_item_and_moves_every_item_after_it() {
    let t = times(&list(vec![item("a", 65 * S), item("b", 0), item("c", 0)]), "17:58:25");
    assert_eq!(t, vec![pair("17:58:25", "17:59:30"), pair("17:59:30", "18:00:30"), pair("18:00:30", "18:01:00")]);
}

#[test]
fn a_later_end_extends_the_item_and_moves_every_item_after_it() {
    let t = times(&list(vec![item("a", 0), item("b", 150 * S), item("c", 0)]), "17:58:25");
    assert_eq!(t, vec![pair("17:58:25", "18:00:08"), pair("18:00:08", "18:02:38"), pair("18:02:38", "18:03:08")]);
}

#[test]
fn a_moved_item_keeps_its_play_length() {
    let t = times(&list(vec![item("b", 40 * S), item("a", 0), item("c", 0)]), "17:58:25");
    assert_eq!(t, vec![pair("17:58:25", "17:59:05"), pair("17:59:05", "18:00:48"), pair("18:00:48", "18:01:18")]);
    let t = times(&list(vec![item("a", 0), item("c", 0), item("b", 40 * S)]), "17:58:25");
    assert_eq!(t[2], pair("18:00:38", "18:01:18"));
}

#[test]
fn reset_gives_the_natural_end_back() {
    let edited = times(&list(vec![item("a", 65 * S), item("b", 0)]), "17:58:25");
    let reset = times(&list(vec![item("a", 0), item("b", 0)]), "17:58:25");
    assert_eq!(edited[0].1, "17:59:30");
    assert_eq!(reset[0].1, "18:00:08");
    assert_eq!(reset[1], pair("18:00:08", "18:01:08"));
}

#[test]
fn an_end_past_midnight_carries_on_into_the_next_day() {
    let t = times(&list(vec![item("a", 300 * S), item("b", 0)]), "23:58:00");
    assert_eq!(t, vec![pair("23:58:00", "00:03:00"), pair("00:03:00", "00:04:00")]);
}

#[test]
fn a_play_length_is_known_before_the_file_is_looked_at() {
    let s = list(vec![item("new", 20 * S), item("other", 0)]);
    assert_eq!(lengths_with(&s, probe), vec![Some(20 * S), None]);
}

#[test]
fn a_file_that_will_not_play_counts_nothing_whatever_its_play_length() {
    let bad = |_: &str| Some(Probe { error: Some("no decoder".into()), ..Default::default() });
    assert_eq!(lengths_with(&list(vec![item("a", 20 * S)]), bad), vec![Some(0)]);
}

#[test]
fn a_picture_stays_up_for_its_play_length() {
    let pic = |_: &str| Some(Probe { kind: "picture".into(), ..Default::default() });
    let s = list(vec![item("p", 7 * S), item("q", 0)]);
    assert_eq!(lengths_with(&s, pic), vec![Some(7 * S), Some(10 * S)]);
}

#[test]
fn the_play_length_counts_from_the_in_point() {
    let mut a = item("a", 0);
    a.in_ms = 3 * S;
    a.out_ms = 50 * S;
    assert_eq!(lengths_with(&list(vec![a.clone()]), probe), vec![Some(47 * S)]);
    a.play_ms = 120 * S;
    assert_eq!(lengths_with(&list(vec![a]), probe), vec![Some(120 * S)]);
}
