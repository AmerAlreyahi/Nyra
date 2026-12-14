// SPDX-License-Identifier: GPL-3.0-or-later
//! Decode tests run where the OS decoder exists and SKIP visibly elsewhere; with
//! `LUCIDRA_REQUIRE_HEIC=1` (the macOS CI job) a missing decoder fails them (AC-HC-7).
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};

use super::*;
use crate::image::decode::{self, Error};
use crate::image::{Format, Step, pool::Ticket};

/// The forced hook is global: tests that decode a HEIC take turns.
static TURN: Mutex<()> = Mutex::new(());

fn turn() -> MutexGuard<'static, ()> {
    TURN.lock().unwrap_or_else(|e| e.into_inner())
}

fn fixture_path() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/quadrants.heic")
}

fn required() -> bool {
    std::env::var("LUCIDRA_REQUIRE_HEIC").is_ok_and(|v| v == "1")
}

/// The decoded fixture, or `None` (printed, visibly) where the OS has no decoder.
fn decoded() -> Option<crate::cover::Rgba> {
    let bytes = std::fs::read(fixture_path()).unwrap();
    match decode(&bytes, info(&bytes), 4096) {
        Ok(px) => Some(px),
        Err(Failure::Missing(m)) if !required() => {
            eprintln!(
                "SKIPPED: this OS has no HEIC decoder ({m:?}); set LUCIDRA_REQUIRE_HEIC=1 to fail"
            );
            None
        }
        Err(e) => panic!("HEIC decode failed: {e:?}"),
    }
}

fn at(px: &crate::cover::Rgba, x: u32, y: u32) -> [u8; 3] {
    let i = ((y * px.width + x) * 4) as usize;
    [px.pixels[i], px.pixels[i + 1], px.pixels[i + 2]]
}

#[test]
fn ac_hc_2_3_4_the_os_decodes_the_fixture_upright() {
    let _t = turn();
    let Some(px) = decoded() else { return };
    assert_eq!((px.width, px.height), (64, 48));
    assert_eq!(px.pixels.len(), 64 * 48 * 4);
    // the four quadrants, lossy but unmistakable: red, green / blue, white
    let (r, g, b, w) = (
        at(&px, 8, 6),
        at(&px, 56, 6),
        at(&px, 8, 42),
        at(&px, 56, 42),
    );
    assert!(r[0] > 180 && r[1] < 90 && r[2] < 90, "top-left {r:?}");
    assert!(g[1] > 150 && g[0] < 90 && g[2] < 90, "top-right {g:?}");
    assert!(b[2] > 180 && b[0] < 90 && b[1] < 90, "bottom-left {b:?}");
    assert!(w.iter().all(|&c| c > 200), "bottom-right {w:?}");
}

#[test]
fn ac_hc_1_the_viewer_pipeline_opens_it_with_header_exif_and_a_screen_level() {
    let _t = turn();
    if decoded().is_none() {
        return;
    }
    let ticket = Ticket::new();
    let mut steps = Vec::new();
    crate::image::open(&fixture_path(), (800, 600), &ticket, |s| steps.push(s));
    let header = steps.iter().find_map(|s| match s {
        Ok(Step::Header(h)) => Some(*h),
        _ => None,
    });
    let header = header.expect("a header");
    assert_eq!(
        (header.format, header.width, header.height),
        (Format::Heic, 64, 48)
    );
    let meta = steps.iter().find_map(|s| match s {
        Ok(Step::Meta(m)) => Some(m.clone()),
        _ => None,
    });
    let meta = meta.expect("the facts");
    assert_eq!(meta.camera.as_deref(), Some("Lucidra Fixture 1"));
    assert_eq!(meta.taken.as_deref(), Some("2024-05-06 07:08"));
    let (lat, lon) = meta.gps.expect("GPS");
    assert!(
        (lat - 48.8567).abs() < 0.01 && (lon - 2.3519).abs() < 0.01,
        "{lat} {lon}"
    );
    assert!(
        steps
            .iter()
            .any(|s| matches!(s, Ok(Step::Screen(px)) if (px.width, px.height) == (64, 48)))
    );
}

#[test]
fn ac_hc_5_a_missing_decoder_is_the_friendly_error_on_every_os() {
    let _t = turn();
    for missing in [Missing::Codec, Missing::Hevc] {
        force_missing(Some(missing));
        let ticket = Ticket::new();
        let mut steps = Vec::new();
        crate::image::open(&fixture_path(), (800, 600), &ticket, |s| steps.push(s));
        force_missing(None);
        // the header still comes (it needs no decoder); the pixels do not
        assert!(steps.iter().any(|s| matches!(s, Ok(Step::Header(_)))));
        assert!(
            steps
                .iter()
                .any(|s| matches!(s, Err(Error::NoDecoder(m)) if *m == missing)),
            "{steps:?}"
        );
        assert!(
            !steps
                .iter()
                .any(|s| matches!(s, Ok(Step::Screen(_) | Step::Full(_))))
        );
    }
}

#[test]
fn ac_hc_5_the_library_thumbnail_of_a_missing_decoder_is_an_error_not_a_panic() {
    let _t = turn();
    force_missing(Some(Missing::Codec));
    let r = crate::image::thumb::make(&fixture_path(), &Ticket::new(), |_| {});
    force_missing(None);
    assert!(matches!(r, Err(Error::NoDecoder(Missing::Codec))), "{r:?}");
}

#[test]
fn ac_hc_6_a_truncated_or_garbled_heic_is_damaged_never_a_crash() {
    let _t = turn();
    if decoded().is_none() {
        return;
    }
    let good = std::fs::read(fixture_path()).unwrap();
    let mut garbled = good.clone();
    let n = garbled.len();
    garbled[n / 2..n / 2 + 40].fill(0xA5);
    for bytes in [
        good[..good.len() / 2].to_vec(),
        good[..40].to_vec(),
        garbled,
    ] {
        let src = decode::Source::new(bytes, Format::Heic);
        // a bad container fails at the header, a bad bitstream at the pixels: both are errors
        // the card words as "damaged", and neither panics
        match decode::header(&src).and_then(|h| decode::full(&src, &h)) {
            Ok(_) => {}
            Err(Error::Damaged(_)) => {}
            Err(e) => panic!("{e:?}"),
        }
    }
}
