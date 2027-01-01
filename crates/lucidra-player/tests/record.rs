// SPDX-License-Identifier: GPL-3.0-or-later
//! AC-RL-1 to 6: a live link recorded by the real engine, from a small server on this computer that sends a
//! stream as fast as it plays, as a camera or a radio does. Needs ffmpeg and ffprobe (Linux CI has them).
mod support;

use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::mpsc;
use std::time::{Duration, Instant};

use lucidra_player::mpv::video::VideoMpv;
use lucidra_player::{VideoEngine, VideoEvent, VideoOptions};

fn serial() -> std::sync::MutexGuard<'static, ()> {
    static SERIAL: std::sync::Mutex<()> = std::sync::Mutex::new(());
    SERIAL.lock().unwrap_or_else(|e| e.into_inner())
}

/// A stream of `secs` seconds, and its address: sent at the speed it plays at, then the server is gone.
fn live(dir: &Path, radio: bool, secs: u32) -> String {
    let file = dir.join(if radio { "radio.mp3" } else { "cam.ts" });
    let sound = format!("sine=frequency=440:duration={secs}");
    let picture = format!("testsrc2=size=320x180:rate=25:duration={secs}");
    let mut c = Command::new("ffmpeg");
    c.args(["-v", "error", "-y"]);
    if !radio {
        c.args(["-f", "lavfi", "-i", &picture]);
    }
    c.args(["-f", "lavfi", "-i", &sound]);
    if !radio {
        c.args(["-c:v", "libx264", "-preset", "ultrafast", "-g", "25"])
            .args(["-pix_fmt", "yuv420p", "-c:a", "aac"]);
    }
    assert!(c.arg(&file).status().is_ok_and(|s| s.success()), "ffmpeg");
    let bytes = std::fs::read(&file).unwrap();
    let server = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = server.local_addr().unwrap().port();
    std::thread::spawn(move || {
        // (mpv may ask twice: once to see what it is)
        for to in server.incoming().take(3) {
            let (Ok(mut to), bytes) = (to, bytes.clone()) else {
                return;
            };
            std::thread::spawn(move || {
                let _ = to.read(&mut [0; 4096]);
                let kind = if radio { "audio/mpeg" } else { "video/mp2t" };
                let _ = write!(
                    to,
                    "HTTP/1.0 200 OK\r\nContent-Type: {kind}\r\nConnection: close\r\n\r\n"
                );
                // (a second at once, then as it plays, in steps of 40 ms)
                let step = (bytes.len() / (secs as usize * 25)).max(1);
                let begun = Instant::now();
                for (n, part) in bytes.chunks(step).enumerate() {
                    let due = Duration::from_millis(40) * (n as u32).saturating_sub(25);
                    std::thread::sleep(due.saturating_sub(begun.elapsed()));
                    if to.write_all(part).is_err() {
                        return;
                    }
                }
            });
        }
    });
    let name = if radio { "radio.mp3" } else { "cam.ts" };
    format!("http://127.0.0.1:{port}/{name}")
}

/// The engine, playing the link.
fn watch(address: &str) -> (VideoMpv, mpsc::Receiver<VideoEvent>) {
    let (to, from) = mpsc::channel();
    let options = VideoOptions {
        audio_out: Some("null".into()),
        ..VideoOptions::default()
    };
    let engine = VideoMpv::new(&options, move |e| {
        let _ = to.send(e);
    })
    .expect("mpv starts");
    engine.load(Path::new(address), 0.0, false);
    wait(&from, 15, |e| matches!(e, VideoEvent::Live));
    (engine, from)
}

fn wait(rx: &mpsc::Receiver<VideoEvent>, secs: u64, want: impl Fn(&VideoEvent) -> bool) {
    let end = Instant::now() + Duration::from_secs(secs);
    let mut seen = Vec::new();
    while let Ok(e) = rx.recv_timeout(end.saturating_duration_since(Instant::now())) {
        if want(&e) {
            return;
        }
        if !matches!(e, VideoEvent::Frame) {
            seen.push(e);
        }
    }
    panic!("not told in {secs} s: {seen:?}");
}

fn nap(secs: u64) {
    std::thread::sleep(Duration::from_secs(secs));
}

fn probe(file: &Path, entries: &str) -> String {
    let out = Command::new("ffprobe")
        .args(["-v", "error", "-show_entries", entries, "-of", "csv=p=0"])
        .arg(file)
        .output()
        .expect("ffprobe");
    let out = String::from_utf8_lossy(&out.stdout);
    let mut words: Vec<&str> = out.split_whitespace().collect();
    words.sort_unstable();
    words.join(" ")
}

/// Its length, once it was read from end to end without an error.
fn length(file: &Path) -> f64 {
    let out = Command::new("ffmpeg")
        .args(["-v", "error", "-i"])
        .arg(file)
        .args(["-f", "null", "-"])
        .output()
        .expect("ffmpeg");
    let said = String::from_utf8_lossy(&out.stderr);
    assert!(said.is_empty(), "{}: {said}", file.display());
    probe(file, "format=duration").parse().expect("a length")
}

/// How many pictures it has, and the longest time between two.
fn pictures(file: &Path) -> (usize, f64) {
    let out = Command::new("ffprobe")
        .args(["-v", "error", "-select_streams", "v", "-show_entries"])
        .args(["packet=pts_time", "-of", "csv=p=0"])
        .arg(file)
        .output()
        .expect("ffprobe");
    let mut at: Vec<f64> = String::from_utf8_lossy(&out.stdout)
        .lines()
        .filter_map(|l| l.trim_end_matches(',').parse().ok())
        .collect();
    at.sort_by(f64::total_cmp);
    let gap = at.windows(2).map(|w| w[1] - w[0]).fold(0.0, f64::max);
    (at.len(), gap)
}

fn ready() -> bool {
    support::need_ffmpeg() && support::mpv_here()
}

/// What is in the folder the recordings go to.
fn left(folder: &Path) -> Vec<String> {
    let mut v: Vec<String> = std::fs::read_dir(folder)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    v.sort();
    v
}

fn folder(dir: &Path) -> PathBuf {
    let to = dir.join("made");
    std::fs::create_dir(&to).unwrap();
    to
}

const ENDED: fn(&VideoEvent) -> bool = |e| matches!(e, VideoEvent::Recorded(Ok(())));

/// AC-RL-3: from what is on screen until it is stopped, as it came; the film plays on.
/// AC-RL-4: a pause and a step back leave no hole.
#[test]
fn ac_rl_3_a_live_link_is_recorded_while_it_is_paused_and_taken_back() {
    let _one = serial();
    if !ready() {
        return;
    }
    let dir = support::temp_dir("record");
    let to = folder(&dir);
    let (engine, rx) = watch(&live(&dir, false, 40));
    nap(3);
    let file = to.join("Camera.mkv");
    engine.record(&file);
    nap(2);
    engine.set_paused(true);
    nap(4);
    engine.set_paused(false);
    nap(1);
    engine.seek(2.0, true);
    nap(3);
    engine.record_stop();
    wait(&rx, 10, ENDED);
    assert_eq!(probe(&file, "stream=codec_name"), "aac h264");
    let long = length(&file);
    let (count, gap) = pictures(&file);
    assert!((9.0..13.5).contains(&long), "{long} s of 10");
    assert!(gap < 0.1 && count as f64 > long * 24.0, "{count}, {gap}");
    assert_eq!(left(&to), ["Camera.mkv"], "nothing else is left there");
    // and again, in the same film
    let second = to.join("Camera (2).mkv");
    engine.record(&second);
    nap(2);
    engine.record_stop();
    wait(&rx, 10, ENDED);
    assert!(length(&second) > 1.0);
}

/// AC-RL-6: the link stops, or the film is closed, or Nyra: what came until then is whole.
#[test]
fn ac_rl_6_what_came_is_kept_when_it_ends() {
    let _one = serial();
    if !ready() {
        return;
    }
    let dir = support::temp_dir("record-ends");
    let to = folder(&dir);
    // (the server goes away after 7 s)
    let (engine, rx) = watch(&live(&dir, false, 7));
    let file = to.join("gone.mkv");
    engine.record(&file);
    wait(&rx, 30, |e| matches!(e, VideoEvent::Ended));
    engine.record_stop();
    wait(&rx, 10, ENDED);
    let long = length(&file);
    assert!((5.0..7.5).contains(&long), "{long}");
    // the film is closed
    engine.load(Path::new(&live(&dir, false, 30)), 0.0, false);
    wait(&rx, 15, |e| matches!(e, VideoEvent::Live));
    let file = to.join("closed.mkv");
    engine.record(&file);
    nap(3);
    engine.stop();
    wait(&rx, 10, |e| matches!(e, VideoEvent::Recorded(_)));
    assert!(length(&file) > 2.0);
    // the engine goes
    engine.load(Path::new(&live(&dir, false, 30)), 0.0, false);
    wait(&rx, 15, |e| matches!(e, VideoEvent::Live));
    let file = to.join("quit.mkv");
    engine.record(&file);
    nap(3);
    drop(engine);
    wait(&rx, 10, |e| matches!(e, VideoEvent::Recorded(_)));
    assert!(length(&file) > 2.0);
}

/// AC-RL-5: a radio is kept as the MP3 it is; a folder that can't be written to is said.
#[test]
fn ac_rl_5_a_radio_and_a_place_that_can_t_be_written_to() {
    let _one = serial();
    if !ready() {
        return;
    }
    let dir = support::temp_dir("record-radio");
    let to = folder(&dir);
    let (engine, rx) = watch(&live(&dir, true, 30));
    engine.record(&dir.join("no such folder").join("x.mp3"));
    wait(&rx, 10, |e| matches!(e, VideoEvent::Recorded(Err(_))));
    let file = to.join("Radio.mp3");
    engine.record(&file);
    nap(4);
    engine.record_stop();
    wait(&rx, 10, ENDED);
    assert_eq!(probe(&file, "stream=codec_name"), "mp3");
    let long = length(&file);
    assert!((3.5..6.5).contains(&long), "{long}");
}
