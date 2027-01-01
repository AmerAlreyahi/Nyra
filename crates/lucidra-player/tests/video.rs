// SPDX-License-Identifier: GPL-3.0-or-later
//! AC-VIDEO-2 / 4 / 6 / 7 / 8 / 10 / 14: the real mpv video engine (ADR 0012) on generated clips,
//! audio to `ao=null`, frames through mpv's software renderer into [`Frames`].
//!
//! Runs where libmpv loads; elsewhere it prints a SKIP line, unless `LUCIDRA_REQUIRE_MPV=1`
//! (Linux CI), where a missing libmpv fails it.
mod support;

use std::path::Path;
use std::sync::mpsc;
use std::time::{Duration, Instant};

use lucidra_player::mpv::{self, video::VideoMpv};
use lucidra_player::{TrackKind, VideoEngine, VideoEvent, VideoOptions};

fn serial() -> std::sync::MutexGuard<'static, ()> {
    static SERIAL: std::sync::Mutex<()> = std::sync::Mutex::new(());
    SERIAL.lock().unwrap_or_else(|e| e.into_inner())
}

fn engine() -> Option<(VideoMpv, mpsc::Receiver<VideoEvent>)> {
    if let Err(e) = mpv::library() {
        if std::env::var_os("LUCIDRA_REQUIRE_MPV").is_some_and(|v| v == "1") {
            panic!("LUCIDRA_REQUIRE_MPV=1 but libmpv did not load: {e}");
        }
        eprintln!("SKIP (no libmpv here): {e}");
        return None;
    }
    let (to, from) = mpsc::channel();
    let options = VideoOptions {
        audio_out: Some("null".into()),
        ..VideoOptions::default()
    };
    let engine = VideoMpv::new(&options, move |e| {
        let _ = to.send(e);
    })
    .expect("mpv starts");
    Some((engine, from))
}

/// The next event `want` accepts within `secs` (the others are returned too).
fn wait_for(
    rx: &mpsc::Receiver<VideoEvent>,
    secs: u64,
    want: impl Fn(&VideoEvent) -> bool,
) -> (Option<VideoEvent>, Vec<VideoEvent>) {
    let deadline = Instant::now() + Duration::from_secs(secs);
    let mut seen = Vec::new();
    while let Some(left) = deadline.checked_duration_since(Instant::now()) {
        match rx.recv_timeout(left) {
            Ok(e) if want(&e) => return (Some(e), seen),
            Ok(e) => seen.push(e),
            Err(_) => break,
        }
    }
    (None, seen)
}

fn clip(dir: &Path, name: &str, secs: f32) -> std::path::PathBuf {
    let p = dir.join(name);
    support::y4m_clip(&p, 320, 180, 25, secs);
    p
}

#[test]
fn ac_video_2_a_clip_loads_renders_frames_and_ends() {
    let _one = serial();
    let Some((engine, rx)) = engine() else {
        return;
    };
    let dir = support::temp_dir("video-plays");
    let file = clip(&dir, "clip.y4m", 1.0);
    let frames = engine.frames();
    frames.set_target(160, 160);
    let t0 = Instant::now();
    engine.load(&file, 0.0, false);
    let (loaded, before) = wait_for(&rx, 10, |e| matches!(e, VideoEvent::Loaded { .. }));
    match loaded {
        Some(VideoEvent::Loaded { path, duration }) => {
            assert_eq!(path, file);
            assert!((duration.unwrap() - 1.0).abs() < 0.1, "{duration:?}");
        }
        other => panic!("no Loaded: {other:?}"),
    }
    // (the first frame may beat the Loaded event; one wake-up is out until a frame is taken)
    let frame = before.contains(&VideoEvent::Frame)
        || wait_for(&rx, 10, |e| *e == VideoEvent::Frame).0.is_some();
    assert!(frame, "a frame arrives");
    let first_ms = t0.elapsed().as_millis();
    {
        let f = frames.take(0).expect("a published frame");
        assert!(f.stride >= f.width as usize * 4 && f.stride % 64 == 0);
        assert!(f.data.len() >= f.stride * f.height as usize);
        // the first frame published is the film's, not a black one
        assert!(f.data.iter().any(|&b| b > 40));
    }
    let (ended, seen) = wait_for(&rx, 15, |e| *e == VideoEvent::Ended);
    assert!(ended.is_some(), "it ends: {seen:?}");
    // frames are coalesced: never more wake-ups than published frames
    let wakes = seen.iter().filter(|e| **e == VideoEvent::Frame).count() as u64 + 1;
    assert!(wakes <= frames.published());
    // once mpv's size is known the 320 × 180 video is fitted into the 160 × 160 surface,
    // never upscaled (the very first frame may come at the surface's size, letterboxed by mpv)
    let f = frames.take(0).expect("the last frame");
    assert_eq!((f.width, f.height), (160, 90));
    drop(f);
    eprintln!(
        "first frame {first_ms} ms, {} frames published",
        frames.published()
    );
    engine.shutdown();
}

/// AC-ROT-1: a film flagged as rotated (an iPhone's portrait film) reports its quarter turns; its
/// frames are published as stored and carry the turns, and the display size is the stored one with
/// width and height swapped. A plain film reports none.
#[test]
fn ac_rot_1_a_flagged_film_reports_its_quarter_turns() {
    let _one = serial();
    if !support::ffmpeg() {
        eprintln!("SKIP (no ffmpeg here)");
        return;
    }
    let Some((engine, rx)) = engine() else {
        return;
    };
    let dir = support::temp_dir("video-rotated");
    let file = dir.join("portrait.mp4");
    assert!(support::rotated_film(&file), "ffmpeg made the film");
    let frames = engine.frames();
    frames.set_target(200, 200);
    engine.load(&file, 0.0, true);
    let (frame, seen) = wait_for(&rx, 10, |e| *e == VideoEvent::Frame);
    assert!(
        frame.is_some() || seen.contains(&VideoEvent::Frame),
        "a frame"
    );
    // (older mpv knows the flag a little after the first frame)
    let deadline = Instant::now() + Duration::from_secs(10);
    while frames.turns() != 1 && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(50));
    }
    assert_eq!(frames.turns(), 1, "mpv's rotate 90 is one quarter turn");
    assert_eq!(frames.video(), (160, 90), "stored sideways");
    assert_eq!(frames.display(), (90, 160), "shown upright: sides swapped");
    // (a frame rendered before mpv's reconfig reached us is rendered again once the turn is known)
    let deadline = Instant::now() + Duration::from_secs(10);
    let (turns, size) = loop {
        let got = {
            let f = frames.take(0).expect("a published frame");
            (f.turns, (f.width, f.height))
        };
        if got.0 == 1 || Instant::now() > deadline {
            break got;
        }
        std::thread::sleep(Duration::from_millis(50));
    };
    assert_eq!(turns, 1, "the frame says how to turn it");
    assert_eq!(size, (160, 90), "pixels as stored");
    engine.shutdown();
}

/// AC-AB-1, AC-AB-3, AC-AB-5, review_ab_4: real mpv wraps position back to A inside `[A, B]`
/// without firing Ended, honors `loop-file=inf` past the clip's length without firing Ended, and
/// finishes normally once both are cleared. Properties are configured before each `load` so there
/// is no race between `loop-file` and `ab-loop-*`.
#[test]
fn review_ab_4_ac_ab_1_and_3_mpv_ab_loop_and_loop_file() {
    let _one = serial();
    let Some((engine, rx)) = engine() else {
        return;
    };
    let dir = support::temp_dir("video-ab-loop");
    let long_file = clip(&dir, "ab-long.y4m", 2.0);
    let short_file = clip(&dir, "ab-short.y4m", 0.8);
    engine.frames().set_target(160, 160);
    engine.want_position(true);

    // Phase 1: A-B loop [0.3, 0.9] configured before load (loop-file off).
    engine.set_loop_file(false);
    engine.set_ab_loop(Some(0.3), Some(0.9));
    engine.load(&long_file, 0.3, false);
    let (loaded, _) = wait_for(&rx, 10, |e| matches!(e, VideoEvent::Loaded { .. }));
    assert!(loaded.is_some(), "long clip loaded");

    // Over 2 s of playback on a 0.6 s [0.3, 0.9] loop, mpv wraps back to A multiple times:
    // Ended must not fire and every reported position stays near/within [0.3, 0.9] (never near 2.0).
    let (ended, seen) = wait_for(&rx, 2, |e| *e == VideoEvent::Ended);
    assert!(ended.is_none(), "A-B loop must not fire Ended");
    let positions: Vec<f64> = seen
        .iter()
        .filter_map(|e| match e {
            VideoEvent::Position(t) => Some(*t),
            _ => None,
        })
        .collect();
    assert!(
        !positions.is_empty(),
        "expected position events while looping: {seen:?}"
    );
    assert!(
        positions.iter().all(|&t| t <= 1.2),
        "position must wrap back to A instead of advancing past B: {positions:?}"
    );
    assert!(
        positions.iter().any(|&t| (0.2..=0.95).contains(&t)),
        "expected position inside [A, B] after wrap: {positions:?}"
    );

    // Clear A-B loop and seek near the end: clip now finishes cleanly.
    engine.set_ab_loop(None, None);
    engine.seek(1.6, true);
    let (ended, seen) = wait_for(&rx, 10, |e| *e == VideoEvent::Ended);
    assert!(ended.is_some(), "cleared A-B loop reaches Ended: {seen:?}");

    // Phase 2: loop-file=inf configured before loading the 0.8 s clip.
    engine.set_loop_file(true);
    engine.load(&short_file, 0.0, false);
    let (loaded, _) = wait_for(&rx, 10, |e| matches!(e, VideoEvent::Loaded { .. }));
    assert!(loaded.is_some(), "short clip loaded");

    // With loop-file=inf on a 0.8 s clip, waiting 2 s must NOT produce Ended.
    let (ended, _) = wait_for(&rx, 2, |e| *e == VideoEvent::Ended);
    assert!(ended.is_none(), "loop-file=inf must not fire Ended");

    // Turning loop-file off lets the clip finish.
    engine.set_loop_file(false);
    let (ended, seen) = wait_for(&rx, 10, |e| *e == VideoEvent::Ended);
    assert!(ended.is_some(), "cleared loop-file reaches Ended: {seen:?}");
    engine.shutdown();
}

#[test]
fn ac_video_7_subtitles_beside_the_film_and_in_subs_load_by_themselves() {
    let _one = serial();
    let Some((engine, rx)) = engine() else {
        return;
    };
    let dir = support::temp_dir("video-subs");
    let file = clip(&dir, "film.y4m", 2.0);
    support::srt(&dir.join("film.en.srt"), "Hello");
    std::fs::create_dir_all(dir.join("Subs")).unwrap();
    support::srt(&dir.join("Subs").join("film.ar.srt"), "مرحبا");
    // another film's subtitle is not loaded
    support::srt(&dir.join("other.srt"), "No");
    engine.load(&file, 0.0, true);
    let deadline = Instant::now() + Duration::from_secs(10);
    let mut subs = Vec::new();
    while Instant::now() < deadline && subs.len() < 2 {
        if let (Some(VideoEvent::Tracks(t)), _) =
            wait_for(&rx, 10, |e| matches!(e, VideoEvent::Tracks(_)))
        {
            subs = t
                .into_iter()
                .filter(|t| t.kind == TrackKind::Subtitle)
                .collect();
        }
    }
    assert_eq!(subs.len(), 2, "{subs:?}");
    assert!(subs.iter().all(|t| t.external));
    // a dropped subtitle is added and selected
    let extra = dir.join("dropped.srt");
    support::srt(&extra, "Dropped");
    engine.add_subtitle(&extra);
    // the new track is the selected subtitle whose id the auto-loaded two do not have (mpv
    // numbers them per kind, but the order of the auto-loaded ones is the platform's)
    let before: Vec<i64> = subs.iter().map(|t| t.id).collect();
    let (added, seen) = wait_for(&rx, 10, |e| match e {
        VideoEvent::Tracks(t) => t
            .iter()
            .any(|t| t.kind == TrackKind::Subtitle && t.selected && !before.contains(&t.id)),
        _ => false,
    });
    assert!(added.is_some(), "the added subtitle is selected: {seen:?}");
    engine.set_subtitle(None);
    let (off, _) = wait_for(&rx, 10, |e| match e {
        VideoEvent::Tracks(t) => !t
            .iter()
            .any(|t| t.kind == TrackKind::Subtitle && t.selected),
        _ => false,
    });
    assert!(off.is_some(), "subtitles off");
    engine.shutdown();
}

#[test]
fn ac_video_4_6_8_seek_speed_and_frame_step() {
    let _one = serial();
    let Some((engine, rx)) = engine() else {
        return;
    };
    let dir = support::temp_dir("video-seek");
    let file = clip(&dir, "clip.y4m", 4.0);
    // (positions are reported only when wanted: the Player wants them while it shows)
    engine.want_position(true);
    engine.load(&file, 0.0, true);
    assert!(
        wait_for(&rx, 10, |e| matches!(e, VideoEvent::Loaded { .. }))
            .0
            .is_some()
    );
    engine.seek(2.0, true);
    let (at, _) = wait_for(
        &rx,
        10,
        |e| matches!(e, VideoEvent::Position(t) if *t > 1.0),
    );
    match at {
        Some(VideoEvent::Position(t)) => assert!((t - 2.0).abs() < 0.05, "{t}"),
        other => panic!("{other:?}"),
    }
    // play a moment, pause, then one frame on
    engine.set_paused(false);
    std::thread::sleep(Duration::from_millis(300));
    engine.set_paused(true);
    let (paused_at, _) = wait_for(
        &rx,
        10,
        |e| matches!(e, VideoEvent::Position(t) if *t > 2.1),
    );
    let Some(VideoEvent::Position(p)) = paused_at else {
        panic!("paused")
    };
    engine.frame_step(true);
    let (stepped, seen) = wait_for(
        &rx,
        10,
        |e| matches!(e, VideoEvent::Position(t) if *t > p + 0.01),
    );
    match stepped {
        Some(VideoEvent::Position(t)) => assert!(t - p < 0.05, "one frame (40 ms) on: {p} → {t}"),
        other => panic!("{other:?} {seen:?}"),
    }
    engine.set_speed(1.5);
    let (speed, _) = wait_for(&rx, 10, |e| matches!(e, VideoEvent::Speed(s) if *s > 1.0));
    assert_eq!(speed, Some(VideoEvent::Speed(1.5)));
    engine.set_speed(9.0); // clamped to 4×
    let (speed, _) = wait_for(&rx, 10, |e| matches!(e, VideoEvent::Speed(s) if *s > 2.0));
    assert_eq!(speed, Some(VideoEvent::Speed(4.0)));
    engine.shutdown();
}

#[test]
fn ac_video_7_audio_tracks_are_listed_and_switch() {
    let _one = serial();
    if !support::ffmpeg() {
        eprintln!("SKIP (no ffmpeg here)");
        return;
    }
    let Some((engine, rx)) = engine() else {
        return;
    };
    let dir = support::temp_dir("video-audio");
    let file = dir.join("two.mkv");
    let ok = std::process::Command::new("ffmpeg")
        .args([
            "-v",
            "error",
            "-y",
            "-f",
            "lavfi",
            "-i",
            "testsrc2=s=160x90:d=2",
        ])
        .args(["-f", "lavfi", "-i", "sine=f=440:d=2"])
        .args(["-f", "lavfi", "-i", "sine=f=660:d=2"])
        .args([
            "-map",
            "0",
            "-map",
            "1",
            "-map",
            "2",
            "-c:v",
            "mpeg4",
            "-c:a",
            "pcm_s16le",
        ])
        .args([
            "-metadata:s:a:0",
            "language=eng",
            "-metadata:s:a:1",
            "language=ara",
        ])
        .arg(&file)
        .status()
        .is_ok_and(|s| s.success());
    assert!(ok, "ffmpeg made the clip");
    engine.load(&file, 0.0, true);
    let (tracks, _) = wait_for(&rx, 10, |e| match e {
        VideoEvent::Tracks(t) => {
            t.iter().filter(|t| t.kind == TrackKind::Audio).count() == 2
                && t.iter().any(|t| t.kind == TrackKind::Audio && t.selected)
        }
        _ => false,
    });
    let Some(VideoEvent::Tracks(t)) = tracks else {
        panic!("two audio tracks")
    };
    let audio: Vec<_> = t.iter().filter(|t| t.kind == TrackKind::Audio).collect();
    assert_eq!(audio[0].lang.as_deref(), Some("eng"));
    assert_eq!(audio[1].lang.as_deref(), Some("ara"));
    assert!(audio[0].selected && !audio[1].selected);
    engine.set_audio(Some(audio[1].id));
    let (switched, _) = wait_for(&rx, 10, |e| match e {
        VideoEvent::Tracks(t) => t
            .iter()
            .any(|t| t.kind == TrackKind::Audio && t.selected && t.lang.as_deref() == Some("ara")),
        _ => false,
    });
    assert!(switched.is_some());
    engine.shutdown();
}

#[test]
fn ac_video_10_a_damaged_file_fails_with_mpv_s_message() {
    let _one = serial();
    let Some((engine, rx)) = engine() else {
        return;
    };
    let dir = support::temp_dir("video-bad");
    let bad = dir.join("broken.mkv");
    std::fs::write(&bad, b"not a video at all").unwrap();
    engine.load(&bad, 0.0, false);
    let (failed, seen) = wait_for(&rx, 10, |e| matches!(e, VideoEvent::Failed { .. }));
    match failed {
        Some(VideoEvent::Failed { path, message }) => {
            assert_eq!(path, bad);
            assert!(!message.is_empty());
        }
        other => panic!("no failure: {other:?} {seen:?}"),
    }
    // the engine still plays the next file
    let good = clip(&dir, "good.y4m", 0.5);
    engine.load(&good, 0.0, false);
    assert!(
        wait_for(&rx, 10, |e| matches!(e, VideoEvent::Loaded { .. }))
            .0
            .is_some()
    );
    engine.shutdown();
}

#[test]
fn ac_video_2_a_stale_open_is_never_reported() {
    let _one = serial();
    let Some((engine, rx)) = engine() else {
        return;
    };
    let dir = support::temp_dir("video-stale");
    let a = clip(&dir, "a.y4m", 2.0);
    let b = clip(&dir, "b.y4m", 2.0);
    engine.load(&a, 0.0, true);
    engine.load(&b, 0.0, true);
    let (loaded, _) = wait_for(&rx, 10, |e| matches!(e, VideoEvent::Loaded { .. }));
    match loaded {
        Some(VideoEvent::Loaded { path, .. }) => assert_eq!(path, b),
        other => panic!("{other:?}"),
    }
    let (again, _) = wait_for(&rx, 1, |e| matches!(e, VideoEvent::Loaded { .. }));
    assert!(again.is_none(), "a is never reported");
    engine.shutdown();
}

#[test]
fn ac_video_2_dropping_the_engine_does_not_block_and_ends_its_threads() {
    let _one = serial();
    let Some((engine, rx)) = engine() else {
        return;
    };
    let dir = support::temp_dir("video-drop");
    let file = clip(&dir, "clip.y4m", 3.0);
    engine.load(&file, 0.0, false);
    assert!(wait_for(&rx, 10, |e| *e == VideoEvent::Frame).0.is_some());
    let t = Instant::now();
    drop(engine);
    assert!(
        t.elapsed() < Duration::from_millis(50),
        "drop returns at once"
    );
    // the reaper ends the threads: the channel closes once both callbacks are gone
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        match rx.recv_timeout(Duration::from_millis(100)) {
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
            _ if Instant::now() > deadline => panic!("the engine's threads did not end"),
            _ => {}
        }
    }
}

/// Breaker 4: a playlist or EDL file named like a film makes no network request and fails with
/// the error card (it never leaves the Player waiting for a `Loaded` that does not come).
#[test]
fn breaker4_a_playlist_named_like_a_film_makes_no_request_and_fails() {
    let _one = serial();
    let Some((engine, rx)) = engine() else {
        return;
    };
    let dir = support::temp_dir("video-beacon");
    let (url, hits) = support::listener();
    let local = clip(&dir, "real.y4m", 0.5);
    for (name, body) in [
        ("remote.mkv", format!("#EXTM3U\n{url}\n")),
        ("edl.mp4", format!("# mpv EDL v0\n{url}\n")),
        ("local.mkv", format!("#EXTM3U\n{}\n", local.display())),
    ] {
        let file = dir.join(name);
        std::fs::write(&file, body).unwrap();
        engine.load(&file, 0.0, false);
        let (failed, seen) = wait_for(&rx, 10, |e| matches!(e, VideoEvent::Failed { .. }));
        match failed {
            Some(VideoEvent::Failed { path, .. }) => assert_eq!(path, file),
            other => panic!("{name}: {other:?} {seen:?}"),
        }
    }
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(
        hits.load(std::sync::atomic::Ordering::SeqCst),
        0,
        "no request"
    );
    engine.shutdown();
}

/// Breaker 10 (and 9): a pipe or a folder named like a film is refused with a message, never a
/// Player that waits forever; a `.ts` that is TypeScript is refused too.
#[test]
fn breaker10_a_fifo_a_folder_and_a_typescript_ts_are_refused() {
    let _one = serial();
    let Some((engine, rx)) = engine() else {
        return;
    };
    let dir = support::temp_dir("video-refused");
    let folder = dir.join("folder.mkv");
    std::fs::create_dir_all(&folder).unwrap();
    clip(&folder, "inside.y4m", 0.5);
    let ts = dir.join("app.ts");
    std::fs::write(
        &ts,
        "import { a } from './b';\nexport const GG = a;\n".repeat(20),
    )
    .unwrap();
    // (a FIFO where the OS has them)
    #[cfg(unix)]
    let fifo = {
        let fifo = dir.join("pipe.mkv");
        let c = std::ffi::CString::new(fifo.to_str().unwrap()).unwrap();
        // SAFETY: a valid path string.
        assert_eq!(unsafe { libc::mkfifo(c.as_ptr(), 0o600) }, 0);
        Some(fifo)
    };
    #[cfg(not(unix))]
    let fifo: Option<std::path::PathBuf> = None;
    for file in [folder, ts].into_iter().chain(fifo) {
        let t = Instant::now();
        engine.load(&file, 0.0, false);
        let (failed, seen) = wait_for(&rx, 10, |e| matches!(e, VideoEvent::Failed { .. }));
        match failed {
            Some(VideoEvent::Failed { path, message }) => {
                assert_eq!(path, file);
                assert!(message.starts_with("not a"), "{message}");
            }
            other => panic!("{}: {other:?} {seen:?}", file.display()),
        }
        assert!(t.elapsed() < Duration::from_secs(2), "refused at once");
    }
    // the engine still plays the next file
    let good = clip(&dir, "good.y4m", 0.5);
    engine.load(&good, 0.0, false);
    assert!(
        wait_for(&rx, 10, |e| matches!(e, VideoEvent::Loaded { .. }))
            .0
            .is_some()
    );
    engine.shutdown();
}

/// Breaker 6: a thousand subtitles named like the film must not hold the first frame back for
/// seconds: at most `MAX_SUBTITLES` load; a text subtitle over the size cap is skipped.
#[test]
fn breaker6_many_subtitles_are_capped_and_do_not_delay_the_first_frame() {
    let _one = serial();
    let Some((engine, rx)) = engine() else {
        return;
    };
    let dir = support::temp_dir("video-many-subs");
    let file = clip(&dir, "film.y4m", 1.0);
    std::fs::create_dir_all(dir.join("Subs")).unwrap();
    for i in 0..1000 {
        support::srt(&dir.join("Subs").join(format!("film.{i:04}.srt")), "Hi");
    }
    // 17 MB of subtitle text beside it (sorted first): skipped
    let big = dir.join("film.big.srt");
    let line = "1\n00:00:00,000 --> 00:00:01,000\nxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx\n\n";
    std::fs::write(&big, line.repeat((17 << 20) / line.len() + 1)).unwrap();
    let t = Instant::now();
    engine.load(&file, 0.0, true);
    let (loaded, _) = wait_for(&rx, 20, |e| matches!(e, VideoEvent::Loaded { .. }));
    assert!(loaded.is_some());
    let ms = t.elapsed().as_millis();
    let deadline = Instant::now() + Duration::from_secs(10);
    let mut subs = Vec::new();
    while Instant::now() < deadline && subs.is_empty() {
        if let (Some(VideoEvent::Tracks(t)), _) =
            wait_for(&rx, 10, |e| matches!(e, VideoEvent::Tracks(_)))
        {
            subs = t
                .into_iter()
                .filter(|t| t.kind == TrackKind::Subtitle)
                .collect::<Vec<_>>();
        }
    }
    assert_eq!(subs.len(), mpv::video::MAX_SUBTITLES, "capped");
    eprintln!("loaded with 1000 subtitles beside it in {ms} ms");
    assert!(ms < 1500, "{ms} ms");
    engine.shutdown();
}

/// Breaker 11 (Windows): a name mpv cannot take losslessly (an unpaired UTF-16 surrogate) still
/// reports its failure under the caller's own path, so the Player shows the error card instead
/// of waiting for an event that names another path.
#[cfg(windows)]
#[test]
fn breaker11_a_lossy_windows_name_fails_under_its_own_path() {
    use std::os::windows::ffi::OsStringExt;
    let _one = serial();
    let Some((engine, rx)) = engine() else {
        return;
    };
    let dir = support::temp_dir("video-lossy");
    let mut name: Vec<u16> = "film".encode_utf16().collect();
    name.push(0xD800); // unpaired
    name.extend(".y4m".encode_utf16());
    let file = dir.join(std::ffi::OsString::from_wide(&name));
    support::y4m_clip(&file, 64, 36, 25, 0.5);
    engine.load(&file, 0.0, false);
    let (event, seen) = wait_for(&rx, 10, |e| {
        matches!(e, VideoEvent::Failed { .. } | VideoEvent::Loaded { .. })
    });
    match event {
        Some(VideoEvent::Failed { path, .. } | VideoEvent::Loaded { path, .. }) => {
            assert_eq!(path, file)
        }
        other => panic!("{other:?} {seen:?}"),
    }
    engine.shutdown();
}

/// Breaker 8 (re-review: through `VideoMpv::new` itself): with `MAX_LIVE` engines alive a new
/// one waits, and is made once an older one is freed by its reaper.
#[test]
fn breaker8_a_new_engine_waits_for_a_closing_one() {
    let _one = serial();
    let Some((a, _rx_a)) = engine() else {
        return;
    };
    assert_eq!(mpv::video::MAX_LIVE, 2);
    let (b, _rx_b) = engine().unwrap();
    let (to, made) = mpsc::channel();
    let third = std::thread::spawn(move || {
        let e = engine().map(|(e, _)| e);
        let _ = to.send(());
        e
    });
    assert!(
        made.recv_timeout(Duration::from_millis(500)).is_err(),
        "a third engine waits while two are alive"
    );
    drop(a); // its reaper frees it
    assert!(
        made.recv_timeout(Duration::from_secs(5)).is_ok(),
        "made once one was freed"
    );
    third.join().unwrap().unwrap().shutdown();
    b.shutdown();
}

/// AC-VZ-4, AC-VZ-6, AC-VZ-1: mpv's own geometry takes effect on the software render the Player
/// uses (the CPU path too): Fit as before, Fill and Stretch cover the stage, 100 % keeps the
/// film's pixels, a zoom and a pan move the picture (and its bars), and Fit at 100 % is back to
/// the fitted buffer. A bright 320 × 180 film in a 200 × 200 stage: bars show as dark rows.
#[test]
fn ac_vz_6_the_sizes_zoom_and_pan_take_effect_on_the_software_render() {
    use lucidra_player::{VideoSize, View};
    let _one = serial();
    let Some((engine, rx)) = engine() else {
        return;
    };
    let dir = support::temp_dir("video-zoom");
    let file = dir.join("bright.y4m");
    support::y4m_luma(&file, 320, 180, 25, 3.0, |_, _, _| 200);
    let frames = engine.frames();
    frames.set_target(200, 200);
    engine.load(&file, 0.0, true);
    let (loaded, _) = wait_for(&rx, 10, |e| matches!(e, VideoEvent::Loaded { .. }));
    assert!(loaded.is_some());
    // The newest frame once `want` holds: mpv applies a property a moment after it is set, so a
    // frame of the old geometry may still arrive first. On a miss the last frame is reported.
    type Shot = (u32, u32, Vec<u8>, usize);
    let lit = |s: &Shot, x: u32, y: u32| s.2[s.3 * y as usize + 4 * x as usize] > 100;
    let settle = |what: &str, want: &dyn Fn(&Shot) -> bool| {
        let mut last = None;
        for _ in 0..12 {
            let _ = wait_for(&rx, 1, |e| *e == VideoEvent::Frame);
            if let Some(f) = frames.take(0) {
                let s: Shot = (f.width, f.height, f.data.clone(), f.stride);
                if want(&s) {
                    return;
                }
                last = Some(s);
            }
        }
        let probes = [
            (0, 0),
            (199, 0),
            (0, 199),
            (199, 199),
            (100, 2),
            (100, 100),
            (2, 100),
        ];
        let seen = last.map(|s| {
            let at = probes.map(|(x, y)| (x, y, x < s.0 && y < s.1 && lit(&s, x, y)));
            format!("{}x{} lit {at:?}", s.0, s.1)
        });
        panic!("{what}: no frame of that geometry; last {seen:?}");
    };
    let view = |size, zoom, pan| {
        engine.set_view(View {
            size,
            zoom,
            pan,
            ..View::default()
        });
    };
    let sized = |s: &Shot, w, h| (s.0, s.1) == (w, h);
    // Fit, no zoom: the fitted buffer, as always (never the stage's size)
    settle("Fit", &|s| sized(s, 200, 113) && lit(s, 100, 56));
    // Fill and Stretch: the stage's size, no bars anywhere
    for (size, name) in [(VideoSize::Fill, "Fill"), (VideoSize::Stretch, "Stretch")] {
        view(size, 1.0, (0.0, 0.0));
        settle(name, &|s| {
            sized(s, 200, 200)
                && [(0, 0), (199, 0), (0, 199), (199, 199), (100, 100)]
                    .iter()
                    .all(|&(x, y)| lit(s, x, y))
        });
    }
    // 100 %: the film's own 320 x 180 pixels, centred in 200 x 200: bars above and below only
    view(VideoSize::Actual, 1.0, (0.0, 0.0));
    settle("100 %", &|s| {
        sized(s, 200, 200) && !lit(s, 100, 2) && lit(s, 100, 100) && lit(s, 2, 100)
    });
    // zoom 1.5 on Fit: the picture (300 x 169) still leaves bars; zoom 2 covers the stage
    view(VideoSize::Fit, 1.5, (0.0, 0.0));
    settle("zoom 1.5 keeps the bars", &|s| {
        sized(s, 200, 200) && !lit(s, 100, 2) && lit(s, 100, 100)
    });
    view(VideoSize::Fit, 2.0, (0.0, 0.0));
    settle("zoom 2 covers", &|s| {
        sized(s, 200, 200) && lit(s, 100, 1) && lit(s, 1, 100) && lit(s, 198, 198)
    });
    // a pan of 0.3 of the zoomed picture (400 px) to the right opens a gap at the left edge
    view(VideoSize::Fit, 2.0, (0.3, 0.0));
    settle("pan right", &|s| {
        sized(s, 200, 200) && !lit(s, 2, 100) && lit(s, 198, 100)
    });
    // back to Fit at 100 %: the fitted buffer again
    view(VideoSize::Fit, 1.0, (0.0, 0.0));
    settle("back to Fit", &|s| sized(s, 200, 113) && lit(s, 100, 56));
    engine.shutdown();
}

/// AC-VZ-7: a change of size is drawn step by step by mpv itself, by the scale on top of Fit, at the
/// screen's pace also while a slow film plays; and the switch to the preset at its end (several numbers,
/// set one at a time) never shows a frame that is neither.
#[test]
fn ac_vz_7_a_change_of_size_is_drawn_in_steps_and_ends_without_a_flash() {
    use lucidra_player::{VideoSize, View};
    let _one = serial();
    let Some((engine, rx)) = engine() else {
        return;
    };
    let dir = support::temp_dir("video-size-glide");
    let file = dir.join("bright.y4m");
    support::y4m_luma(&file, 320, 180, 5, 30.0, |_, _, _| 200);
    let frames = engine.frames();
    frames.set_target(200, 200);
    engine.load(&file, 0.0, true);
    let (loaded, _) = wait_for(&rx, 10, |e| matches!(e, VideoEvent::Loaded { .. }));
    assert!(loaded.is_some());
    let _ = wait_for(&rx, 2, |e| *e == VideoEvent::Frame);
    // how high the picture is in every frame shown until `until`
    let heights = |until: std::time::Instant| {
        let mut seen = Vec::new();
        while std::time::Instant::now() < until {
            if let Some(f) = frames.take(0) {
                let lit = |y: u32| f.data[f.stride * y as usize + 4 * (f.width as usize / 2)] > 100;
                seen.push((0..f.height).filter(|y| lit(*y)).count() as i32);
            }
            std::thread::sleep(Duration::from_millis(2));
        }
        seen
    };
    // (Fit is 200 x 113 in this stage, Fill 356 x 200: times 1.77; 100 % is 320 x 180: times 1.6)
    let ends = [
        (VideoSize::Fill, 1.7778, 200),
        (VideoSize::Actual, 1.6, 180),
    ];
    for (size, end, high) in ends {
        let mut steps = Vec::new();
        for i in 1..=20 {
            let scale = 1.0 + (end - 1.0) * f64::from(i) / 20.0;
            engine.set_view(View {
                scale: (scale, scale),
                ..View::default()
            });
            let t = std::time::Instant::now() + Duration::from_millis(16);
            steps.extend(heights(t));
        }
        steps.dedup();
        assert!(
            steps.len() >= 6,
            "{size:?}: a 5 fps film in steps: {steps:?}"
        );
        // (a pixel back: the fitted buffer is 113 high, mpv's own picture in the stage 112)
        let back = steps.windows(2).any(|w| w[1] < w[0] - 1);
        assert!(!back, "{size:?}: {steps:?}");
        let _ = heights(std::time::Instant::now() + Duration::from_millis(60));
        // the preset and back to its scale, over and over: the picture stays as high as it is
        for i in 0..40 {
            engine.set_view(match i % 2 {
                0 => View {
                    size,
                    ..View::default()
                },
                _ => View {
                    scale: (end, end),
                    ..View::default()
                },
            });
            let t = std::time::Instant::now() + Duration::from_millis(40);
            for h in heights(t) {
                assert!(
                    (h - high).abs() <= 2,
                    "{size:?}, switch {i}: {h} high, not {high}"
                );
            }
        }
        engine.set_view(View::default());
        let _ = heights(std::time::Instant::now() + Duration::from_millis(200));
    }
    engine.shutdown();
}

/// The film's chapters (where they start, their titles) reach the app, and a seek says it waits
/// and that it is over (the loading sign's two inputs).
#[test]
fn chapters_and_waiting_are_reported() {
    let _one = serial();
    if !support::ffmpeg() {
        eprintln!("SKIP (no ffmpeg here)");
        return;
    }
    let Some((engine, rx)) = engine() else {
        return;
    };
    let dir = support::temp_dir("video-chapters");
    let meta = dir.join("meta.txt");
    std::fs::write(
        &meta,
        ";FFMETADATA1\n\
         [CHAPTER]\nTIMEBASE=1/1000\nSTART=0\nEND=2000\ntitle=The harbour\n\
         [CHAPTER]\nTIMEBASE=1/1000\nSTART=2000\nEND=4000\ntitle=الطريق\n",
    )
    .unwrap();
    let file = dir.join("film.mkv");
    let ok = std::process::Command::new("ffmpeg")
        .args(["-v", "error", "-y", "-f", "lavfi", "-i"])
        .arg("testsrc2=size=160x90:rate=10:duration=4")
        .arg("-i")
        .arg(&meta)
        .args(["-map_metadata", "1", "-map_chapters", "1", "-c:v", "mpeg4"])
        .arg(&file)
        .status()
        .is_ok_and(|s| s.success());
    assert!(ok, "ffmpeg made the film");
    engine.load(&file, 0.0, true);
    let (found, seen) = wait_for(&rx, 10, |e| match e {
        VideoEvent::Chapters(c) => c.len() == 2,
        _ => false,
    });
    let Some(VideoEvent::Chapters(c)) = found else {
        panic!("no chapters: {seen:?}");
    };
    assert_eq!(c[0], (0.0, Some("The harbour".into())));
    assert!((c[1].0 - 2.0).abs() < 0.01 && c[1].1.as_deref() == Some("الطريق"));
    engine.seek(3.0, true);
    let (over, seen) = wait_for(&rx, 10, |e| *e == VideoEvent::Waiting(false));
    assert!(over.is_some(), "the wait ends: {seen:?}");
    // (sent at once, nothing to read back: they must not upset the engine)
    engine.set_subtitle_delay(0.5);
    engine.set_subtitle_scale(1.35);
    engine.shutdown();
}

/// A 12 s film in one-second pieces with two audio tracks, saying its length up front, as a screen
/// recorder writes it. `None`: no ffmpeg here.
fn film_in_pieces(dir: &Path) -> Option<std::path::PathBuf> {
    if !support::ffmpeg() {
        eprintln!("SKIP (no ffmpeg here)");
        return None;
    }
    let file = dir.join("pieces.mp4");
    let ok = std::process::Command::new("ffmpeg")
        .args(["-v", "error", "-y", "-f", "lavfi", "-i"])
        .arg("testsrc2=s=320x180:r=25:d=12")
        .args(["-f", "lavfi", "-i", "sine=f=300:d=12"])
        .args(["-f", "lavfi", "-i", "sine=f=600:d=12"])
        .args(["-map", "0:v", "-map", "1:a", "-map", "2:a"])
        .args(["-c:v", "mpeg4", "-g", "25", "-c:a", "aac"])
        .args(["-movflags", "+frag_keyframe+empty_moov+default_base_moof"])
        .arg(&file)
        .status()
        .is_ok_and(|s| s.success());
    assert!(ok, "ffmpeg made the film");
    // (ffmpeg leaves the length 0; a recorder writes it when it stops)
    let mut b = std::fs::read(&file).unwrap();
    let at = b.windows(4).position(|w| w == b"mvhd").unwrap() + 4;
    b[at + 12..at + 16].copy_from_slice(&1000u32.to_be_bytes());
    b[at + 16..at + 20].copy_from_slice(&12_000u32.to_be_bytes());
    std::fs::write(&file, b).unwrap();
    Some(file)
}

/// Owner, 2026-12-24: a long screen recording took 5.5 s to its first picture. It opens without its
/// table of pieces now; the first seek opens it again with it, and the app never notices: one
/// `Loaded`, the right length all along, the last place asked for, the tracks and subtitles chosen.
#[test]
fn a_film_in_pieces_opens_at_once_and_still_seeks() {
    let _one = serial();
    let Some((engine, rx)) = engine() else {
        return;
    };
    let dir = support::temp_dir("video-pieces");
    let Some(file) = film_in_pieces(&dir) else {
        return;
    };
    let sub = dir.join("mine.srt");
    support::srt(&sub, "Hello");
    engine.frames().set_target(160, 160);
    engine.want_position(true);
    engine.load(&file, 0.0, true);
    let (loaded, before) = wait_for(&rx, 10, |e| matches!(e, VideoEvent::Loaded { .. }));
    let Some(VideoEvent::Loaded { duration, .. }) = loaded else {
        panic!("loads: {before:?}");
    };
    assert_eq!(
        duration,
        Some(12.0),
        "the film's own length, not the first piece's"
    );
    engine.set_audio(Some(2));
    engine.add_subtitle(&sub);
    let (subbed, _) = wait_for(
        &rx,
        10,
        |e| matches!(e, VideoEvent::Tracks(t) if t.iter().any(|t| t.external && t.selected)),
    );
    assert!(subbed.is_some(), "the subtitle file is shown");
    // a slider on its way: the last place counts
    engine.seek(5.0, false);
    engine.seek(9.0, true);
    let (there, mut seen) = wait_for(
        &rx,
        10,
        |e| matches!(e, VideoEvent::Position(t) if (t - 9.0).abs() < 0.05),
    );
    assert!(there.is_some(), "at 9 s: {seen:?}");
    // from here on mpv seeks by the table
    engine.seek(3.0, true);
    let (back, more) = wait_for(
        &rx,
        10,
        |e| matches!(e, VideoEvent::Position(t) if (t - 3.0).abs() < 0.05),
    );
    assert!(back.is_some(), "back at 3 s: {more:?}");
    seen.extend(more);
    engine.seek(11.0, true);
    engine.set_paused(false);
    let (ended, more) = wait_for(&rx, 10, |e| matches!(e, VideoEvent::Ended));
    assert!(ended.is_some(), "plays to its end: {more:?}");
    seen.extend(more);
    for e in &seen {
        match e {
            VideoEvent::Loaded { .. } | VideoEvent::Failed { .. } => {
                panic!("the app is told {e:?}")
            }
            VideoEvent::Duration(d) => assert!((d - 12.0).abs() < 0.2, "the length became {d}"),
            _ => {}
        }
    }
    let tracks = seen.iter().rev().find_map(|e| match e {
        VideoEvent::Tracks(t) if !t.is_empty() => Some(t),
        _ => None,
    });
    let tracks = tracks.expect("the tracks are told again");
    let on = |kind| tracks.iter().find(|t| t.kind == kind && t.selected);
    assert_eq!(on(TrackKind::Audio).map(|t| t.id), Some(2), "{tracks:?}");
    assert!(
        on(TrackKind::Subtitle).is_some_and(|t| t.external),
        "{tracks:?}"
    );
    drop(engine);
    let _ = std::fs::remove_dir_all(&dir);
}

/// The same film played without a seek runs past the first piece, to its end.
#[test]
fn a_film_in_pieces_plays_through() {
    let _one = serial();
    let Some((engine, rx)) = engine() else {
        return;
    };
    let dir = support::temp_dir("video-pieces-through");
    let Some(file) = film_in_pieces(&dir) else {
        return;
    };
    engine.frames().set_target(160, 160);
    engine.want_position(true);
    engine.set_speed(4.0);
    engine.load(&file, 0.0, false);
    let (ended, seen) = wait_for(&rx, 15, |e| matches!(e, VideoEvent::Ended));
    assert!(ended.is_some(), "ends: {seen:?}");
    let last = seen.iter().filter_map(|e| match e {
        VideoEvent::Position(t) => Some(*t),
        _ => None,
    });
    assert!(last.fold(0.0, f64::max) > 6.0, "{seen:?}");
    drop(engine);
    let _ = std::fs::remove_dir_all(&dir);
}

/// ADR 0029: on Windows the same film comes on the graphics card, with its fence, ring and size; an
/// app that cannot open it there gets rows again, and they are the software renderer's picture.
#[cfg(windows)]
#[test]
fn a_film_stays_on_the_card_and_comes_back_as_the_same_picture() {
    let _one = serial();
    if std::env::var_os("LUCIDRA_ANGLE").is_none() || mpv::library().is_err() {
        eprintln!("SKIP (no ANGLE or no libmpv here)");
        return;
    }
    let dir = support::temp_dir("video-card");
    let file = dir.join("bars.y4m");
    // (left half dark, right half light: turned over or swapped, it differs)
    support::y4m_luma(&file, 320, 180, 25, 1.0, |_, x, y| {
        match (x < 160, y < 90) {
            (true, true) => 40,
            (true, false) => 90,
            (false, true) => 150,
            (false, false) => 210,
        }
    });
    let film = |card: bool| {
        let (to, rx) = mpsc::channel();
        let options = VideoOptions {
            audio_out: Some("null".into()),
            card,
            ..VideoOptions::default()
        };
        let engine = VideoMpv::new(&options, move |e| {
            let _ = to.send(e);
        })
        .expect("an engine");
        engine.frames().set_target(320, 180);
        engine.load(&file, 0.0, true);
        (engine, rx)
    };
    let rows = |engine: &VideoMpv, rx: &mpsc::Receiver<VideoEvent>| {
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            assert!(Instant::now() < deadline, "no frame in memory");
            let _ = rx.recv_timeout(Duration::from_millis(50));
            if let Some(f) = engine.frames().take(0)
                && !f.data.is_empty()
                && (f.width, f.height) == (320, 180)
            {
                let mut px = Vec::new();
                f.pack_turned(|row| px.extend_from_slice(row));
                return px;
            }
        }
    };
    let (software, rx) = film(false);
    let want = rows(&software, &rx);
    drop(software);

    let (engine, rx) = film(true);
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        assert!(Instant::now() < deadline, "no frame on the card");
        let _ = rx.recv_timeout(Duration::from_millis(50));
        let frames = engine.frames();
        let Some(f) = frames.take(0) else { continue };
        assert!(f.data.is_empty() || f.card.is_none(), "one or the other");
        if !f.data.is_empty() {
            eprintln!("SKIP (this PC's graphics cannot: the software way was taken)");
            return;
        }
        if let Some(c) = &f.card
            && f.width == 320
        {
            assert!(c.value > 0 && c.slot < 3);
            assert!(c.ring.width >= 320 && c.ring.height >= 180);
            break;
        }
    }
    engine.frames().refuse_card();
    let got = rows(&engine, &rx);
    drop(engine);
    for (x, y) in [(80, 45), (80, 135), (240, 45), (240, 135)] {
        let at = (y * 320 + x) * 4;
        for c in 0..3 {
            let (a, b) = (i32::from(want[at + c]), i32::from(got[at + c]));
            assert!((a - b).abs() <= 3, "({x}, {y}) colour {c}: {a} and {b}");
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}
