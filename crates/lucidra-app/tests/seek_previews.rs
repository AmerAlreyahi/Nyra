// SPDX-License-Identifier: GPL-3.0-or-later
//! AC-SP-2 / AC-SP-4 / AC-SP-5 through the real path: the Player's seek-preview job, the shared
//! grab helper process (`nyra --grab-helper`) and the disk cache. The 1080p H.264 film is made
//! with ffmpeg (skipped visibly without it); libmpv is loaded by the helper (skipped visibly
//! without it, a failure under `LUCIDRA_REQUIRE_MPV=1`).
//!
//! The timing: `cargo test --release -p lucidra-app --test seek_previews -- --nocapture`.
#[path = "../../lucidra-player/tests/support/mod.rs"]
mod support;

use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::time::Instant;

use lucidra_app::video::seek_job;
use lucidra_library::seek;
use lucidra_player::mpv::grab::child::{frame_at, helper_pids, set_executable, shutdown};

/// A 1080p H.264 film of `secs` seconds whose picture moves (so a frame says where it is from).
fn film_1080p(dir: &Path, secs: u32) -> Option<PathBuf> {
    // (a real film to measure on: its path, at least `secs` long; the owner's runs)
    if let Some(real) = std::env::var_os("LUCIDRA_SEEK_FILM") {
        return Some(PathBuf::from(real));
    }
    if !support::ffmpeg() {
        eprintln!("SKIP seek preview test (no ffmpeg here)");
        return None;
    }
    let path = dir.join("film.mp4");
    let ok = std::process::Command::new("ffmpeg")
        .args(["-v", "error", "-y", "-f", "lavfi", "-i"])
        .arg(format!("testsrc2=size=1920x1080:rate=30:duration={secs}"))
        .args([
            "-c:v",
            "libx264",
            "-preset",
            "ultrafast",
            "-g",
            "250",
            "-pix_fmt",
            "yuv420p",
        ])
        .arg(&path)
        .status()
        .is_ok_and(|s| s.success());
    assert!(ok, "ffmpeg could not make the film");
    Some(path)
}

fn helper() {
    set_executable(
        PathBuf::from(env!("CARGO_BIN_EXE_nyra")),
        vec!["--grab-helper".into()],
    );
}

/// `false` is the visible skip: the helper has no libmpv.
fn libmpv_here(film: &Path, scratch: &Path) -> bool {
    match frame_at(film, scratch, 1.0, &|| false) {
        Err(lucidra_player::mpv::grab::Fail::NoLibrary) => {
            assert!(
                std::env::var_os("LUCIDRA_REQUIRE_MPV").is_none_or(|v| v != "1"),
                "LUCIDRA_REQUIRE_MPV=1 but the grab helper could not load libmpv"
            );
            eprintln!("SKIP seek preview test (no libmpv here)");
            false
        }
        other => {
            other.expect("the probe frame");
            true
        }
    }
}

#[test]
fn ac_sp_5_the_first_preview_of_a_1080p_film_is_fast_and_cached_for_the_next_session() {
    helper();
    let dir = support::temp_dir("seek-previews");
    let Some(film) = film_1080p(&dir, 120) else {
        return;
    };
    let cache = dir.join("cache");
    let scratch = lucidra_library::thumbs::scratch(&cache);
    if !libmpv_here(&film, &scratch) {
        return;
    }
    shutdown(); // a cold helper, as at the first hover of a session
    let stop = AtomicBool::new(false);
    let secs = |slot| seek::time_of(slot, 120.0);
    let t = Instant::now();
    let first = seek_job(&cache, &film, 1, None, 6, secs(6), frame_at, &stop);
    let cold = t.elapsed();
    assert!(first.is_ready(), "{first:?}");
    // a warm helper, the neighbours
    let mut warm = Vec::new();
    for slot in [7, 5, 8, 4, 9] {
        let t = Instant::now();
        assert!(seek_job(&cache, &film, 1, None, slot, secs(slot), frame_at, &stop).is_ready());
        warm.push(t.elapsed());
    }
    // the next session: the cache answers and no helper is needed
    shutdown();
    let t = Instant::now();
    assert!(seek_job(&cache, &film, 2, None, 6, secs(6), frame_at, &stop).is_ready());
    let cached = t.elapsed();
    assert!(
        helper_pids().is_empty(),
        "a cached preview never starts the helper"
    );
    warm.sort();
    eprintln!(
        "seek preview 1080p H.264: first (helper cold) {cold:?}, warm median {:?} (n=5), from cache {cached:?}",
        warm[2]
    );
    // (a budget on the optimised build; CI's debug build only proves it works)
    if !cfg!(debug_assertions) {
        assert!(cold.as_millis() <= 250, "AC-SP-5: {cold:?}");
    }
    assert!(cached.as_millis() < 100, "{cached:?}");
    // owner-only files, one folder per film
    let id = seek::film_id(&film).unwrap();
    assert!(seek::file(&cache, &id, secs(6)).is_file());
    shutdown();
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn ac_sp_4_a_hostile_film_gives_no_thumbs() {
    helper();
    let dir = support::temp_dir("seek-hostile");
    let Some(film) = film_1080p(&dir, 20) else {
        return;
    };
    let cache = dir.join("cache");
    if !libmpv_here(&film, &lucidra_library::thumbs::scratch(&cache)) {
        return;
    }
    let stop = AtomicBool::new(false);
    let truncated = dir.join("truncated.mp4");
    let bytes = std::fs::read(&film).unwrap();
    std::fs::write(&truncated, &bytes[..bytes.len() / 50]).unwrap();
    let empty = dir.join("empty.mp4");
    std::fs::write(&empty, b"").unwrap();
    let text = dir.join("text.mp4");
    std::fs::write(&text, b"this is not a film at all".repeat(100)).unwrap();
    for bad in [&truncated, &empty, &text] {
        let made = seek_job(&cache, bad, 1, None, 0, 5.0, frame_at, &stop);
        assert!(!made.is_ready(), "{bad:?}");
    }
    // and the helper is still good for a real film
    assert!(seek_job(&cache, &film, 1, None, 0, 5.0, frame_at, &stop).is_ready());
    shutdown();
    let _ = std::fs::remove_dir_all(&dir);
}

/// AC-SP-1: the preview at 2.5 s of a short recording with one keyframe is the picture of second 2
/// (the owner's bug: it was the picture of another part of the film).
#[test]
fn ac_sp_1_the_preview_shows_what_the_film_shows_at_that_time() {
    helper();
    let dir = support::temp_dir("seek-exact");
    let film = dir.join("colours.mp4");
    if !support::need_ffmpeg() {
        return;
    }
    assert!(support::colour_seconds_film(&film), "ffmpeg made the film");
    let cache = dir.join("cache");
    if !libmpv_here(&film, &lucidra_library::thumbs::scratch(&cache)) {
        return;
    }
    let stop = AtomicBool::new(false);
    let id = seek::film_id(&film).unwrap();
    // (at, the colour of that second: blue, red, white)
    for (at, want) in [
        (2.5, [false, false, true]),
        (0.2, [true, false, false]),
        (4.9, [true, true, true]),
    ] {
        let slot = seek::slot_at(at, 5.0);
        let secs = seek::time_of(slot, 5.0);
        assert!(seek_job(&cache, &film, 1, None, slot, secs, frame_at, &stop).is_ready());
        let shown = seek::read(&cache, &id, secs).unwrap();
        let px = &shown.pixels[shown.pixels.len() / 2..][..3];
        assert_eq!(
            [px[0] > 128, px[1] > 128, px[2] > 128],
            want,
            "the preview at {at} s: {px:?}"
        );
    }
    shutdown();
    let _ = std::fs::remove_dir_all(&dir);
}
