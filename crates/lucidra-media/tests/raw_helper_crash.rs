// SPDX-License-Identifier: GPL-3.0-or-later
//! Crash inputs for the `lucidra-raw` helper (ADR 0017), as committed fixtures under
//! `tests/fixtures/raw-crash/`: for each, the helper really DIES (its pid changes), the app gets a
//! friendly `Damaged`, a library thumbnail's crash leaves the viewer's helper alone, and the next
//! valid RAW opens on a fresh helper. Nothing here skips silently: a missing or stale fixture
//! fails (`LUCIDRA_UPDATE_FIXTURES=1 cargo test -p lucidra-media --test raw_helper_crash` rewrites).
mod common;

use std::path::PathBuf;

use common::*;
use lucidra_media::image::raw_helper;
use lucidra_media::image::{self as media, Error, Step, Ticket, thumb};

const DIR: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/raw-crash");

/// A crash input: what to do to it, and where it kills the helper.
struct Case {
    file: &'static str,
    bytes: fn() -> Vec<u8>,
    /// Opening (the viewer's first step) kills the helper; otherwise only the full develop does.
    open_kills: bool,
    /// The crash is an allocation nobody touches (lazy, no footprint): only a hard address-space cap
    /// ends it, and macOS has none (ADR 0017), so there the file opens, or the develop runs on
    /// (brk05: the helper's pid unchanged in CI run 49140135111).
    // ponytail: macOS skips the crash assertions for these; no cap exists to test, and a footprint
    // watchdog cannot see untouched memory. Drop the flag if macOS gets an address-space cap.
    lazy_alloc: bool,
}

const CRASHES: &[Case] = &[
    Case {
        file: "brk04-ifd-self-loop.dng",
        bytes: gen_brk_04_ifd_self_loop,
        open_kills: true,
        lazy_alloc: false,
    },
    Case {
        file: "brk14-entry-count-bomb.dng",
        bytes: gen_brk_14_entry_count_bomb,
        open_kills: true,
        lazy_alloc: true,
    },
    Case {
        file: "brk17-samples-per-pixel-bomb.dng",
        bytes: gen_brk_17_samples_per_pixel_bomb,
        open_kills: true,
        lazy_alloc: false,
    },
    Case {
        file: "brk05-raw-tile-bomb.dng",
        bytes: gen_brk_05_raw_tile_bomb,
        open_kills: false,
        lazy_alloc: true,
    },
];
const REFUSED: Case = Case {
    file: "brk15-rw2-borders-outside-sensor.rw2",
    bytes: gen_brk_15_rw2_borders_outside_sensor,
    open_kills: false,
    lazy_alloc: false,
};

fn fixture(c: &Case) -> PathBuf {
    PathBuf::from(DIR).join(c.file)
}

fn open_err(p: &std::path::Path) -> Option<Error> {
    let mut err = None;
    media::open(p, (1280, 800), &Ticket::new(), |s| {
        if let Err(e) = s {
            err = Some(e);
        }
    });
    err
}

fn full_err(p: &std::path::Path) -> Option<Error> {
    let mut err = None;
    media::full(p, &Ticket::new(), |s| {
        if let Err(e) = s {
            err = Some(e);
        }
    });
    err
}

#[test]
fn fixtures_are_the_recipes_output() {
    let update = std::env::var_os("LUCIDRA_UPDATE_FIXTURES").is_some();
    for c in CRASHES.iter().chain([&REFUSED]) {
        let want = (c.bytes)();
        let path = fixture(c);
        if update {
            std::fs::create_dir_all(DIR).unwrap();
            std::fs::write(&path, &want).unwrap();
        }
        let got = std::fs::read(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        assert!(
            got == want,
            "{} is stale: rerun with LUCIDRA_UPDATE_FIXTURES=1",
            c.file
        );
        assert!(got.len() < 64 * 1024, "{}: keep fixtures small", c.file);
    }
}

#[test]
fn crash_inputs_kill_the_helper_and_the_app_shows_damaged() {
    let _g = setup_helper();
    // a short deadline keeps the self-loop quick; the others die at once
    unsafe { std::env::set_var("LUCIDRA_RAW_TIMEOUT_MS", "1000") };
    let dir = temp_dir("crash");
    let good = dir.join("good.dng");
    std::fs::write(&good, valid_dng_bytes()).unwrap();
    for c in CRASHES {
        assert_valid_dng_opens(&good);
        let before = raw_helper::helper_pid().expect("warm helper");
        let path = fixture(c);
        if c.lazy_alloc && cfg!(target_os = "macos") {
            eprintln!(
                "{}: macOS has no address-space cap: {:?}",
                c.file,
                open_err(&path)
            );
            assert_valid_dng_opens(&good);
            continue;
        }
        if c.open_kills {
            assert!(
                matches!(open_err(&path), Some(Error::Damaged(_))),
                "{}: open",
                c.file
            );
        } else {
            // the preview is fine: only the develop dies
            assert!(open_err(&path).is_none(), "{}: open must succeed", c.file);
            assert_eq!(
                raw_helper::helper_pid(),
                Some(before),
                "{}: open must not kill",
                c.file
            );
            assert!(
                matches!(full_err(&path), Some(Error::Damaged(_))),
                "{}: full",
                c.file
            );
        }
        assert_ne!(
            raw_helper::helper_pid(),
            Some(before),
            "{}: the helper must have died",
            c.file
        );
        assert_valid_dng_opens(&good);
        assert_ne!(
            raw_helper::helper_pid(),
            Some(before),
            "{}: a fresh helper serves on",
            c.file
        );
    }
    unsafe { std::env::remove_var("LUCIDRA_RAW_TIMEOUT_MS") };
    raw_helper::shutdown();
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_crashing_library_thumbnail_leaves_the_viewers_helper_alone() {
    let _g = setup_helper();
    unsafe { std::env::set_var("LUCIDRA_RAW_TIMEOUT_MS", "1000") };
    let dir = temp_dir("crash-thumb");
    let good = dir.join("good.dng");
    std::fs::write(&good, valid_dng_bytes()).unwrap();
    assert_valid_dng_opens(&good);
    thumb::make(&good, &Ticket::new(), |_| {}).expect("thumb");
    let viewer = raw_helper::helper_pid().unwrap();
    let thumbs = raw_helper::thumb_helper_pid().unwrap();
    assert_ne!(viewer, thumbs, "two helpers");
    // (the entry-count bomb is a lazy allocation, which macOS cannot stop: the loop crashes there too)
    let bomb = fixture(&CRASHES[if cfg!(target_os = "macos") { 0 } else { 1 }]);
    assert!(matches!(
        thumb::make(&bomb, &Ticket::new(), |_| {}),
        Err(Error::Damaged(_))
    ));
    assert_ne!(
        raw_helper::thumb_helper_pid(),
        Some(thumbs),
        "the thumbnail helper died"
    );
    assert_eq!(
        raw_helper::helper_pid(),
        Some(viewer),
        "the viewer's helper is untouched"
    );
    unsafe { std::env::remove_var("LUCIDRA_RAW_TIMEOUT_MS") };
    raw_helper::shutdown();
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_rw2_with_borders_outside_the_sensor_is_refused_before_rawler_can_crash() {
    let _g = setup_helper();
    let dir = temp_dir("refused");
    let good = dir.join("good.dng");
    std::fs::write(&good, valid_dng_bytes()).unwrap();
    assert_valid_dng_opens(&good);
    let before = raw_helper::helper_pid().unwrap();
    let path = fixture(&REFUSED);
    assert!(matches!(open_err(&path), Some(Error::Damaged(_))));
    assert!(matches!(full_err(&path), Some(Error::Damaged(_))));
    // refused by Lucidra's own checks: no crash was needed to stop it
    assert_eq!(raw_helper::helper_pid(), Some(before));
    let mut steps = 0;
    media::open(&good, (1280, 800), &Ticket::new(), |s| {
        if matches!(s, Ok(Step::Screen(_))) {
            steps += 1;
        }
    });
    assert_eq!(steps, 1);
    raw_helper::shutdown();
    let _ = std::fs::remove_dir_all(&dir);
}
