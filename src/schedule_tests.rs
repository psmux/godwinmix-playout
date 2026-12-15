use super::*;
use chrono::NaiveDate;

const H: i64 = 3_600_000;
const M: i64 = 60_000;

/// A zone at UTC+0 that moves to UTC+1 at `spring` and back at `autumn`
/// (both instants), the way a daylight saving zone does.
struct Fake {
    spring: i64,
    autumn: i64,
}

impl Fake {
    fn plain() -> Fake {
        Fake { spring: i64::MAX, autumn: i64::MAX }
    }
    fn offset(&self, utc: i64) -> i64 {
        if utc >= self.spring && utc < self.autumn { H } else { 0 }
    }
}

impl Zone for Fake {
    fn instant(&self, d: NaiveDate, secs: u32) -> i64 {
        let naive = d.and_hms_opt(0, 0, 0).unwrap().and_utc().timestamp_millis() + secs as i64 * 1000;
        let mut found: Vec<i64> = [0, H].iter().map(|o| naive - o).filter(|u| self.offset(*u) == naive - u).collect();
        found.sort();
        found.first().copied().unwrap_or(naive - self.offset(naive - 3 * H))
    }
    fn date_of(&self, ms: i64) -> NaiveDate {
        chrono::DateTime::from_timestamp_millis(ms + self.offset(ms)).unwrap().date_naive()
    }
}

fn day(s: &str) -> i64 {
    NaiveDate::parse_from_str(s, "%Y-%m-%d").unwrap().and_hms_opt(0, 0, 0).unwrap().and_utc().timestamp_millis()
}

fn once(date: &str, start: &str) -> Schedule {
    Schedule { start: start.into(), date: date.into(), ..Default::default() }
}

fn lens(v: &[u64]) -> Vec<Option<u64>> {
    v.iter().map(|l| Some(*l)).collect()
}

#[test]
fn waits_for_the_start_then_chains_each_item_from_the_last_end() {
    let s = once("2026-12-15", "18:00");
    let z = Fake::plain();
    let t0 = day("2026-12-15") + 18 * H;
    let l = lens(&[60_000, 30_000, 90_000]);
    assert_eq!(s.locate(&l, &z, t0 - 1), Where::Waiting { until: Some(t0), after: false });
    assert_eq!(s.locate(&l, &z, t0), Where::Playing { index: 0, offset_ms: 0, pass_ms: t0 });
    assert_eq!(s.locate(&l, &z, t0 + 70_000), Where::Playing { index: 1, offset_ms: 10_000, pass_ms: t0 });
    let (_, times) = s.times(&l, &z, t0 - 5);
    assert_eq!(times, vec![Some((t0, t0 + M)), Some((t0 + M, t0 + 90_000)), Some((t0 + 90_000, t0 + 180_000))]);
    assert_eq!(s.locate(&l, &z, t0 + 180_000), Where::Waiting { until: None, after: true });
}

#[test]
fn adding_removing_and_reordering_move_the_times_after_the_change() {
    let s = once("2026-12-15", "10:00:00");
    let z = Fake::plain();
    let t0 = day("2026-12-15") + 10 * H;
    let ends = |l: &[u64]| s.times(&lens(l), &z, t0).1.iter().map(|t| t.unwrap().1 - t0).collect::<Vec<_>>();
    assert_eq!(ends(&[10, 20, 30]), vec![10, 30, 60]);
    assert_eq!(ends(&[10, 5, 20, 30]), vec![10, 15, 35, 65]);
    assert_eq!(ends(&[10, 30]), vec![10, 40]);
    assert_eq!(ends(&[30, 10, 20]), vec![30, 40, 60]);
}

#[test]
fn unknown_lengths_hold_the_times_after_them_and_skipped_items_take_none() {
    let s = once("2026-12-15", "10:00");
    let z = Fake::plain();
    let t0 = day("2026-12-15") + 10 * H;
    let l = vec![Some(1000), None, Some(1000)];
    assert_eq!(s.times(&l, &z, t0).1, vec![Some((t0, t0 + 1000)), None, None]);
    assert_eq!(s.locate(&l, &z, t0 + 500), Where::Playing { index: 0, offset_ms: 500, pass_ms: t0 });
    assert_eq!(s.locate(&l, &z, t0 + 1500), Where::Unknown);
    // A file that will not play counts nothing and the next takes its place.
    assert_eq!(s.locate(&lens(&[1000, 0, 1000]), &z, t0 + 1500), Where::Playing { index: 2, offset_ms: 500, pass_ms: t0 });
}

#[test]
fn a_past_start_picks_up_at_the_right_point_as_after_a_restart() {
    let s = once("2026-12-15", "09:00");
    let z = Fake::plain();
    let t0 = day("2026-12-15") + 9 * H;
    let l = lens(&[20 * M as u64, 20 * M as u64, 20 * M as u64]);
    assert_eq!(s.locate(&l, &z, t0 + 45 * M), Where::Playing { index: 2, offset_ms: 5 * M as u64, pass_ms: t0 });
}

#[test]
fn a_list_running_past_midnight_carries_on_into_the_next_day() {
    let s = once("2026-12-15", "23:50");
    let z = Fake::plain();
    let t0 = day("2026-12-15") + 23 * H + 50 * M;
    let l = lens(&[15 * M as u64, 15 * M as u64]);
    assert_eq!(s.locate(&l, &z, day("2026-12-16") + 10 * M), Where::Playing { index: 1, offset_ms: 5 * M as u64, pass_ms: t0 });
}

#[test]
fn daily_set_after_todays_time_waits_for_tomorrow_but_a_restart_resumes() {
    let z = Fake::plain();
    let set_at = day("2026-12-15") + 10 * H;
    let s = Schedule { start: "09:30".into(), repeat: SchedRepeat::Daily, since_ms: set_at, ..Default::default() };
    let l = lens(&[2 * H as u64]);
    let tomorrow = day("2026-12-16") + 9 * H + 30 * M;
    assert_eq!(s.locate(&l, &z, set_at), Where::Waiting { until: Some(tomorrow), after: false });
    assert_eq!(s.locate(&l, &z, tomorrow + 40 * M), Where::Playing { index: 0, offset_ms: 40 * M as u64, pass_ms: tomorrow });
    assert_eq!(s.locate(&l, &z, tomorrow + 3 * H), Where::Waiting { until: Some(tomorrow + 24 * H), after: true });
}

#[test]
fn chosen_weekdays_skip_the_others() {
    let z = Fake::plain();
    // 2026-12-18 is a Friday, 2026-12-21 the Monday after.
    let s = Schedule { start: "08:00".into(), repeat: SchedRepeat::Days, days: vec!["mon".into(), "fri".into()], ..Default::default() };
    let (_, next) = s.around(&z, day("2026-12-18") + 9 * H);
    assert_eq!(next, Some(day("2026-12-21") + 8 * H));
}

#[test]
fn loop_goes_round_on_the_clock_until_the_next_start() {
    let z = Fake::plain();
    let mut s = once("2026-12-15", "12:00");
    s.at_end = SchedEnd::Loop;
    let t0 = day("2026-12-15") + 12 * H;
    let l = lens(&[1000, 2000]);
    assert_eq!(s.locate(&l, &z, t0 + 3000 * 5 + 1500), Where::Playing { index: 1, offset_ms: 500, pass_ms: t0 + 15_000 });
}

#[test]
fn in_and_out_points_and_picture_times_are_the_lengths_given() {
    // The lengths come from report::schedule_lengths; here, that a trimmed
    // 7 s and a 4 s picture chain as 7 then 4.
    let s = once("2026-12-15", "07:00");
    let z = Fake::plain();
    let t0 = day("2026-12-15") + 7 * H;
    assert_eq!(s.times(&lens(&[7000, 4000]), &z, t0).1[1], Some((t0 + 7000, t0 + 11_000)));
}

#[test]
fn daylight_saving_follows_local_time_for_the_start_and_real_time_after() {
    // Clocks go forward at 01:00 UTC on 2026-03-29.
    let spring = day("2026-03-29") + H;
    let z = Fake { spring, autumn: i64::MAX };
    let s = Schedule { start: "18:00".into(), repeat: SchedRepeat::Daily, ..Default::default() };
    let (_, next) = s.around(&z, day("2026-03-28") + 19 * H);
    // 18:00 local the day after is 17:00 UTC: 23 hours later, not 24.
    assert_eq!(next, Some(day("2026-03-29") + 17 * H));
    // A start inside the skipped hour moves on by the skip.
    let gap = Schedule { start: "01:30".into(), date: "2026-03-29".into(), ..Default::default() };
    assert_eq!(gap.around(&z, day("2026-03-30")).0, Some(day("2026-03-29") + H + 30 * M));
    // A repeated hour in autumn takes the first.
    let autumn = day("2026-10-25") + H;
    let z = Fake { spring, autumn };
    let rep = Schedule { start: "01:30".into(), date: "2026-10-25".into(), ..Default::default() };
    assert_eq!(rep.around(&z, day("2026-10-26")).0, Some(day("2026-10-25") + 30 * M));
}

#[test]
fn the_real_local_zone_round_trips_a_date() {
    let z = LocalZone;
    let d = NaiveDate::from_ymd_opt(2026, 12, 15).unwrap();
    assert_eq!(z.date_of(z.instant(d, 12 * 3600)), d);
}

#[test]
fn bad_settings_say_what_to_fix() {
    assert!(once("2026-12-15", "25:00").problem().unwrap().contains("HH:MM"));
    assert!(once("", "10:00").problem().unwrap().contains("YYYY-MM-DD"));
    assert!(once("2026-12-15", "10:00:05").problem().is_none());
    let days = Schedule { start: "10:00".into(), repeat: SchedRepeat::Days, ..Default::default() };
    assert!(days.problem().is_some());
}
