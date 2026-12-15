//! Small JPEG thumbnails for the panel's list, made only when the panel asks.

use crate::media::kind::{sniff, Container};
use crate::media::picture::Scaler;
use crate::media::video_gst::{Pulled, VideoDecoder};
use crate::media::{frame, open_demux, Packet, Res};
use crate::settings::Fit;
use std::path::Path;
use std::time::{Duration, Instant};

/// A `data:image/jpeg` URI, or an empty string for a file with no picture.
pub fn make(path: &Path, width: u32, canvas: (u32, u32)) -> Res<String> {
    let width = width.clamp(32, 640) & !1;
    let height = ((width as u64 * canvas.1 as u64 / canvas.0.max(1) as u64) as u32).max(2) & !1;
    let i420 = match sniff(path)? {
        Container::Picture => crate::media::still::load(path, (width, height), Fit::Fit)?,
        // The hardware decoder can be busy with what is on air and the item
        // after it; a low end GPU may then give nothing. One frame in
        // software is cheap, and only happens once per file.
        Container::Mp4 | Container::Matroska => video_frame(path, (width, height), false).or_else(|_| video_frame(path, (width, height), true))?,
        _ => return Ok(String::new()),
    };
    Ok(format!("data:image/jpeg;base64,{}", base64(&jpeg(&i420, width, height)?)))
}

/// One frame from about a second in, or a third of the way into a short clip.
fn video_frame(path: &Path, size: (u32, u32), software_only: bool) -> Res<Vec<u8>> {
    let mut demux = open_demux(path)?;
    let info = demux.info().clone();
    let track = info.video.as_ref().ok_or("it has no picture")?;
    let at = info.duration_ns.map_or(1_000_000_000, |d| (d / 3).min(1_000_000_000));
    demux.seek(at)?;
    let decoder = VideoDecoder::new(track, software_only)?;
    let deadline = Instant::now() + Duration::from_secs(3);
    let mut scaler = Scaler::new(size.0, size.1, Fit::Fit);
    let mut out = vec![0u8; (size.0 * size.1 * 3 / 2) as usize];
    let mut ended = false;
    while Instant::now() < deadline {
        // Never wait inside `push`: a decoder that has stopped taking data
        // would hold this thread, which also probes every file, for good.
        let full = !decoder.has_room();
        if !ended && !full {
            match demux.next()? {
                Some(Packet::Video { pts, dts, key, data }) => decoder.push(pts, dts, key, data)?,
                Some(Packet::Audio { .. }) => continue,
                None => {
                    decoder.end();
                    ended = true;
                }
            }
        }
        match decoder.pull(if ended || full { 20 } else { 0 }) {
            Pulled::Frame(s) if frame::pts(&s).is_some_and(|p| p + 50_000_000 >= at) || ended => {
                frame::draw(&s, &mut scaler, &mut out)?;
                return Ok(out);
            }
            Pulled::Failed(e) => return Err(e),
            Pulled::End => break,
            _ => {}
        }
    }
    Err("no frame came out of the decoder in time".into())
}

/// I420 to RGB to JPEG, at quality 80.
fn jpeg(i420: &[u8], w: u32, h: u32) -> Res<Vec<u8>> {
    let (wu, hu) = (w as usize, h as usize);
    let (cw, ch) = (wu.div_ceil(2), hu.div_ceil(2));
    let (y, rest) = i420.split_at(wu * hu);
    let (u, v) = rest.split_at(cw * ch);
    let mut rgb = Vec::with_capacity(wu * hu * 3);
    for row in 0..hu {
        for col in 0..wu {
            let yy = (y[row * wu + col] as f32 - 16.0) * 1.164;
            let uu = u[(row / 2) * cw + col / 2] as f32 - 128.0;
            let vv = v[(row / 2) * cw + col / 2] as f32 - 128.0;
            rgb.push((yy + 1.793 * vv).clamp(0.0, 255.0) as u8);
            rgb.push((yy - 0.213 * uu - 0.533 * vv).clamp(0.0, 255.0) as u8);
            rgb.push((yy + 2.112 * uu).clamp(0.0, 255.0) as u8);
        }
    }
    let mut out = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 80)
        .encode(&rgb, w, h, image::ExtendedColorType::Rgb8)
        .map_err(|e| format!("could not make the thumbnail: {e}"))?;
    Ok(out)
}

fn base64(data: &[u8]) -> String {
    const ABC: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
    for chunk in data.chunks(3) {
        let b = [chunk[0], *chunk.get(1).unwrap_or(&0), *chunk.get(2).unwrap_or(&0)];
        let n = ((b[0] as u32) << 16) | ((b[1] as u32) << 8) | b[2] as u32;
        for i in 0..4 {
            if i <= chunk.len() {
                out.push(ABC[(n >> (18 - 6 * i)) as usize & 63] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;
    use std::sync::mpsc::channel;
    use std::time::Duration;

    /// A short 1080p H.264 clip made with GStreamer, larger than the 4 MB the
    /// decoder's queue holds, or None where this
    /// machine has no x264enc to make one with.
    fn clip(name: &str, format: &str) -> Option<PathBuf> {
        use gstreamer::prelude::*;
        crate::gst_runtime::locate();
        crate::gst_runtime::ready().ok()?;
        for e in ["x264enc", "mp4mux", "h264parse", "videotestsrc"] {
            gstreamer::ElementFactory::find(e)?;
        }
        let path = std::env::temp_dir().join(format!("playout-thumb-{}-{name}.mp4", std::process::id()));
        let line = format!(
            "videotestsrc pattern=snow num-buffers=90 ! video/x-raw,format={format},width=1920,height=1080,framerate=30/1 ! x264enc speed-preset=ultrafast bitrate=40000 key-int-max=30 ! h264parse ! mp4mux ! filesink location=\"{}\"",
            path.display().to_string().replace('\\', "/")
        );
        let p = gstreamer::parse::launch(&line).ok()?;
        p.set_state(gstreamer::State::Playing).ok()?;
        let bus = p.bus()?;
        let done = bus.timed_pop_filtered(gstreamer::ClockTime::from_seconds(60), &[gstreamer::MessageType::Eos, gstreamer::MessageType::Error]);
        let _ = p.set_state(gstreamer::State::Null);
        matches!(done.as_ref().map(|m| m.view()), Some(gstreamer::MessageView::Eos(_))).then_some(path)
    }

    /// make() on another thread, or None if it did not come back in time.
    fn make_within(path: PathBuf, secs: u64) -> Option<Result<String, String>> {
        let (tx, rx) = channel();
        std::thread::spawn(move || {
            let _ = tx.send(super::make(&path, 240, (1920, 1080)));
        });
        rx.recv_timeout(Duration::from_secs(secs)).ok()
    }

    #[test]
    fn an_ordinary_clip_gives_a_jpeg() {
        let Some(path) = clip("i420", "I420") else { return eprintln!("skipped: no GStreamer x264enc here") };
        let got = make_within(path.clone(), 20).expect("make() did not come back");
        let _ = std::fs::remove_file(&path);
        assert!(got.expect("no thumbnail").starts_with("data:image/jpeg;base64,/9j/"));
    }

    /// The thread that makes thumbnails also probes every file, so it must
    /// never wait on a decoder. Here nobody takes the decoder's pictures, as
    /// when a busy GPU stops giving any: the queue fills, and a push that
    /// asks `has_room` first never blocks.
    #[test]
    fn a_decoder_nobody_drains_never_blocks_a_push_that_checks_for_room() {
        use crate::media::video_gst::VideoDecoder;
        use crate::media::{open_demux, Packet};
        let Some(path) = clip("stall", "I420") else { return eprintln!("skipped: no GStreamer x264enc here") };
        let (tx, rx) = channel();
        let p = path.clone();
        std::thread::spawn(move || {
            let mut demux = open_demux(&p).expect("the clip opens");
            let track = demux.info().video.clone().expect("the clip has a picture");
            let decoder = VideoDecoder::new(&track, false).expect("a decoder starts");
            let mut pushed = 0;
            let full = loop {
                if !decoder.has_room() {
                    break true;
                }
                match demux.next().expect("the clip reads") {
                    Some(Packet::Video { pts, dts, key, data }) => decoder.push(pts, dts, key, data).expect("the push goes in"),
                    Some(_) => continue,
                    None => break false,
                }
                pushed += 1;
            };
            let _ = tx.send((full, pushed));
        });
        let got = rx.recv_timeout(Duration::from_secs(20));
        let _ = std::fs::remove_file(&path);
        let (full, pushed) = got.expect("a push blocked on a decoder nobody drains");
        assert!(full, "the queue never filled after {pushed} packets, so this proves nothing");
    }

    /// A user's thumbnails all stayed grey: one file the decoder would not
    /// take left `push` waiting on a full queue for ever, and the one
    /// thread that makes thumbnails and probes files never came back.
    #[test]
    fn a_clip_the_decoder_will_not_take_gives_up_in_time() {
        let Some(path) = clip("y444", "Y444") else { return eprintln!("skipped: no GStreamer x264enc here") };
        let got = make_within(path.clone(), 15);
        let _ = std::fs::remove_file(&path);
        assert!(got.is_some(), "make() was still waiting on the decoder after 15 seconds");
    }

    #[test]
    fn base64_matches_the_rfc_examples() {
        assert_eq!(super::base64(b"f"), "Zg==");
        assert_eq!(super::base64(b"fo"), "Zm8=");
        assert_eq!(super::base64(b"foo"), "Zm9v");
        assert_eq!(super::base64(b"foobar"), "Zm9vYmFy");
    }
}
