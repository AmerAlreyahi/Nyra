// SPDX-License-Identifier: GPL-3.0-or-later
//! Integration tests for the `lucidra-raw` helper process (ADR 0017): normal open/develop/thumb
//! through the real child process, helper reuse, wall-clock timeout and the OS memory cap. The
//! crash inputs are in `raw_helper_crash.rs`; cancel and priorities in `raw_helper_queue.rs`.
mod common;

use std::time::{Duration, Instant};

use common::*;
use lucidra_media::image::raw_helper;
use lucidra_media::image::testing::solid_jpeg;
use lucidra_media::image::{self as media, Error, Step, Ticket, thumb};

#[test]
fn adr_0017_helper_reuses_process_for_open_full_and_thumb() {
    let _g = setup_helper();
    let dir = temp_dir("reuse");
    let path = dir.join("shot.dng");
    std::fs::write(&path, valid_dng_bytes()).unwrap();

    // First open spawns the helper lazily
    assert_valid_dng_opens(&path);
    let pid1 = raw_helper::helper_pid().expect("helper running");

    // Full develop reuses the exact same helper PID
    let mut got_full = false;
    media::full(&path, &Ticket::new(), |step| match step {
        Ok(Step::Full(px)) => {
            assert_eq!((px.width, px.height), (128, 96));
            got_full = true;
        }
        Ok(_) => {}
        Err(e) => panic!("full develop failed: {e}"),
    });
    assert!(got_full);
    assert_eq!(raw_helper::helper_pid(), Some(pid1), "helper reused");

    // Library thumbnail routes through the helper too and reuses the same PID
    let t = thumb::make(&path, &Ticket::new(), |_| {}).expect("thumb via helper");
    assert_eq!((t.width, t.height), (320, 240));
    assert_eq!(raw_helper::helper_pid(), Some(pid1), "helper reused");

    raw_helper::shutdown();
    assert_eq!(raw_helper::helper_pid(), None);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn adr_0017_wall_clock_timeout_and_memory_cap_recover_cleanly() {
    let _g = setup_helper();
    let dir = temp_dir("timeout-mem");
    let good = dir.join("good.dng");
    let loop_dng = dir.join("loop.dng");
    let entry_bomb = dir.join("entry.dng");
    std::fs::write(&good, valid_dng_bytes()).unwrap();
    std::fs::write(&loop_dng, gen_brk_04_ifd_self_loop()).unwrap();
    std::fs::write(&entry_bomb, gen_brk_14_entry_count_bomb()).unwrap();

    // Test wall-clock timeout (300 ms) on the IFD self-loop
    // SAFETY: serialized by SERIAL mutex; no other threads in this test mutate env vars.
    unsafe {
        std::env::set_var("LUCIDRA_RAW_TIMEOUT_MS", "300");
        std::env::set_var("LUCIDRA_RAW_MEM_LIMIT_MB", "256");
    }
    // The limits are put back however this test ends: a failure here must not leave a 300 ms
    // timeout for the tests after it (macOS CI, run 49105907024: two later tests timed out).
    struct Restore;
    impl Drop for Restore {
        fn drop(&mut self) {
            // SAFETY: serialized by the SERIAL mutex, as above.
            unsafe {
                std::env::remove_var("LUCIDRA_RAW_TIMEOUT_MS");
                std::env::remove_var("LUCIDRA_RAW_MEM_LIMIT_MB");
            }
            raw_helper::shutdown();
        }
    }
    let restore = Restore;
    raw_helper::shutdown(); // pick up new mem limit on spawn

    let t0 = Instant::now();
    let mut err = None;
    media::open(&loop_dng, (1280, 800), &Ticket::new(), |step| {
        if let Err(e) = step {
            err = Some(e);
        }
    });
    assert!(
        matches!(err, Some(Error::Damaged(_))),
        "expected Damaged on timeout/OOM, got {err:?}"
    );
    assert!(
        t0.elapsed() < Duration::from_secs(3),
        "must abort within bounded timeout, took {:?}",
        t0.elapsed()
    );

    // Entry-count bomb under 256 MB memory cap fails cleanly and helper recovers
    let mut err2 = None;
    media::open(&entry_bomb, (1280, 800), &Ticket::new(), |step| {
        if let Err(e) = step {
            err2 = Some(e);
        }
    });
    // ponytail: macOS has no hard memory cap for the helper (RLIMIT_DATA misses mmap, ADR 0017):
    // there the bomb's allocation can succeed lazily and the file opens (raw_helper_bin sees the
    // same). Linux and Windows prove the cap; add a macOS footprint watchdog to drop this.
    if cfg!(target_os = "macos") {
        eprintln!("adr_0017: macOS has no hard memory cap, the entry bomb gave {err2:?}");
    } else {
        assert!(
            matches!(err2, Some(Error::Damaged(_))),
            "the entry bomb under the cap is Damaged, got {err2:?}"
        );
    }

    // Restore defaults and verify fresh helper works
    drop(restore);
    assert_valid_dng_opens(&good);

    raw_helper::shutdown();
    let _ = std::fs::remove_dir_all(&dir);
}

/// Round 3, finding 10: a helper whose hello is not this build's (an upgraded exe, a stray
/// program) is refused, killed and respawned once, then the request fails cleanly.
#[cfg(unix)]
#[test]
fn round3_10_a_helper_of_another_build_is_refused() {
    let _g = setup_helper();
    let dir = temp_dir("hello");
    let good = dir.join("good.dng");
    std::fs::write(&good, valid_dng_bytes()).unwrap();
    raw_helper::set_executable(
        "/bin/sh".into(),
        vec![
            "-c".into(),
            r"printf '\005\000\000\000hello'; sleep 5".into(),
        ],
    );
    let t0 = Instant::now();
    let mut err = None;
    media::open(&good, (1280, 800), &Ticket::new(), |s| {
        if let Err(e) = s {
            err = Some(e);
        }
    });
    assert!(
        matches!(&err, Some(Error::Io(m)) if m.contains("unavailable")),
        "{err:?}"
    );
    assert!(t0.elapsed() < Duration::from_secs(2));
    assert_eq!(raw_helper::helper_pid(), None, "the stranger was killed");
    // and the real helper works again once pointed back
    let exe = std::path::PathBuf::from(env!("CARGO_BIN_EXE_lucidra-raw"));
    raw_helper::set_executable(exe, Vec::new());
    assert_valid_dng_opens(&good);
    raw_helper::shutdown();
}

/// Round 3, finding 9: the helper starts with a cleared environment (no tokens, no hooks the
/// parent did not list), whatever the parent has set.
#[cfg(unix)]
#[test]
fn round3_9_the_helper_does_not_inherit_the_parents_environment() {
    let _g = setup_helper();
    let dir = temp_dir("env");
    let good = dir.join("good.dng");
    std::fs::write(&good, valid_dng_bytes()).unwrap();
    let out = dir.join("env.txt");
    unsafe { std::env::set_var("LUCIDRA_TEST_SECRET", "hunter2") };
    raw_helper::set_executable(
        "/bin/sh".into(),
        vec![
            "-c".into(),
            format!("/usr/bin/env > '{}'; sleep 1", out.display()),
        ],
    );
    media::open(&good, (1280, 800), &Ticket::new(), |_| {});
    unsafe { std::env::remove_var("LUCIDRA_TEST_SECRET") };
    let seen = std::fs::read_to_string(&out).unwrap();
    assert!(
        !seen.contains("hunter2") && !seen.contains("HOME="),
        "leaked: {seen}"
    );
    raw_helper::shutdown();
}

/// Round 3, finding 12: RAW is decided by extension (no extra read for other formats); a DNG
/// renamed `.jpg` is still caught from the bytes the plain read has and goes to the helper, and a
/// real JPEG never starts one.
#[test]
fn round3_12_extension_decides_and_a_disguised_dng_still_reaches_the_helper() {
    let _g = setup_helper();
    raw_helper::shutdown();
    let dir = temp_dir("disguise");
    let jpg = dir.join("real.jpg");
    std::fs::write(&jpg, solid_jpeg(64, 48, [1, 2, 3])).unwrap();
    let mut got = false;
    media::open(&jpg, (640, 480), &Ticket::new(), |s| {
        got |= matches!(s, Ok(Step::Screen(_)))
    });
    assert!(got);
    assert_eq!(
        raw_helper::helper_pid(),
        None,
        "a JPEG never starts the helper"
    );
    let fake = dir.join("renamed.jpg");
    std::fs::write(&fake, valid_dng_bytes()).unwrap();
    assert_valid_dng_opens(&fake);
    assert!(
        raw_helper::helper_pid().is_some(),
        "a DNG named .jpg is decoded in the helper"
    );
    raw_helper::shutdown();
}

/// Re-review 2: a JPEG named `.nef`, `.dng` or `.cr2` is not "damaged": the helper says it is not
/// a RAW and the normal in-process decode shows it (open, full and library thumbnail).
#[test]
fn rereview_2_a_jpeg_with_a_raw_extension_decodes_normally() {
    let _g = setup_helper();
    let dir = temp_dir("jpeg-as-raw");
    for ext in ["nef", "dng", "cr2"] {
        let p = dir.join(format!("photo.{ext}"));
        std::fs::write(&p, solid_jpeg(64, 48, [9, 8, 7])).unwrap();
        let (mut screen, mut err) = (false, None);
        media::open(&p, (640, 480), &Ticket::new(), |s| match s {
            Ok(Step::Screen(_)) => screen = true,
            Err(e) => err = Some(e),
            _ => {}
        });
        assert!(screen && err.is_none(), "{ext}: open gave {err:?}");
        let mut full = false;
        media::full(&p, &Ticket::new(), |s| {
            full |= matches!(s, Ok(Step::Full(_)))
        });
        assert!(full, "{ext}: full level");
        let t = thumb::make(&p, &Ticket::new(), |_| {}).unwrap_or_else(|e| panic!("{ext}: {e}"));
        assert_eq!((t.width, t.height), (64, 48), "{ext}: thumbnail");
    }
    raw_helper::shutdown();
}

/// Re-review 5: an unwritable temp dir, or a planted `lucidra-raw-<uid>`, must not break RAW opens
/// and thumbnails: a thumbnail never needs a file, a big payload without one takes the pipe.
#[cfg(unix)]
#[test]
fn rereview_5_an_unusable_temp_dir_falls_back_to_the_pipe() {
    use std::os::unix::fs::MetadataExt;
    let _g = setup_helper();
    let dir = temp_dir("bad-tmp");
    let p = dir.join("shot.dng");
    std::fs::write(&p, valid_dng_bytes()).unwrap();
    let uid = std::fs::metadata(&dir).unwrap().uid();
    // 1) the temp dir cannot be created; 2) the private name is a planted symlink
    let planted = dir.join("planted");
    std::fs::create_dir_all(&planted).unwrap();
    std::os::unix::fs::symlink(&dir, planted.join(format!("lucidra-raw-{uid}"))).unwrap();
    let old = std::env::var_os("TMPDIR");
    for tmp in [dir.join("missing/deeper"), planted] {
        unsafe {
            std::env::set_var("TMPDIR", &tmp);
            // every pixel payload is "large": the temp file would be used if there were one
            std::env::set_var("LUCIDRA_RAW_INLINE_LIMIT", "1000");
        }
        raw_helper::shutdown();
        let t = thumb::make(&p, &Ticket::new(), |_| {}).expect("thumbnail without a temp dir");
        assert_eq!((t.width, t.height), (320, 240));
        assert_valid_dng_opens(&p);
        let mut full = None;
        media::full(&p, &Ticket::new(), |s| {
            if let Ok(Step::Full(px)) = s {
                full = Some((px.width, px.height));
            }
        });
        assert_eq!(full, Some((128, 96)), "develop over the pipe with {tmp:?}");
    }
    unsafe {
        std::env::remove_var("LUCIDRA_RAW_INLINE_LIMIT");
        match old {
            Some(v) => std::env::set_var("TMPDIR", v),
            None => std::env::remove_var("TMPDIR"),
        }
    }
    raw_helper::shutdown();
}

/// Re-review 6: the extension decides, so a photo costs ONE read of its file and a RAW none in
/// this process (the helper reads it): no sniff before the real read (docs/perf.md, "saved read").
#[test]
fn rereview_6_the_extension_decides_without_an_extra_read_of_the_file() {
    use lucidra_media::image::decode::SOURCE_OPENS;
    use std::sync::atomic::Ordering::Relaxed;
    let _g = setup_helper();
    let dir = temp_dir("reads");
    let jpg = dir.join("photo.jpg");
    std::fs::write(&jpg, solid_jpeg(64, 48, [1, 2, 3])).unwrap();
    let dng = dir.join("shot.dng");
    std::fs::write(&dng, valid_dng_bytes()).unwrap();
    let disguised = dir.join("shot.jpg.renamed.jpg");
    std::fs::write(&disguised, valid_dng_bytes()).unwrap();
    let reads = |f: &dyn Fn()| {
        let before = SOURCE_OPENS.load(Relaxed);
        f();
        SOURCE_OPENS.load(Relaxed) - before
    };
    let got = [
        reads(&|| {
            thumb::make(&jpg, &Ticket::new(), |_| {}).unwrap();
        }),
        reads(&|| media::open(&jpg, (640, 480), &Ticket::new(), |_| {})),
        reads(&|| assert_valid_dng_opens(&dng)),
        reads(&|| {
            thumb::make(&dng, &Ticket::new(), |_| {}).unwrap();
        }),
        reads(&|| media::full(&dng, &Ticket::new(), |_| {})),
        // a DNG named .jpg: one plain read finds out, then the helper reads it
        reads(&|| assert_valid_dng_opens(&disguised)),
    ];
    assert_eq!(
        got,
        [1, 1, 0, 0, 0, 1],
        "reads by this process: jpg thumb, jpg open, dng open, dng thumb, dng full, disguised dng"
    );
    raw_helper::shutdown();
}
