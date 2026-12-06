// SPDX-License-Identifier: GPL-3.0-or-later
//! AC-AUDIO-4 / 9 / 11: the real mpv engine, audio to `ao=null`, on two generated tones.
//!
//! Runs where libmpv loads. Where it does not, the test prints a SKIP line — unless
//! `LUCIDRA_REQUIRE_MPV=1` (Linux CI installs libmpv), where a missing libmpv fails it: a skip
//! must never pass for a run.
mod support;

use std::sync::mpsc;
use std::time::Duration;

use lucidra_player::mpv::{self, Mpv};
use lucidra_player::{AudioOptions, Event, PlaybackEngine};

fn engine() -> Option<(Mpv, mpsc::Receiver<Event>)> {
    if let Err(e) = mpv::library() {
        if std::env::var_os("LUCIDRA_REQUIRE_MPV").is_some_and(|v| v == "1") {
            panic!("LUCIDRA_REQUIRE_MPV=1 but libmpv did not load: {e}");
        }
        eprintln!("SKIP (no libmpv here): {e}");
        return None;
    }
    let (to, from) = mpsc::channel();
    let options = AudioOptions {
        audio_out: Some("null".into()),
        ..AudioOptions::default()
    };
    let mpv = Mpv::new(&options, move |e| {
        let _ = to.send(e);
    })
    .expect("mpv starts");
    Some((mpv, from))
}

/// The next event that `want` accepts, within `secs` (the others are returned too, in order).
fn wait_for(
    rx: &mpsc::Receiver<Event>,
    secs: u64,
    want: impl Fn(&Event) -> bool,
) -> (Option<Event>, Vec<Event>) {
    let deadline = std::time::Instant::now() + Duration::from_secs(secs);
    let mut seen = Vec::new();
    while let Some(left) = deadline.checked_duration_since(std::time::Instant::now()) {
        match rx.recv_timeout(left) {
            Ok(e) if want(&e) => return (Some(e), seen),
            Ok(e) => seen.push(e),
            Err(_) => break,
        }
    }
    (None, seen)
}

#[test]
fn ac_audio_4_plays_two_tracks_gaplessly_with_positions_then_ends() {
    let Some((mpv, rx)) = engine() else { return };
    let dir = support::temp_dir("engine-gapless");
    // Arabic names: paths pass to mpv as bytes / UTF-8 (AC-AUDIO-11)
    let a = dir.join("أ first.wav");
    let b = dir.join("ب second.wav");
    support::wav_tone(&a, 1.0, 440.0);
    support::wav_tone(&b, 1.0, 660.0);

    mpv.want_position(true);
    mpv.load(&a, 0.0, false);
    mpv.set_next(Some(&b));
    let (started, _) = wait_for(&rx, 10, |e| matches!(e, Event::Started { .. }));
    match started {
        Some(Event::Started { path, duration }) => {
            assert_eq!(path, a);
            assert!(
                duration.is_some_and(|d| (d - 1.0).abs() < 0.1),
                "{duration:?}"
            );
        }
        other => panic!("no Started: {other:?}"),
    }
    let (advanced, before) = wait_for(&rx, 10, |e| matches!(e, Event::Advanced { .. }));
    match advanced {
        Some(Event::Advanced { path, duration }) => {
            assert_eq!(path, b, "the second file took over by itself");
            assert!(
                duration.is_some_and(|d| (d - 1.0).abs() < 0.1),
                "{duration:?}"
            );
        }
        other => panic!("no Advanced: {other:?} after {before:?}"),
    }
    let positions = before
        .iter()
        .filter(|e| matches!(e, Event::Position(_)))
        .count();
    // ~1 s of play at ≤ 4 a second (+1 after the start)
    assert!(
        (1..=6).contains(&positions),
        "{positions} positions: {before:?}"
    );
    assert!(
        !before.iter().any(|e| matches!(e, Event::Ended)),
        "no end between gapless tracks: {before:?}"
    );
    let (ended, _) = wait_for(&rx, 10, |e| matches!(e, Event::Ended));
    assert_eq!(ended, Some(Event::Ended));
    mpv.shutdown();
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn ac_audio_9_no_position_events_while_paused() {
    let Some((mpv, rx)) = engine() else { return };
    let dir = support::temp_dir("engine-paused");
    let a = dir.join("tone.wav");
    support::wav_tone(&a, 3.0, 440.0);
    mpv.want_position(true);
    mpv.load(&a, 1.0, true);
    let (started, _) = wait_for(&rx, 10, |e| matches!(e, Event::Started { .. }));
    assert!(started.is_some(), "loaded, paused");
    // the start seek reports its position once; then nothing while paused
    let (pos, _) = wait_for(&rx, 5, |e| matches!(e, Event::Position(_)));
    match pos {
        Some(Event::Position(t)) => assert!((t - 1.0).abs() < 0.2, "{t}"),
        other => panic!("no position after the start seek: {other:?}"),
    }
    // (the load and the start seek each end in a playback restart, which reports the position
    // once: let those settle, then a paused engine must stay silent)
    std::thread::sleep(Duration::from_millis(600));
    while rx.try_recv().is_ok() {}
    let (more, seen) = wait_for(&rx, 2, |e| matches!(e, Event::Position(_)));
    assert_eq!(more, None, "paused, yet: {seen:?}");
    // playing again: positions come back
    mpv.set_paused(false);
    let (pos, _) = wait_for(&rx, 5, |e| matches!(e, Event::Position(_)));
    assert!(pos.is_some());
    mpv.shutdown();
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn ac_audio_11_an_unplayable_file_fails_with_a_message() {
    let Some((mpv, rx)) = engine() else { return };
    let dir = support::temp_dir("engine-bad");
    let bad = dir.join("broken.mp3");
    std::fs::write(&bad, b"this is not an mp3 at all").unwrap();
    mpv.load(&bad, 0.0, false);
    let (failed, seen) = wait_for(&rx, 10, |e| matches!(e, Event::Failed { .. }));
    match failed {
        Some(Event::Failed { path, message }) => {
            assert_eq!(path, bad);
            assert!(!message.is_empty());
        }
        other => panic!("no Failed: {other:?} after {seen:?}"),
    }
    mpv.shutdown();
    let _ = std::fs::remove_dir_all(&dir);
}
