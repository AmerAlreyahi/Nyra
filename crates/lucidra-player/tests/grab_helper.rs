// SPDX-License-Identifier: GPL-3.0-or-later
//! ADR 0018: frame grabs run in a helper process (`lucidra-grab`): the app never loads libmpv, a
//! stalled or killed helper costs one grab and is replaced, a good frame stops the grab, a cancel
//! stops it, and several helpers grab at once.
//!
//! Runs where libmpv loads (the HELPER loads it, never this test); elsewhere every test prints a
//! visible `SKIP` and returns, unless `LUCIDRA_REQUIRE_MPV=1`, where it fails.
mod support;

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use lucidra_player::mpv::grab::{
    Fail,
    child::{frames, helper_pids, set_executable, shutdown},
};
#[cfg(unix)]
use lucidra_player::mpv::grab::{Limits, child::frames_within};
use support::{Dir, serial};

fn film(dir: &Dir, name: &str, secs: f32) -> PathBuf {
    let p = dir.0.join(name);
    support::y4m_luma(&p, 96, 54, 5, secs, |f, _, _| (60 + 2 * f).min(250) as u8);
    p
}

/// Points the grabs at the real helper binary and checks it can grab (libmpv is there); `false`
/// is the visible skip (a failure under `LUCIDRA_REQUIRE_MPV=1`).
fn helper_here(dir: &Dir) -> bool {
    set_executable(
        PathBuf::from(env!("CARGO_BIN_EXE_lucidra-grab")),
        Vec::new(),
    );
    let probe = film(dir, "probe.y4m", 4.0);
    match frames(&probe, &dir.scratch(), &|| false, &mut |_| true) {
        Err(Fail::NoLibrary) => {
            if std::env::var_os("LUCIDRA_REQUIRE_MPV").is_some_and(|v| v == "1") {
                panic!("LUCIDRA_REQUIRE_MPV=1 but the grab helper could not load libmpv");
            }
            eprintln!("SKIP grab helper test (no libmpv here)");
            false
        }
        other => {
            assert_eq!(other, Ok(()), "the probe grab");
            true
        }
    }
}

fn grab_one(film: &Path, scratch: &Path) -> Result<usize, Fail> {
    let mut n = 0;
    frames(film, scratch, &|| false, &mut |_| {
        n += 1;
        true
    })
    .map(|()| n)
}

#[cfg(target_os = "linux")]
#[test]
fn adr_0018_the_app_process_never_loads_libmpv() {
    let _one = serial();
    let d = Dir::new("vt-h-maps");
    if !helper_here(&d) {
        return;
    }
    let f = film(&d, "a.y4m", 10.0);
    assert_eq!(grab_one(&f, &d.scratch()), Ok(1));
    assert!(!helper_pids().is_empty(), "a helper does the grab");
    let maps = std::fs::read_to_string("/proc/self/maps").unwrap();
    assert!(!maps.contains("libmpv"), "libmpv is mapped into the app");
    shutdown();
}

#[test]
fn adr_0018_every_picture_comes_back_and_a_good_one_stops_the_grab() {
    let _one = serial();
    let d = Dir::new("vt-h-frames");
    if !helper_here(&d) {
        return;
    }
    let f = film(&d, "a.y4m", 20.0);
    let mut all = 0;
    frames(&f, &d.scratch(), &|| false, &mut |jpeg| {
        assert!(jpeg.starts_with(&[0xFF, 0xD8]), "a JPEG");
        all += 1;
        false
    })
    .unwrap();
    assert_eq!(all, 3, "10 %, 25 % and 50 % when none is accepted");
    assert_eq!(
        grab_one(&f, &d.scratch()),
        Ok(1),
        "the first good frame ends it"
    );
    // (the verdict is a cancel: the next grab on the same helper starts clean)
    assert_eq!(grab_one(&f, &d.scratch()), Ok(1));
    shutdown();
}

#[test]
fn adr_0018_a_cancelled_grab_leaves_the_helper_warm() {
    let _one = serial();
    let d = Dir::new("vt-h-cancel");
    if !helper_here(&d) {
        return;
    }
    let f = film(&d, "a.y4m", 20.0);
    let pid = helper_pids();
    let t = Instant::now();
    let r = frames(&f, &d.scratch(), &|| true, &mut |_| true);
    assert_eq!(r, Err(Fail::Cancelled));
    assert!(t.elapsed() < Duration::from_secs(1));
    // a cancel after the grab began
    let polls = std::cell::Cell::new(0);
    let r = frames(
        &f,
        &d.scratch(),
        &|| {
            polls.set(polls.get() + 1);
            polls.get() > 2
        },
        &mut |_| false,
    );
    assert!(matches!(r, Err(Fail::Cancelled) | Ok(())), "{r:?}");
    assert_eq!(
        helper_pids(),
        pid,
        "the helper stayed (no kill, no respawn)"
    );
    assert_eq!(grab_one(&f, &d.scratch()), Ok(1), "and still grabs");
    shutdown();
}

#[test]
fn adr_0018_bad_files_fail_quietly_in_the_helper() {
    let _one = serial();
    let d = Dir::new("vt-h-bad");
    if !helper_here(&d) {
        return;
    }
    let empty = d.0.join("empty.mp4");
    std::fs::write(&empty, b"").unwrap();
    assert_eq!(grab_one(&empty, &d.scratch()), Err(Fail::NotAFile));
    assert_eq!(
        grab_one(&d.0.join("gone.mp4"), &d.scratch()),
        Err(Fail::NotAFile)
    );
    let junk = d.0.join("junk.mp4");
    std::fs::write(&junk, vec![7u8; 4096]).unwrap();
    assert_eq!(grab_one(&junk, &d.scratch()), Err(Fail::Unplayable));
    let f = film(&d, "ok.y4m", 10.0);
    assert_eq!(grab_one(&f, &d.scratch()), Ok(1), "the next film goes on");
    shutdown();
}

#[test]
fn adr_0018_helpers_grab_in_parallel() {
    let _one = serial();
    let d = Dir::new("vt-h-par");
    if !helper_here(&d) {
        return;
    }
    let f = film(&d, "a.y4m", 10.0);
    let scratch = d.scratch();
    let seen = std::sync::Mutex::new(std::collections::BTreeSet::new());
    std::thread::scope(|s| {
        for _ in 0..3 {
            s.spawn(|| {
                for _ in 0..4 {
                    assert_eq!(grab_one(&f, &scratch), Ok(1));
                    seen.lock().unwrap().extend(helper_pids());
                }
            });
        }
    });
    assert!(
        seen.lock().unwrap().len() >= 2,
        "{:?}",
        seen.lock().unwrap()
    );
    shutdown();
}

#[test]
fn review_a_helper_that_cannot_start_is_retried_not_no_library() {
    let _one = serial();
    let d = Dir::new("vt-h-missing");
    set_executable(d.0.join("no-such-helper"), Vec::new());
    let f = film(&d, "a.y4m", 4.0);
    // (a spawn that fails says nothing about libmpv: the film is asked again)
    assert_eq!(grab_one(&f, &d.scratch()), Err(Fail::Unavailable));
    assert_eq!(grab_one(&f, &d.scratch()), Err(Fail::Unavailable));
    set_executable(
        PathBuf::from(env!("CARGO_BIN_EXE_lucidra-grab")),
        Vec::new(),
    );
    shutdown();
}

#[test]
fn adr_0018_a_helper_that_finds_no_libmpv_is_no_library_and_not_retried() {
    let _one = serial();
    let d = Dir::new("vt-h-nolib");
    set_executable(
        PathBuf::from(env!("CARGO_BIN_EXE_lucidra-grab")),
        Vec::new(),
    );
    let f = film(&d, "a.y4m", 4.0);
    // SAFETY: the tests of this file take turns (`serial`), and nothing else reads the variable.
    // (CI points the variable at its libmpv: put that back afterwards, the tests after this one need it)
    let before = std::env::var_os("LUCIDRA_LIBMPV");
    unsafe { std::env::set_var("LUCIDRA_LIBMPV", d.0.join("no-libmpv.so")) };
    assert_eq!(grab_one(&f, &d.scratch()), Err(Fail::NoLibrary));
    let t = Instant::now();
    assert_eq!(grab_one(&f, &d.scratch()), Err(Fail::NoLibrary));
    assert!(t.elapsed() < Duration::from_millis(50), "no second spawn");
    match before {
        Some(v) => unsafe { std::env::set_var("LUCIDRA_LIBMPV", v) },
        None => unsafe { std::env::remove_var("LUCIDRA_LIBMPV") },
    }
    set_executable(
        PathBuf::from(env!("CARGO_BIN_EXE_lucidra-grab")),
        Vec::new(),
    );
    shutdown();
}

/// Signals the helper(s) to stall or die while a grab runs on another thread.
#[cfg(unix)]
fn grab_while(signal: i32, limits: Limits, d: &Dir, f: &Path) -> (Result<usize, Fail>, Vec<u32>) {
    let scratch = d.scratch();
    let r = std::thread::scope(|s| {
        let h = s.spawn(|| {
            let mut n = 0;
            frames_within(f, &scratch, limits, &|| false, &mut |_| {
                n += 1;
                false
            })
            .map(|()| n)
        });
        let t = Instant::now();
        let pids = loop {
            let p = helper_pids();
            if !p.is_empty() || t.elapsed() > Duration::from_secs(5) {
                break p;
            }
            std::thread::sleep(Duration::from_millis(1));
        };
        for &p in &pids {
            // SAFETY: a signal to a child this test started.
            unsafe { libc::kill(p as i32, signal) };
        }
        h.join().unwrap()
    });
    (r, helper_pids())
}

#[cfg(unix)]
#[test]
fn adr_0018_a_stalled_helper_is_killed_replaced_and_the_film_times_out() {
    let _one = serial();
    let d = Dir::new("vt-h-stall");
    if !helper_here(&d) {
        return;
    }
    shutdown();
    let f = film(&d, "a.y4m", 10.0);
    let limits = Limits {
        timeout: Duration::from_millis(300),
        ..Limits::default()
    };
    let t = Instant::now();
    let (r, _) = grab_while(libc::SIGSTOP, limits, &d, &f);
    assert_eq!(r, Err(Fail::Timeout));
    assert!(t.elapsed() < Duration::from_secs(4), "{:?}", t.elapsed());
    assert!(helper_pids().is_empty(), "the stalled helper was killed");
    assert_eq!(grab_one(&f, &d.scratch()), Ok(1), "a fresh helper grabs");
    shutdown();
}

#[cfg(unix)]
#[test]
fn adr_0018_a_crashed_helper_costs_one_film_and_is_replaced() {
    let _one = serial();
    let d = Dir::new("vt-h-crash");
    if !helper_here(&d) {
        return;
    }
    shutdown();
    let f = film(&d, "a.y4m", 10.0);
    let (r, _) = grab_while(libc::SIGKILL, Limits::default(), &d, &f);
    assert_eq!(r, Err(Fail::Unplayable));
    assert_eq!(
        grab_one(&f, &d.scratch()),
        Ok(1),
        "the next grab starts a helper"
    );
    shutdown();
}

/// The app's "enough" is a Cancel the helper obeys at once: ending after the first good picture
/// costs far less than taking all three (each needs a seek and a decode).
#[test]
fn adr_0018_enough_ends_the_helpers_grab_early() {
    let _one = serial();
    let d = Dir::new("vt-h-early");
    if !helper_here(&d) {
        return;
    }
    let f = d.0.join("big.y4m");
    support::y4m_luma(&f, 1280, 720, 2, 40.0, |fr, x, _| (40 + fr + x / 16) as u8);
    let median = |enough: bool| {
        let mut t: Vec<_> = (0..5)
            .map(|_| {
                let t = Instant::now();
                frames(&f, &d.scratch(), &|| false, &mut |_| enough).unwrap();
                t.elapsed()
            })
            .collect();
        t.sort();
        t[2]
    };
    let (one, three) = (median(true), median(false));
    eprintln!("one picture {one:?}, three pictures {three:?}");
    assert!(one * 2 < three, "{one:?} vs {three:?}");
    shutdown();
}

/// A helper the app itself stops (shutdown) under a grab is no verdict on the film: not final.
#[test]
fn review_a_helper_stopped_by_the_app_never_makes_a_film_final() {
    let _one = serial();
    let d = Dir::new("vt-h-stopped");
    if !helper_here(&d) {
        return;
    }
    shutdown();
    let f = d.0.join("big.y4m");
    support::y4m_luma(&f, 1280, 720, 2, 40.0, |fr, x, _| (40 + fr + x / 16) as u8);
    let r = std::thread::scope(|s| {
        let h = s.spawn(|| grab_one(&f, &d.scratch()));
        let t = Instant::now();
        while helper_pids().is_empty() && t.elapsed() < Duration::from_secs(5) {
            std::thread::sleep(Duration::from_millis(1));
        }
        shutdown();
        h.join().unwrap()
    });
    assert!(matches!(r, Err(Fail::Cancelled) | Ok(_)), "{r:?}");
    shutdown();
}

/// AC-SP-2 (the engine's part): one frame at a time, by the same helper process, at the asked
/// time (a film whose picture brightens with time), clamped into the film, quietly failing for a
/// bad file, and stopped by a cancel.
#[test]
fn ac_sp_2_one_frame_at_a_time_through_the_same_helper() {
    use lucidra_player::mpv::grab::child::frame_at;
    let _one = serial();
    let d = Dir::new("sp-h-at");
    if !helper_here(&d) {
        return;
    }
    let f = d.0.join("ramp.y4m");
    // 5 fps, 20 s: frame n has luma 20 + n (so 2 s in is 30, 18 s in is 110)
    support::y4m_luma(&f, 96, 54, 5, 20.0, |n, _, _| (20 + n).min(250) as u8);
    let early = frame_at(&f, &d.scratch(), 2.0, &|| false).unwrap();
    let late = frame_at(&f, &d.scratch(), 18.0, &|| false).unwrap();
    let beyond = frame_at(&f, &d.scratch(), 9999.0, &|| false).unwrap();
    assert!(early.starts_with(&[0xFF, 0xD8]), "a JPEG");
    let luma = |b: &[u8]| {
        let img = image::load_from_memory(b).unwrap().to_luma8();
        img.pixels().map(|p| u64::from(p.0[0])).sum::<u64>() / img.pixels().len() as u64
    };
    assert!(
        luma(&late) > luma(&early) + 30,
        "{} vs {}",
        luma(&late),
        luma(&early)
    );
    assert!(
        luma(&beyond) >= luma(&late),
        "past the end gives the last frame"
    );
    let pids = helper_pids();
    assert_eq!(pids.len(), 1, "the grab helper, not another process type");
    assert_eq!(
        frame_at(&f, &d.scratch(), 1.0, &|| true),
        Err(Fail::Cancelled)
    );
    let empty = d.0.join("empty.y4m");
    std::fs::write(&empty, b"").unwrap();
    assert_eq!(
        frame_at(&empty, &d.scratch(), 1.0, &|| false),
        Err(Fail::NotAFile)
    );
    assert_eq!(helper_pids(), pids, "the helper stayed warm");
    shutdown();
}

/// Review 3: the preview under the pointer goes before grid thumbnails waiting for a turn.
#[test]
fn ac_sp_2_a_hovered_preview_goes_before_queued_grid_thumbnails() {
    use lucidra_player::mpv::grab::child::frame_at;
    use std::sync::{Arc, Mutex};
    let _one = serial();
    let d = Dir::new("sp-h-prio");
    if !helper_here(&d) {
        return;
    }
    let f = film(&d, "a.y4m", 20.0);
    let order = Arc::new(Mutex::new(Vec::new()));
    let mut threads = Vec::new();
    // nine grid grabs: three run (each held ~0.6 s by its slow `accept`), six queue behind them
    for n in 0..9 {
        let (f, s, order) = (f.clone(), d.scratch(), order.clone());
        threads.push(std::thread::spawn(move || {
            let _ = frames(&f, &s, &|| false, &mut |_| {
                std::thread::sleep(Duration::from_millis(200));
                false
            });
            order.lock().unwrap().push(format!("grid{n}"));
        }));
    }
    std::thread::sleep(Duration::from_millis(400));
    frame_at(&f, &d.scratch(), 5.0, &|| false).unwrap();
    order.lock().unwrap().push("hover".to_string());
    for t in threads {
        t.join().unwrap();
    }
    let order = order.lock().unwrap();
    let at = order.iter().position(|o| o == "hover").unwrap();
    assert!(
        at <= 4,
        "the hovered preview waited behind the grid: {order:?}"
    );
    shutdown();
}
