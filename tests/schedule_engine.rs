//! The output thread on a made up clock: a scheduled list starts on the
//! frame of its start time, and a restart mid run picks up the right item at
//! the right point, never the top. Pictures only, so no decoder is needed,
//! and the clock moves a tenth of a second a tick, much faster than real.

use godwinmix_playout::catalog::Catalog;
use godwinmix_playout::engine::{Clock, Engine, Setup};
use godwinmix_playout::schedule::{LocalZone, Zone};
use godwinmix_playout::settings::Settings;
use godwinmix_playout::state::{self, Mode, SchedStatus, SharedSnapshot};
use godwinmix_sdk::media::MediaWriter;
use serde_json::json;
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// Keeps the first luma byte of every picture: enough to tell the colours apart.
struct Lumas(Arc<Mutex<Vec<u8>>>);

impl MediaWriter for Lumas {
    fn write_video(&mut self, _: u64, data: &[u8], _: bool) -> std::io::Result<()> {
        self.0.lock().unwrap().push(data[0]);
        Ok(())
    }
    fn write_audio(&mut self, _: u64, _: &[u8]) -> std::io::Result<()> {
        Ok(())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
    fn finish(&mut self) -> std::io::Result<()> {
        Ok(())
    }
    fn describe(&self) -> String {
        "test".into()
    }
}

fn pictures() -> Vec<String> {
    let dir = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("sched-pictures");
    std::fs::create_dir_all(&dir).unwrap();
    [[220u8, 0, 0], [0, 200, 0], [0, 0, 220]]
        .iter()
        .enumerate()
        .map(|(i, rgb)| {
            let path = dir.join(format!("p{i}.png"));
            image::RgbImage::from_pixel(32, 18, image::Rgb(*rgb)).save(&path).unwrap();
            path.to_string_lossy().into_owned()
        })
        .collect()
}

struct Rig {
    engine: Engine,
    clock: Arc<AtomicI64>,
    lumas: Arc<Mutex<Vec<u8>>>,
    snap: SharedSnapshot,
}

fn rig(settings: &Settings, catalog: &Catalog, at: i64) -> Rig {
    let clock = Arc::new(AtomicI64::new(at));
    let lumas = Arc::new(Mutex::new(Vec::new()));
    let snap = SharedSnapshot::default();
    let (_tx, rx) = std::sync::mpsc::channel();
    let engine = Engine::new(Setup {
        canvas: serde_json::from_value(json!({"width": 64, "height": 36, "fps": 10})).unwrap(),
        writer: Box::new(Lumas(lumas.clone())),
        reporter: None,
        settings: settings.for_engine(),
        cmds: rx,
        snapshot: snap.clone(),
        software_only: true,
        catalog: Some(catalog.clone()),
        clock: Clock::fake(clock.clone(), Arc::new(LocalZone)),
    });
    std::mem::forget(_tx);
    Rig { engine, clock, lumas, snap }
}

impl Rig {
    /// One tick, the clock a tenth of a second on, with a moment of real
    /// time for the item threads. Answers the picture's luma.
    fn step(&mut self) -> u8 {
        std::thread::sleep(Duration::from_millis(4));
        self.engine.step().unwrap();
        self.clock.fetch_add(100, Ordering::Relaxed);
        *self.lumas.lock().unwrap().last().unwrap()
    }
}

fn setup() -> (Settings, Catalog, i64) {
    let paths = pictures();
    let zone = LocalZone;
    let day = zone.date_of(godwinmix_playout::schedule_zone::now_ms()).succ_opt().unwrap();
    let t0 = zone.instant(day, 12 * 3600);
    let items: Vec<_> = paths.iter().enumerate().map(|(i, p)| json!({"id": format!("p{i}"), "path": p, "still_ms": 2000})).collect();
    let settings = Settings::from_params(&json!({
        "items": items,
        "schedule": {"start": "12:00:00", "date": day.format("%Y-%m-%d").to_string(), "before": "black", "at_end": "stop"},
    }))
    .unwrap();
    let catalog = Catalog::new((64, 36));
    catalog.watch(settings.items.iter().map(|i| i.path.as_str()));
    for _ in 0..500 {
        if catalog.probes_done() >= 3 {
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    (settings, catalog, t0)
}

#[test]
fn a_scheduled_list_starts_on_the_frame_and_resumes_mid_list_after_a_restart() {
    let (settings, catalog, t0) = setup();
    let mut r = rig(&settings, &catalog, t0 - 3000);
    let black = r.step();
    let mut seen = Vec::new();
    for _ in 1..30 {
        seen.push(r.step());
    }
    assert!(seen.iter().all(|l| *l == black), "black before the start: {seen:?}");
    assert_eq!(state::read(&r.snap).mode, Mode::Waiting);
    // The tick at the start time itself shows the first picture.
    let red = r.step();
    assert_ne!(red, black, "the first item is on air on the frame of its start");
    let first: Vec<u8> = (0..19).map(|_| r.step()).collect();
    assert!(first.iter().all(|l| *l == red), "the first item for two seconds: {first:?}");
    let green = r.step();
    assert_ne!(green, red, "the second item at exactly two seconds");
    drop(r);

    // A restart three seconds in: the second item, a second into it.
    let mut r = rig(&settings, &catalog, t0 + 3000);
    let mut after = Vec::new();
    for _ in 0..8 {
        // Real time for the item to open: a restart opens it cold.
        std::thread::sleep(Duration::from_millis(30));
        after.push(r.step());
    }
    after.retain(|l| *l != black);
    assert!(!after.is_empty() && after.iter().all(|l| *l == green), "picks up the second item, never the top: {after:?}");
    let s = state::read(&r.snap);
    assert_eq!(s.current.as_deref(), Some("p1"));
    assert!(s.position_ms >= 1000 && s.position_ms < 2000, "at the clock's offset: {}", s.position_ms);
    assert_eq!(s.schedule.map(|s| s.status), Some(SchedStatus::Running));

    // A stall: the clock runs on 1.8 s while the list stands still. Left
    // alone the third item would start late, from its top; the next look
    // moves the list to where the clock says, 1.6 s into the third item.
    r.clock.fetch_add(1800, Ordering::Relaxed);
    // The move opens the third item cold: give it real time to open.
    for _ in 0..20 {
        std::thread::sleep(Duration::from_millis(30));
        r.step();
        if state::read(&r.snap).current.as_deref() == Some("p2") {
            break;
        }
    }
    let s = state::read(&r.snap);
    assert_eq!(s.current.as_deref(), Some("p2"));
    assert!(s.position_ms >= 1600, "caught up with the clock, not chained late: {} ms", s.position_ms);
}

#[test]
fn a_list_without_a_schedule_plays_from_the_top_at_once() {
    let (mut settings, catalog, t0) = setup();
    settings.schedule = None;
    let mut r = rig(&settings, &catalog, t0 - 60_000);
    let lumas: Vec<u8> = (0..10).map(|_| r.step()).collect();
    assert_eq!(state::read(&r.snap).mode, Mode::Playing);
    assert!(state::read(&r.snap).schedule.is_none());
    assert!(lumas.iter().any(|l| *l != lumas[0]) || state::read(&r.snap).current.as_deref() == Some("p0"));
}
