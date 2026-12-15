// SPDX-License-Identifier: GPL-3.0-or-later
//! docs/specs/wallpaper.md AC-WP-2 and AC-WP-5: the copy is upright, sRGB, capped to the screen,
//! a q92 JPEG in the folder it was given, and the photo is untouched.
use super::super::testing::{self, LEFT, RIGHT, halves, jpeg_with_exif, mean};
use super::*;
use crate::colour::tests::p3;

fn scratch(tag: &str) -> std::path::PathBuf {
    let d = std::env::temp_dir().join(format!("lucidra-wp-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn read(path: &Path) -> Rgba {
    let bytes = std::fs::read(path).unwrap();
    super::super::thumb::decode_cached(&bytes).unwrap()
}

#[test]
fn ac_wp_2_the_cut_never_exceeds_the_photo_or_what_fill_can_show() {
    // a big photo, the screen smaller: it covers the screen exactly on its tighter side
    assert_eq!(cut(6000, 4000, (1920, 1080)), (1920, 1280));
    assert_eq!(cut(4000, 6000, (1920, 1080)), (1920, 2880));
    // a small photo is never enlarged
    assert_eq!(cut(800, 600, (1920, 1080)), (800, 600));
    assert_eq!(cut(1, 1, (0, 0)), (1, 1));
}

#[test]
fn ac_wp_2_the_copy_is_upright_capped_and_a_jpeg_in_the_given_folder() {
    let dir = scratch("copy");
    // 64 x 48 stored sideways (orientation 6: shown 48 x 64), left half red-ish, right half blue-ish
    let jpeg = jpeg_with_exif(
        &testing::jpeg_of(&halves(64, 48, false), 64, 48),
        &[],
        &[],
        &[],
        Some(6),
        None,
    );
    let photo = dir.join("photo.jpg");
    std::fs::write(&photo, &jpeg).unwrap();
    let before = std::fs::metadata(&photo).unwrap().modified().unwrap();
    let dest = dir.join("out").join("copy.jpg");

    // a 32 x 32 screen: shown 48 x 64 is cut to cover it, 32 x 43
    let size = write_copy(&photo, (32, 32), &dest).unwrap();
    assert_eq!(size, (32, 43));
    let bytes = std::fs::read(&dest).unwrap();
    assert_eq!(&bytes[..2], [0xff, 0xd8], "a JPEG");
    let px = read(&dest);
    assert_eq!((px.width, px.height), size);
    // upright: the stored left half is now the top half
    let top = mean(&px.pixels, px.width, (4, 2, 24, 12));
    let bottom = mean(&px.pixels, px.width, (4, 28, 24, 12));
    assert!(testing::near(top, LEFT, 24), "{top:?}");
    assert!(testing::near(bottom, RIGHT, 24), "{bottom:?}");
    // a q92 copy has no leftover orientation tag (it would turn twice)
    assert!(!bytes.windows(6).any(|w| w == b"Exif\0\0"));
    // the photo: same bytes, same time (AGENTS rule 6)
    assert_eq!(std::fs::read(&photo).unwrap(), jpeg);
    assert_eq!(
        std::fs::metadata(&photo).unwrap().modified().unwrap(),
        before
    );
    // no half-written file is left beside it
    assert!(!dest.with_extension("tmp").exists());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn ac_wp_2_a_small_photo_keeps_its_size() {
    let dir = scratch("small");
    let photo = dir.join("s.jpg");
    std::fs::write(&photo, testing::jpeg_of(&halves(40, 30, false), 40, 30)).unwrap();
    let size = write_copy(&photo, (1920, 1080), &dir.join("c.jpg")).unwrap();
    assert_eq!(size, (40, 30));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn ac_wp_2_a_p3_photo_is_converted_to_srgb_like_the_viewer_shows_it() {
    let dir = scratch("p3");
    let tagged = dir.join("p3.jpg");
    let plain = dir.join("plain.jpg");
    std::fs::write(
        &tagged,
        testing::encode_with_icc(
            &halves(32, 24, false),
            32,
            24,
            image::ImageFormat::Jpeg,
            &p3(),
        ),
    )
    .unwrap();
    std::fs::write(
        &plain,
        testing::encode_with_icc(
            &halves(32, 24, false),
            32,
            24,
            image::ImageFormat::Jpeg,
            &[],
        ),
    )
    .unwrap();
    write_copy(&tagged, (32, 24), &dir.join("a.jpg")).unwrap();
    write_copy(&plain, (32, 24), &dir.join("b.jpg")).unwrap();
    let (a, b) = (read(&dir.join("a.jpg")), read(&dir.join("b.jpg")));
    let (l, m) = (
        mean(&a.pixels, a.width, (2, 2, 12, 8)),
        mean(&b.pixels, b.width, (2, 2, 12, 8)),
    );
    // the same P3 numbers come out as a more saturated sRGB colour: red up, blue down
    assert!(l[0] >= m[0] && l[2] < m[2], "{l:?} vs {m:?}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn ac_wp_2_a_file_that_is_not_a_picture_makes_no_copy() {
    let dir = scratch("bad");
    let photo = dir.join("x.jpg");
    std::fs::write(&photo, b"not a picture").unwrap();
    let dest = dir.join("c.jpg");
    assert!(write_copy(&photo, (100, 100), &dest).is_err());
    assert!(!dest.exists());
    assert!(write_copy(&dir.join("gone.jpg"), (100, 100), &dest).is_err());
    let _ = std::fs::remove_dir_all(&dir);
}

/// Review 5: the cut keeps the detail. A zone plate reduced to 85 % (the case where an area average
/// aliases) matches the `image` crate's Lanczos3 of the same decoded picture (before the JPEG
/// encode, which would swamp the difference) and lands exactly on the target.
#[test]
fn review_wp_5_a_near_1_to_1_cut_keeps_the_detail_and_lands_on_the_target() {
    let plate = super::super::resample::tests::zone_plate(1000, 750);
    let bytes = testing::jpeg_of(&plate.pixels, 1000, 750);
    let src = decode::Source::new(bytes, super::super::Format::Jpeg);
    let header = decode::header(&src).unwrap();
    let want = cut(1000, 750, (850, 640));
    let (px, size) = shown(src, &header, want).unwrap();
    assert_eq!((size, (px.width, px.height)), (want, want));
    let again = decode::Source::new(
        testing::jpeg_of(&plate.pixels, 1000, 750),
        super::super::Format::Jpeg,
    );
    // (the same first step, the library's screen level: JPEG's DCT scaling is its own filter)
    let decoded = decode::screen(&again, &header, want).unwrap();
    let buf = image::RgbaImage::from_raw(decoded.width, decoded.height, decoded.pixels).unwrap();
    let lz = image::imageops::resize(&buf, want.0, want.1, image::imageops::FilterType::Lanczos3);
    let se: f64 = (px.pixels.chunks(4).zip(lz.pixels()))
        .flat_map(|(a, b)| (0..3).map(move |c| (f64::from(a[c]) - f64::from(b[c])).powi(2)))
        .sum();
    let psnr = 10.0 * (255.0f64 * 255.0 / (se / f64::from(want.0 * want.1 * 3))).log10();
    assert!(psnr > 40.0, "{psnr:.1} dB from Lanczos3");
}

/// Perf (docs/perf.md "Set as wallpaper"): a 24 MP JPEG cut for the room in `LUCIDRA_WP_ROOM`
/// (`3840x2160`): wall time and the process's peak RSS. One room per process (the peak is a
/// high-water mark): `LUCIDRA_WP_ROOM=1920x1080 cargo test -p lucidra-media --release perf_wp -- --ignored --nocapture`.
#[test]
#[ignore = "a measurement, not a check"]
fn perf_wp_24mp_copy() {
    let room = std::env::var("LUCIDRA_WP_ROOM").unwrap_or_else(|_| "3840x2160".into());
    let (w, h) = room.split_once('x').unwrap();
    let room: (u32, u32) = (w.parse().unwrap(), h.parse().unwrap());
    // (the fixture is made by the first run and kept: building it would be the peak otherwise)
    let dir = std::env::temp_dir().join("lucidra-wp-perf");
    std::fs::create_dir_all(&dir).unwrap();
    let photo = dir.join("big.jpg");
    if !photo.exists() {
        let px = halves(6000, 4000, false);
        std::fs::write(&photo, testing::jpeg_of(&px, 6000, 4000)).unwrap();
        println!("fixture made: run again");
        return;
    }
    let t = std::time::Instant::now();
    let size = write_copy(&photo, room, &dir.join("c.jpg")).unwrap();
    let ms = t.elapsed().as_millis();
    let rss = std::fs::read_to_string("/proc/self/status")
        .ok()
        .and_then(|s| s.lines().find(|l| l.starts_with("VmHWM")).map(String::from))
        .unwrap_or_default();
    println!("PERF wp 24MP -> {room:?} = {size:?}: {ms} ms, {rss}");
}
