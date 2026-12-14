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

/// Prints (and, on CI, appends to the job summary) the open times of a 12 MP HEIC: header, the
/// screen level (what the first frame costs) and the full level. `LUCIDRA_HEIC_PERF_FILE` names
/// the file; on macOS one is made with `sips` when none is given. Not a pass/fail budget gate:
/// the numbers go to docs/perf.md.
#[test]
fn ac_hc_6_perf_of_a_12_megapixel_heic() {
    let _t = turn();
    let path = match std::env::var_os("LUCIDRA_HEIC_PERF_FILE") {
        Some(p) => PathBuf::from(p),
        None if cfg!(target_os = "macos") => make_with_sips(),
        None => return,
    };
    if decoded().is_none() {
        return;
    }
    let ms = |t: std::time::Instant| t.elapsed().as_secs_f64() * 1e3;
    let read = std::time::Instant::now();
    let src = decode::read(&path).unwrap();
    let read_ms = ms(read);
    let t = std::time::Instant::now();
    let header = decode::header(&src).unwrap();
    let header_ms = ms(t);
    let t = std::time::Instant::now();
    let screen = decode::screen(&src, &header, (2560, 1440)).unwrap();
    let screen_ms = ms(t);
    let t = std::time::Instant::now();
    let full = decode::full(&src, &header).unwrap();
    let full_ms = ms(t);
    let t = std::time::Instant::now();
    let thumb = thumbnail(&src.bytes, info(&src.bytes));
    let thumb_ms = ms(t);
    let line = format!(
        "HEIC {}x{} ({} KB): thumbnail {:?} {thumb_ms:.1} ms, read {read_ms:.1} ms, header {header_ms:.2} ms, screen level {}x{} {screen_ms:.0} ms, full level {}x{} {full_ms:.0} ms ({})",
        header.width,
        header.height,
        header.file_bytes / 1024,
        thumb.map(|t| (t.width, t.height)),
        screen.width,
        screen.height,
        full.width,
        full.height,
        std::env::consts::OS,
    );
    eprintln!("{line}");
    if let Some(summary) = std::env::var_os("GITHUB_STEP_SUMMARY") {
        use std::io::Write;
        if let Ok(mut f) = std::fs::OpenOptions::new().append(true).open(summary) {
            let _ = writeln!(f, "{line}");
        }
    }
}

/// macOS: a 4032 × 3024 noisy gradient, written as PNG and converted by `sips`.
fn make_with_sips() -> PathBuf {
    let dir = std::env::temp_dir().join(format!("lucidra-heic-perf-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let (w, h) = (4032u32, 3024u32);
    let mut seed = 1u32;
    let img = image::RgbImage::from_fn(w, h, |x, y| {
        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
        let n = (seed >> 28) as i32 - 8;
        let c = |v: u32, m: u32| ((v * 255 / m) as i32 + n).clamp(0, 255) as u8;
        image::Rgb([c(x, w), c(y, h), c(x + y, w + h)])
    });
    let png = dir.join("big.png");
    img.save(&png).unwrap();
    let out = dir.join("big.heic");
    let ok = std::process::Command::new("sips")
        .args(["-s", "format", "heic"])
        .arg(&png)
        .arg("--out")
        .arg(&out)
        .status()
        .unwrap();
    assert!(ok.success(), "sips failed");
    out
}

fn decoded_file(name: &str) -> Option<crate::cover::Rgba> {
    let path = fixture_path().with_file_name(name);
    let bytes = std::fs::read(path).unwrap();
    match decode(&bytes, info(&bytes), 4096) {
        Ok(px) => Some(px),
        Err(Failure::Missing(_)) if !required() => {
            eprintln!("SKIPPED: no HEIC decoder for {name}");
            None
        }
        Err(e) => panic!("{name}: {e:?}"),
    }
}

/// `irot` 1 turns the picture a quarter counter-clockwise: red (top-left) lands bottom-left,
/// green top-left, blue bottom-right, white top-right, and the shown size is 48 × 64.
#[test]
fn ac_hc_1_irot_1_is_shown_a_quarter_turn_counter_clockwise() {
    let _t = turn();
    let Some(px) = decoded_file("quadrants-irot1.heic") else {
        return;
    };
    assert_eq!((px.width, px.height), (48, 64));
    let (tl, tr, bl, br) = (
        at(&px, 6, 8),
        at(&px, 42, 8),
        at(&px, 6, 56),
        at(&px, 42, 56),
    );
    assert!(
        tl[1] > 150 && tl[0] < 90,
        "top-left should be green: {tl:?}"
    );
    assert!(
        tr.iter().all(|&c| c > 200),
        "top-right should be white: {tr:?}"
    );
    assert!(
        bl[0] > 180 && bl[1] < 90,
        "bottom-left should be red: {bl:?}"
    );
    assert!(
        br[2] > 180 && br[0] < 90,
        "bottom-right should be blue: {br:?}"
    );
}

#[test]
fn ac_hc_1_irot_2_is_shown_upside_down() {
    let _t = turn();
    let Some(px) = decoded_file("quadrants-irot2.heic") else {
        return;
    };
    assert_eq!((px.width, px.height), (64, 48));
    let (tl, tr, bl, br) = (
        at(&px, 8, 6),
        at(&px, 56, 6),
        at(&px, 8, 42),
        at(&px, 56, 42),
    );
    assert!(
        tl.iter().all(|&c| c > 200),
        "top-left should be white: {tl:?}"
    );
    assert!(
        tr[2] > 180 && tr[0] < 90,
        "top-right should be blue: {tr:?}"
    );
    assert!(
        bl[1] > 150 && bl[0] < 90,
        "bottom-left should be green: {bl:?}"
    );
    assert!(
        br[0] > 180 && br[1] < 90,
        "bottom-right should be red: {br:?}"
    );
}

#[test]
fn ac_hc_1_the_header_of_a_turned_fixture_matches_what_decodes() {
    for (name, shown) in [
        ("quadrants-irot1.heic", (48, 64)),
        ("quadrants-irot2.heic", (64, 48)),
    ] {
        let bytes = std::fs::read(fixture_path().with_file_name(name)).unwrap();
        let i = info(&bytes).expect("a readable container");
        assert_eq!((i.width, i.height), shown, "{name}");
    }
}

fn thmb_fixture() -> (Vec<u8>, Option<Info>) {
    let bytes = std::fs::read(fixture_path().with_file_name("quadrants-thmb.heic")).unwrap();
    let i = info(&bytes);
    (bytes, i)
}

#[test]
fn ac_hc_1_the_embedded_thumbnail_is_the_first_frame_and_has_the_right_colours() {
    let _t = turn();
    if decoded().is_none() {
        return;
    }
    let (bytes, i) = thmb_fixture();
    let Some(px) = thumbnail(&bytes, i) else {
        // an OS whose decoder gives no thumbnail (ImageIO may decode the image instead): the
        // full decode still follows, so this is not a failure there
        assert!(
            required() && !cfg!(target_os = "linux"),
            "no thumbnail on Linux"
        );
        return;
    };
    assert_eq!((px.width, px.height), (32, 24));
    let (r, g, b, w) = (
        at(&px, 4, 3),
        at(&px, 28, 3),
        at(&px, 4, 20),
        at(&px, 28, 20),
    );
    assert!(r[0] > 180 && r[1] < 90, "{r:?}");
    assert!(g[1] > 150 && g[0] < 90, "{g:?}");
    assert!(b[2] > 180 && b[0] < 90, "{b:?}");
    assert!(w.iter().all(|&c| c > 200), "{w:?}");
}

#[test]
fn ac_hc_1_no_thumbnail_item_means_no_thumbnail() {
    let _t = turn();
    let plain = std::fs::read(fixture_path()).unwrap();
    assert!(thumbnail(&plain, info(&plain)).is_none());
}

fn source_of(name: &str) -> decode::Source {
    let bytes = std::fs::read(fixture_path().with_file_name(name)).unwrap();
    decode::Source::new(bytes, Format::Heic)
}

/// `decode::preview` is the HEIF `thmb` item: without the HEIC arm it looks for an EXIF thumbnail
/// (a HEIC has none) and gives nothing, so this fails.
#[test]
fn ac_hc_1_the_viewers_preview_step_is_the_thmb_item() {
    let _t = turn();
    if decoded().is_none() {
        return;
    }
    let src = source_of("quadrants-thmb.heic");
    let header = decode::header(&src).unwrap();
    let px = decode::preview(&src, &header).expect("the thmb item as the preview");
    assert_eq!((px.width, px.height), (32, 24));
    // and the pipeline sends it before the screen level
    let mut order = Vec::new();
    crate::image::open(
        &fixture_path().with_file_name("quadrants-thmb.heic"),
        (800, 600),
        &Ticket::new(),
        |s| match s {
            Ok(Step::Preview(p)) => order.push(("preview", p.width)),
            Ok(Step::Screen(p)) => order.push(("screen", p.width)),
            _ => {}
        },
    );
    assert_eq!(order, [("preview", 32), ("screen", 128)]);
}

/// A thumbnail turned like the image is shown upright; one turned unlike it is never used.
#[test]
fn ac_hc_1_a_thumbnail_follows_the_images_turn_and_a_mismatched_one_is_refused() {
    let _t = turn();
    if decoded().is_none() {
        return;
    }
    let both = source_of("quadrants-thmb-irot-both.heic");
    let h = decode::header(&both).unwrap();
    let px = decode::preview(&both, &h).expect("a thumbnail turned like the image");
    assert_eq!((px.width, px.height), (24, 32));
    let (tl, tr) = (at(&px, 4, 4), at(&px, 20, 4));
    assert!(tl[1] > 150 && tl[0] < 90, "top-left is green: {tl:?}");
    assert!(tr.iter().all(|&c| c > 200), "top-right is white: {tr:?}");
    let main = source_of("quadrants-thmb-irot-main.heic");
    let h = decode::header(&main).unwrap();
    assert!(decode::preview(&main, &h).is_none());
}

/// The library tile of a HEIC whose thumbnail covers it is that thumbnail: no embedded-preview
/// step and no full decode. Without the branch in `thumb::make` the preview callback fires.
#[test]
fn ac_hc_1_a_thumbnail_that_covers_the_tile_is_the_tile() {
    let _t = turn();
    if decoded().is_none() {
        return;
    }
    let path = fixture_path().with_file_name("quadrants-thmb-320.heic");
    let mut previews = 0;
    let tile = crate::image::thumb::make(&path, &Ticket::new(), |_| previews += 1).unwrap();
    assert_eq!(
        previews, 0,
        "the tile came from the thumbnail, not a decode with a preview"
    );
    assert_eq!((tile.width, tile.height), (320, 240));
    let (r, g) = (at(&tile, 40, 30), at(&tile, 280, 30));
    assert!(r[0] > 180 && r[1] < 90, "{r:?}");
    assert!(g[1] > 150 && g[0] < 90, "{g:?}");
    // a thumbnail too small for the tile (32 px) is shown as a preview while the image decodes
    let small = fixture_path().with_file_name("quadrants-thmb.heic");
    let mut previews = 0;
    let _ = crate::image::thumb::make(&small, &Ticket::new(), |_| previews += 1).unwrap();
    assert_eq!(previews, 1);
}

#[test]
fn ac_hc_5_a_forced_missing_decoder_gives_no_thumbnail_and_no_error() {
    let _t = turn();
    let (bytes, i) = thmb_fixture();
    force_missing(Some(Missing::Codec));
    let r = thumbnail(&bytes, i);
    force_missing(None);
    assert!(r.is_none());
}

/// 12 MP first-frame numbers: the thumbnail against the screen level (`docs/perf.md`).
#[test]
fn ac_hc_6_thumbnail_time_against_the_screen_level() {
    let _t = turn();
    let Some(path) = std::env::var_os("LUCIDRA_HEIC_PERF_THMB_FILE").map(PathBuf::from) else {
        return;
    };
    if decoded().is_none() {
        return;
    }
    let bytes = std::fs::read(path).unwrap();
    let i = info(&bytes);
    let t = std::time::Instant::now();
    let px = thumbnail(&bytes, i);
    let thumb_ms = t.elapsed().as_secs_f64() * 1e3;
    let t = std::time::Instant::now();
    let _ = decode(&bytes, i, 2560).unwrap();
    let screen_ms = t.elapsed().as_secs_f64() * 1e3;
    eprintln!(
        "HEIC thumbnail {:?} in {thumb_ms:.1} ms; screen level {screen_ms:.0} ms",
        px.map(|p| (p.width, p.height))
    );
}

#[cfg(target_os = "linux")]
mod linux_limits {
    use super::*;

    /// Item 9: libheif's pixel limit is ours after `open` (a libheif without the call skips), and a
    /// decode whose size is not the handle's is refused.
    #[test]
    fn ac_hc_6_libheifs_pixel_limit_is_set_to_the_byte_cap() {
        let _t = turn();
        let bytes = std::fs::read(fixture_path()).unwrap();
        let Some(limit) = super::super::linux::pixel_limit_after_open(&bytes) else {
            eprintln!(
                "SKIPPED: this libheif has no heif_context_get_security_limits (before 1.19)"
            );
            return;
        };
        assert_eq!(limit, crate::image::decode::MAX_ALLOC / 4);
    }

    #[test]
    fn ac_hc_6_a_decode_that_is_not_the_size_the_handle_gave_is_refused() {
        use super::super::linux::agree;
        assert_eq!(agree((64, 48), (64, 48)), Ok(()));
        assert_eq!(agree((64, 48), (48, 64)), Err(Failure::TooLarge));
        assert_eq!(agree((64, 48), (30_000, 30_000)), Err(Failure::TooLarge));
    }
}

/// ADR 0021 §5 (AC-CM-1 for HEIC): a Display P3 HEIC is shown as sRGB. The fixture is two flat P3
/// colours with the profile embedded; the expected pixels are the same two colours put through
/// `colour::to_srgb` with that profile. Where the OS decoder converts itself (macOS) the same
/// numbers come out; without the conversion on Linux/Windows the pixels stay P3 and this fails.
#[test]
fn ac_cm_5_a_display_p3_heic_is_converted_to_srgb() {
    let _t = turn();
    if decoded().is_none() {
        return;
    }
    let path = fixture_path().with_file_name("quadrants-p3.heic");
    let src = decode::read(&path).unwrap();
    let header = decode::header(&src).unwrap();
    let shown = decode::full(&src, &header).unwrap();
    let profile = std::fs::read(fixture_path().with_file_name("display-p3.icc")).unwrap();
    let want = |rgb: [u8; 3]| {
        let mut px = crate::cover::Rgba {
            width: 1,
            height: 1,
            pixels: vec![rgb[0], rgb[1], rgb[2], 255],
        };
        assert!(crate::colour::to_srgb(&mut px, &profile));
        [px.pixels[0], px.pixels[1], px.pixels[2]]
    };
    let (left, right) = (at(&shown, 8, 24), at(&shown, 56, 24));
    for (got, p3) in [(left, [200, 60, 60]), (right, [60, 160, 90])] {
        let srgb = want(p3);
        assert!(
            got.iter().zip(srgb).all(|(a, b)| a.abs_diff(b) <= 8),
            "got {got:?}, sRGB of the P3 colour {p3:?} is {srgb:?}"
        );
        // the conversion moves these colours past the codec's own noise
        assert!(
            p3.iter().zip(srgb).any(|(a, b)| a.abs_diff(b) > 15),
            "{p3:?} vs {srgb:?}"
        );
    }
}
