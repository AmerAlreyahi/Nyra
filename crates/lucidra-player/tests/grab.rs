// SPDX-License-Identifier: GPL-3.0-or-later
//! AC-VT-1 / 3 / 4: the real frame grab (headless libmpv) on generated films.
//!
//! Runs where libmpv loads; elsewhere every test prints a visible `SKIP` line and returns, unless
//! `LUCIDRA_REQUIRE_MPV=1` (CI sets it on all three OSs), where a missing libmpv fails the test.
//! Films are YUV4MPEG2 written by the test itself (no encoder needed: Windows CI has none); the
//! ones that need an encoder (8K, a truncated MP4) run where `ffmpeg` is on PATH and print a
//! `SKIP` line elsewhere.
mod support;

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use lucidra_player::mpv::{
    self,
    grab::{self, Fail, Limits},
};

fn serial() -> std::sync::MutexGuard<'static, ()> {
    static SERIAL: std::sync::Mutex<()> = std::sync::Mutex::new(());
    SERIAL.lock().unwrap_or_else(|e| e.into_inner())
}

/// `true` where grabs can run; else the visible skip (or the failure, in CI).
fn mpv_here() -> bool {
    match mpv::library() {
        Ok(_) => true,
        Err(e) => {
            if std::env::var_os("LUCIDRA_REQUIRE_MPV").is_some_and(|v| v == "1") {
                panic!("LUCIDRA_REQUIRE_MPV=1 but libmpv did not load: {e}");
            }
            eprintln!("SKIP grab test (no libmpv here): {e}");
            false
        }
    }
}

fn need_ffmpeg() -> bool {
    let ok = support::ffmpeg();
    if !ok {
        eprintln!("SKIP grab test (no ffmpeg on PATH)");
    }
    ok
}

struct Dir(PathBuf);
impl Dir {
    fn new(name: &str) -> Dir {
        Dir(support::temp_dir(name))
    }
    fn scratch(&self) -> PathBuf {
        self.0.join("scratch")
    }
}
impl Drop for Dir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// The mean luma (0–255) of a JPEG.
fn luma(jpeg: &[u8]) -> f32 {
    let img = image::load_from_memory_with_format(jpeg, image::ImageFormat::Jpeg)
        .expect("a JPEG frame")
        .to_luma8();
    img.pixels().map(|p| f32::from(p.0[0])).sum::<f32>() / img.pixels().len() as f32
}

/// Every frame of `film`, accepting none (all three positions are taken).
fn all_frames(film: &Path, scratch: &Path) -> Result<Vec<f32>, Fail> {
    let mut out = Vec::new();
    grab::frames(film, scratch, &|| false, &mut |b| {
        out.push(luma(b));
        false
    })
    .map(|()| out)
}

/// A `secs`-long film whose brightness is `30 + 10 t` (t in seconds): its picture says when it
/// was taken.
fn ramp(dir: &Dir, name: &str, secs: f32) -> PathBuf {
    let p = dir.0.join(name);
    support::y4m_luma(&p, 96, 54, 5, secs, |f, _, _| (30 + 2 * f).min(250) as u8);
    p
}

fn assert_near(got: f32, want: f32, what: &str) {
    assert!((got - want).abs() < 14.0, "{what}: {got} vs {want}");
}

#[test]
fn ac_vt_1_frames_come_from_10_then_25_then_50_percent() {
    let _one = serial();
    if !mpv_here() {
        return;
    }
    let d = Dir::new("vt-ramp");
    let film = ramp(&d, "ramp.y4m", 20.0);
    let got = all_frames(&film, &d.scratch()).unwrap();
    // 2 s, 5 s, 10 s of a film that is 30 + 10 t bright
    assert_eq!(got.len(), 3, "{got:?}");
    assert_near(got[0], 50.0, "10 %");
    assert_near(got[1], 80.0, "25 %");
    assert_near(got[2], 130.0, "50 %");
}

#[test]
fn ac_vt_1_a_good_first_frame_stops_the_grab() {
    let _one = serial();
    if !mpv_here() {
        return;
    }
    let d = Dir::new("vt-first");
    let film = ramp(&d, "ramp.y4m", 20.0);
    let mut calls = 0;
    grab::frames(&film, &d.scratch(), &|| false, &mut |_| {
        calls += 1;
        true
    })
    .unwrap();
    assert_eq!(calls, 1);
}

#[test]
fn ac_vt_1_a_film_under_ten_seconds_is_taken_at_one_second() {
    let _one = serial();
    if !mpv_here() {
        return;
    }
    let d = Dir::new("vt-short");
    let film = ramp(&d, "short.y4m", 6.0);
    let got = all_frames(&film, &d.scratch()).unwrap();
    // 1 s, then 25 % (1.5 s) and 50 % (3 s)
    assert_near(got[0], 40.0, "1 s");
    assert_near(got[1], 45.0, "1.5 s");
    assert_near(got[2], 60.0, "3 s");
}

#[test]
fn ac_vt_3_a_handle_is_reused_and_freed_when_idle_and_nothing_is_left_behind() {
    let _one = serial();
    if !mpv_here() {
        return;
    }
    let d = Dir::new("vt-idle");
    let film = ramp(&d, "ramp.y4m", 8.0);
    let limits = Limits {
        idle_for: Duration::from_millis(400),
        ..Limits::default()
    };
    let one = |film: &Path| {
        grab::frames_within(film, &d.scratch(), limits, &|| false, &mut |_| true).unwrap();
    };
    one(&film);
    assert_eq!(grab::idle_handles(), 1, "kept for the next film");
    let t = Instant::now();
    one(&film);
    one(&film);
    assert_eq!(grab::idle_handles(), 1, "reused, not piled up");
    assert!(t.elapsed() < Duration::from_secs(3));
    // (idle_for counts from the last grab)
    let freed = (0..50).any(|_| {
        std::thread::sleep(Duration::from_millis(100));
        grab::idle_handles() == 0
    });
    assert!(freed, "the idle handle was not freed");
    assert!(
        std::fs::read_dir(d.scratch()).unwrap().next().is_none(),
        "frame files are removed"
    );
}

#[test]
fn ac_vt_3_a_cancelled_grab_stops_and_the_next_film_goes_on() {
    let _one = serial();
    if !mpv_here() {
        return;
    }
    let d = Dir::new("vt-cancel");
    let film = ramp(&d, "ramp.y4m", 8.0);
    let t = Instant::now();
    let got = grab::frames(&film, &d.scratch(), &|| true, &mut |_| true);
    assert_eq!(got, Err(Fail::Cancelled));
    // cancelled while mpv works: the first look at the flag after the film was asked for
    let asked = std::cell::Cell::new(0);
    let got = grab::frames(
        &film,
        &d.scratch(),
        &|| {
            asked.set(asked.get() + 1);
            asked.get() > 2
        },
        &mut |_| true,
    );
    assert_eq!(got, Err(Fail::Cancelled));
    assert!(t.elapsed() < Duration::from_secs(3));
    grab::frames(&film, &d.scratch(), &|| false, &mut |_| true).expect("the next film");
}

#[test]
fn ac_vt_3_a_grab_past_its_timeout_fails_and_frees_its_handle() {
    let _one = serial();
    if !mpv_here() {
        return;
    }
    let d = Dir::new("vt-timeout");
    let film = ramp(&d, "ramp.y4m", 8.0);
    let limits = Limits {
        timeout: Duration::from_millis(1),
        ..Limits::default()
    };
    let t = Instant::now();
    let got = grab::frames_within(&film, &d.scratch(), limits, &|| false, &mut |_| true);
    assert_eq!(got, Err(Fail::Timeout));
    assert!(t.elapsed() < Duration::from_secs(2));
    // (it took an idle handle, if one was there, and did not give it back)
    assert_eq!(grab::idle_handles(), 0, "a timed-out handle is not kept");
    grab::frames(&film, &d.scratch(), &|| false, &mut |_| true).expect("a new handle works");
}

/// Runs one grab of `film` and checks it ended within the timeout (plus a margin for freeing
/// the handle), whatever it gave.
fn within_budget(film: &Path, scratch: &Path) -> Result<(), Fail> {
    let t = Instant::now();
    let got = grab::frames(film, scratch, &|| false, &mut |_| true);
    let took = t.elapsed();
    eprintln!("grab {} -> {got:?} in {took:?}", film.display());
    assert!(
        took < grab::TIMEOUT + Duration::from_secs(2),
        "{} took {took:?}",
        film.display()
    );
    got
}

#[test]
fn ac_vt_4_hostile_films_fail_quietly_and_the_next_tile_goes_on() {
    let _one = serial();
    if !mpv_here() {
        return;
    }
    let d = Dir::new("vt-hostile");
    let good = ramp(&d, "good.y4m", 8.0);
    let ok = || grab::frames(&good, &d.scratch(), &|| false, &mut |_| true);

    // 0 bytes, a folder, a path that is not there
    let empty = d.0.join("empty.mp4");
    std::fs::write(&empty, b"").unwrap();
    assert_eq!(within_budget(&empty, &d.scratch()), Err(Fail::NotAFile));
    assert_eq!(within_budget(&d.0, &d.scratch()), Err(Fail::NotAFile));
    assert_eq!(
        within_budget(&d.0.join("gone.mp4"), &d.scratch()),
        Err(Fail::NotAFile)
    );
    assert_eq!(ok(), Ok(()));

    // audio only: no picture
    let wav = d.0.join("tone.wav");
    support::wav_tone(&wav, 2.0, 440.0);
    assert_eq!(within_budget(&wav, &d.scratch()), Err(Fail::Unplayable));
    assert_eq!(ok(), Ok(()));

    // noise named like a film (a codec mpv has not got, a damaged container)
    let noise = d.0.join("noise.mkv");
    let bytes: Vec<u8> = (0..200_000u32)
        .map(|i| (i.wrapping_mul(2_654_435_761) >> 13) as u8)
        .collect();
    std::fs::write(&noise, bytes).unwrap();
    assert_eq!(within_budget(&noise, &d.scratch()), Err(Fail::Unplayable));
    assert_eq!(ok(), Ok(()));

    // truncated: a header and half a frame
    let cut = d.0.join("cut.y4m");
    let whole = std::fs::read(&good).unwrap();
    std::fs::write(&cut, &whole[..80]).unwrap();
    let _ = within_budget(&cut, &d.scratch());
    assert_eq!(ok(), Ok(()));

    // a playlist named like a film is not followed
    let list = d.0.join("list.mp4");
    std::fs::write(&list, format!("#EXTM3U\n{}\n", good.display())).unwrap();
    assert_eq!(within_budget(&list, &d.scratch()), Err(Fail::Unplayable));
    assert_eq!(ok(), Ok(()));
}

#[test]
fn ac_vt_4_a_film_deleted_while_it_is_grabbed_never_hangs() {
    let _one = serial();
    if !mpv_here() {
        return;
    }
    let d = Dir::new("vt-deleted");
    for pause_ms in [0u64, 5, 20, 60] {
        let film = ramp(&d, &format!("going-{pause_ms}.y4m"), 30.0);
        let victim = film.clone();
        let killer = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(pause_ms));
            let _ = std::fs::remove_file(victim);
        });
        let _ = within_budget(&film, &d.scratch());
        killer.join().unwrap();
    }
    let good = ramp(&d, "good.y4m", 8.0);
    assert_eq!(within_budget(&good, &d.scratch()), Ok(()));
}

#[test]
fn ac_vt_4_a_ten_hour_film_is_grabbed_within_the_timeout() {
    let _one = serial();
    if !mpv_here() {
        return;
    }
    let d = Dir::new("vt-10h");
    // 36,000 one-second frames of 16 x 16 (14 MB): ten hours long
    let film = d.0.join("long.y4m");
    support::y4m_luma(&film, 16, 16, 1, 36_000.0, |f, _, _| (f / 150) as u8);
    let _ = within_budget(&film, &d.scratch());
    let _ = std::fs::remove_file(&film);
}

#[test]
fn ac_vt_4_an_8k_film_is_grabbed_within_the_timeout() {
    let _one = serial();
    if !mpv_here() || !need_ffmpeg() {
        return;
    }
    let d = Dir::new("vt-8k");
    let film = d.0.join("8k.mp4");
    let made = std::process::Command::new("ffmpeg")
        .args([
            "-hide_banner",
            "-loglevel",
            "error",
            "-nostdin",
            "-y",
            "-f",
            "lavfi",
            "-i",
        ])
        .arg("testsrc2=size=7680x4320:rate=1")
        .args([
            "-t",
            "3",
            "-c:v",
            "libx264",
            "-preset",
            "ultrafast",
            "-pix_fmt",
            "yuv420p",
        ])
        .arg(&film)
        .status();
    if !made.is_ok_and(|s| s.success()) {
        eprintln!("SKIP 8K grab test (ffmpeg has no libx264)");
        return;
    }
    // (a slow machine may time out: it must not hang, and a frame must not exceed the cap)
    let got = within_budget(&film, &d.scratch());
    assert!(matches!(got, Ok(()) | Err(Fail::Timeout)), "{got:?}");
}

#[test]
fn ac_vt_4_a_truncated_mp4_fails_quietly() {
    let _one = serial();
    if !mpv_here() || !need_ffmpeg() {
        return;
    }
    let d = Dir::new("vt-trunc");
    let full = d.0.join("full.mp4");
    let made = std::process::Command::new("ffmpeg")
        .args([
            "-hide_banner",
            "-loglevel",
            "error",
            "-nostdin",
            "-y",
            "-f",
            "lavfi",
            "-i",
        ])
        .arg("testsrc2=size=640x360:rate=25")
        .args([
            "-t",
            "4",
            "-c:v",
            "libx264",
            "-preset",
            "ultrafast",
            "-pix_fmt",
            "yuv420p",
        ])
        .arg(&full)
        .status();
    if !made.is_ok_and(|s| s.success()) {
        eprintln!("SKIP truncated MP4 test (ffmpeg has no libx264)");
        return;
    }
    let bytes = std::fs::read(&full).unwrap();
    let cut = d.0.join("cut.mp4");
    std::fs::write(&cut, &bytes[..bytes.len() / 2]).unwrap();
    let _ = within_budget(&cut, &d.scratch());
    let good = ramp(&d, "good.y4m", 8.0);
    assert_eq!(within_budget(&good, &d.scratch()), Ok(()));
}

/// Frame files under `dir`, any depth.
fn files_under(dir: &Path) -> usize {
    std::fs::read_dir(dir).map_or(0, |d| {
        d.flatten()
            .map(|e| match e.path().is_dir() {
                true => files_under(&e.path()),
                false => 1,
            })
            .sum()
    })
}

#[test]
fn review_a_cancel_and_timeout_storm_leaves_no_frame_files() {
    let _one = serial();
    if !mpv_here() {
        return;
    }
    let d = Dir::new("vt-storm");
    // 1080p frames at 1 fps: a screenshot takes real time, so cancels land mid-write
    let film = d.0.join("big.y4m");
    support::y4m_luma(&film, 1920, 1080, 1, 12.0, |f, x, _| {
        (40 + f * 5 + x / 16) as u8
    });
    for round in 0..60u64 {
        let polls = std::cell::Cell::new(0u64);
        let after = 2 + round % 14;
        let limits = Limits {
            timeout: Duration::from_millis(if round % 3 == 0 { 30 + round * 3 } else { 5000 }),
            ..Limits::default()
        };
        let _ = grab::frames_within(
            &film,
            &d.scratch(),
            limits,
            &|| {
                polls.set(polls.get() + 1);
                round % 3 != 0 && polls.get() > after
            },
            &mut |_| false,
        );
    }
    // (handles still closing sweep after themselves)
    let clean = (0..100).any(|_| {
        std::thread::sleep(Duration::from_millis(100));
        files_under(&d.scratch()) == 0
    });
    assert!(
        clean,
        "{} frame files left behind",
        files_under(&d.scratch())
    );
}
