//! The output thread plays an item for its play length: a trimmed video stops
//! on the frame its end time falls on and the next item starts the frame
//! after, and an extended one plays its file again, with no gap, until its
//! end time. Short H.264 clips made here with openh264enc, on a made up clock
//! at 10 frames a second, so frames are counted, not timed.

use godwinmix_playout::catalog::Catalog;
use godwinmix_playout::engine::{Clock, Engine, Setup};
use godwinmix_playout::schedule::LocalZone;
use godwinmix_playout::settings::Settings;
use godwinmix_playout::state::{self, SharedSnapshot};
use godwinmix_sdk::media::MediaWriter;
use gstreamer::prelude::*;
use serde_json::json;
use std::sync::atomic::AtomicI64;
use std::sync::{Arc, Mutex};
use std::time::Duration;

struct Lumas(Arc<Mutex<Vec<u8>>>);

impl MediaWriter for Lumas {
    fn write_video(&mut self, _: u64, data: &[u8], _: bool) -> std::io::Result<()> {
        // The middle of the picture: a test clip's colour, away from any edge.
        self.0.lock().unwrap().push(data[data.len() / 3]);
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

/// A two second clip of one colour, or `None` where GStreamer or its
/// encoder is missing.
fn clip(name: &str, pattern: &str) -> Option<String> {
    godwinmix_playout::gst_runtime::locate();
    godwinmix_playout::gst_runtime::ready().ok()?;
    let dir = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("end-time-clips");
    std::fs::create_dir_all(&dir).ok()?;
    let path = dir.join(format!("{name}.mp4"));
    if path.exists() {
        return Some(path.to_string_lossy().into_owned());
    }
    let line = format!(
        "videotestsrc pattern={pattern} num-buffers=20 ! video/x-raw,width=64,height=36,framerate=10/1,format=I420 ! openh264enc ! h264parse ! mp4mux ! filesink location=\"{}\"",
        path.to_string_lossy().replace('\\', "/")
    );
    let pipe = gstreamer::parse::launch(&line).ok()?;
    pipe.set_state(gstreamer::State::Playing).ok()?;
    let bus = pipe.bus()?;
    let done = bus.timed_pop_filtered(gstreamer::ClockTime::from_seconds(20), &[gstreamer::MessageType::Eos, gstreamer::MessageType::Error]);
    let _ = pipe.set_state(gstreamer::State::Null);
    matches!(done.map(|m| m.type_()), Some(gstreamer::MessageType::Eos)).then(|| path.to_string_lossy().into_owned())
}

/// Every picture's colour, as runs: `(luma, frames)`.
fn runs(lumas: &[u8]) -> Vec<(u8, usize)> {
    let mut out: Vec<(u8, usize)> = Vec::new();
    for l in lumas {
        match out.last_mut() {
            Some((v, n)) if v.abs_diff(*l) < 12 => *n += 1,
            _ => out.push((*l, 1)),
        }
    }
    out
}

/// The item on air and its position, after every tick.
type Seen = Vec<(Option<String>, u64)>;

fn play(items: serde_json::Value, ticks: usize) -> (Vec<(u8, usize)>, Seen) {
    let settings = Settings::from_params(&json!({"items": items, "loop": "off", "at_end": "black"})).unwrap();
    let catalog = Catalog::new((64, 36));
    catalog.watch(settings.items.iter().map(|i| i.path.as_str()));
    let lumas = Arc::new(Mutex::new(Vec::new()));
    let snap = SharedSnapshot::default();
    let (_tx, rx) = std::sync::mpsc::channel();
    let mut engine = Engine::new(Setup {
        canvas: serde_json::from_value(json!({"width": 64, "height": 36, "fps": 10})).unwrap(),
        writer: Box::new(Lumas(lumas.clone())),
        reporter: None,
        settings: settings.for_engine(),
        cmds: rx,
        snapshot: snap.clone(),
        software_only: true,
        catalog: Some(catalog),
        clock: Clock::fake(Arc::new(AtomicI64::new(0)), Arc::new(LocalZone)),
    });
    let mut seen = Vec::new();
    for _ in 0..ticks {
        // Real time for the item threads: well ahead of what a tick needs.
        std::thread::sleep(Duration::from_millis(12));
        engine.step().unwrap();
        let s = state::read(&snap);
        seen.push((s.current, s.position_ms));
    }
    drop(_tx);
    let l = lumas.lock().unwrap().clone();
    // Black while the first item opens.
    let mut r = runs(&l);
    while r.first().is_some_and(|r| r.0 < 24) {
        r.remove(0);
    }
    (r, seen)
}

#[test]
fn a_trimmed_item_stops_on_its_end_and_an_extended_one_plays_again_until_its_end() {
    let (Some(red), Some(green), Some(blue)) = (clip("red", "red"), clip("green", "green"), clip("blue", "blue")) else {
        eprintln!("skipped: GStreamer with openh264enc is not here to make the clips");
        return;
    };
    // Red cut to 1.3 s, green two second file played for 5 s, blue as it is.
    let items = json!([
        {"id": "r", "path": red, "play_ms": 1300},
        {"id": "g", "path": green, "play_ms": 5000},
        {"id": "b", "path": blue},
    ]);
    let (runs, seen) = play(items, 110);
    eprintln!("colour runs (luma, frames): {runs:?}");
    let lens: Vec<usize> = runs.iter().map(|r| r.1).collect();
    assert!(runs.len() >= 4, "red, green, blue and black after: {runs:?}");
    assert_eq!(lens[0], 13, "red trimmed to 13 frames: {runs:?}");
    assert_eq!(lens[1], 50, "green extended to 50 frames, three passes with no gap: {runs:?}");
    assert_eq!(lens[2], 20, "blue at its natural length: {runs:?}");
    // The panel sees one item playing on through every pass.
    let green_pos: Vec<u64> = seen.iter().filter(|s| s.0.as_deref() == Some("g")).map(|s| s.1).collect();
    assert!(green_pos.windows(2).all(|w| w[1] >= w[0]), "position only goes forward over passes: {green_pos:?}");
    assert!(green_pos.last().copied().unwrap_or(0) >= 4800, "position counts every pass: {green_pos:?}");
}

#[test]
fn short_play_lengths_cut_back_to_back_items_to_the_frame() {
    let Some(red) = clip("red", "red") else { return };
    let Some(blue) = clip("blue", "blue") else { return };
    let items = json!([{"id": "r", "path": red, "play_ms": 600}, {"id": "b", "path": blue, "play_ms": 1000}]);
    let (runs, _) = play(items, 30);
    assert_eq!(runs.iter().map(|r| r.1).take(2).collect::<Vec<_>>(), vec![6, 10], "{runs:?}");
}

#[test]
fn a_restart_inside_an_extended_item_picks_up_its_later_pass_and_hands_over_on_time() {
    use godwinmix_playout::schedule::Zone;
    use std::sync::atomic::Ordering;
    let (Some(red), Some(green), Some(blue)) = (clip("red", "red"), clip("green", "green"), clip("blue", "blue")) else { return };
    let zone = LocalZone;
    let day = zone.date_of(godwinmix_playout::schedule_zone::now_ms()).succ_opt().unwrap();
    let t0 = zone.instant(day, 12 * 3600);
    let settings = Settings::from_params(&json!({
        "items": [{"id": "r", "path": red, "play_ms": 1300}, {"id": "g", "path": green, "play_ms": 5000}, {"id": "b", "path": blue}],
        "schedule": {"start": "12:00:00", "date": day.format("%Y-%m-%d").to_string(), "at_end": "stop"},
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
    // Back on 4.8 s after the start: green's second pass, 1.5 s into its file.
    let clock = Arc::new(AtomicI64::new(t0 + 4800));
    let lumas = Arc::new(Mutex::new(Vec::new()));
    let snap = SharedSnapshot::default();
    let (_tx, rx) = std::sync::mpsc::channel();
    let mut engine = Engine::new(Setup {
        canvas: serde_json::from_value(json!({"width": 64, "height": 36, "fps": 10})).unwrap(),
        writer: Box::new(Lumas(lumas.clone())),
        reporter: None,
        settings: settings.for_engine(),
        cmds: rx,
        snapshot: snap.clone(),
        software_only: true,
        catalog: Some(catalog),
        clock: Clock::fake(clock.clone(), Arc::new(LocalZone)),
    });
    let mut first_blue = None;
    let mut green_at = None;
    for _ in 0..40 {
        std::thread::sleep(Duration::from_millis(12));
        engine.step().unwrap();
        let now = clock.fetch_add(100, Ordering::Relaxed);
        let s = state::read(&snap);
        if s.current.as_deref() == Some("g") && green_at.is_none() {
            green_at = Some((now - t0, s.position_ms));
        }
        let l = *lumas.lock().unwrap().last().unwrap();
        if std::env::var("TRACE_END").is_ok() { eprintln!("t={} cur={:?} pos={} luma={l}", now - t0, s.current, s.position_ms); }
        if first_blue.is_none() && l.abs_diff(41) < 12 {
            first_blue = Some(now - t0);
        }
    }
    drop(_tx);
    let (at, pos) = green_at.expect("green picked up");
    assert!((pos as i64 - (at - 1300)).abs() <= 200, "green at its clock offset over passes: {pos} ms at {at} ms");
    assert_eq!(first_blue, Some(6300), "blue starts on the frame of 1.3 s + 5 s");
}
