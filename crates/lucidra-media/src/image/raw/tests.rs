// SPDX-License-Identifier: GPL-3.0-or-later
//! Tests of the RAW decode (docs/specs/raw-photos.md).
use std::path::PathBuf;

use super::*;
use crate::image::testing::{ExifEntry as E, dng, mean, near, quarters, solid_jpeg};
use crate::image::{self as media, Step, Ticket};

fn temp_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "lucidra-raw-{tag}-{}-{:?}",
        std::process::id(),
        std::thread::current().id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// A 128×96 synthetic Bayer DNG (green sensor) with an 800×600 embedded JPEG preview (red/blue
/// quarters) so tests can tell preview pixels apart from full-develop pixels.
fn dng_with_preview(orientation: Option<u16>) -> Vec<u8> {
    let prev_px = quarters(800, 600);
    let prev_jpeg = crate::image::testing::encode(&prev_px, 800, 600, image::ImageFormat::Jpeg);
    dng(
        128,
        96,
        |_, _| [10_000, 55_000, 10_000],
        Some((800, 600, &prev_jpeg)),
        orientation,
        &[E::Ascii(0x010F, "Nikon"), E::Ascii(0x0110, "Nikon Z8")],
        &[
            E::Ascii(0x9003, "2026:12:12 10:15:00"),
            E::Rational(0x829D, &[(28, 10)]),
            E::Rational(0x829A, &[(1, 500)]),
            E::Short(0x8827, 400),
            E::Rational(0x920A, &[(50, 1)]),
            E::Ascii(0xA434, "NIKKOR Z 50mm f/1.8 S"),
        ],
        &[
            E::Ascii(0x0001, "N"),
            E::Rational(0x0002, &[(31, 1), (57, 1), (14, 1)]),
            E::Ascii(0x0003, "E"),
            E::Rational(0x0004, &[(35, 1), (54, 1), (38, 1)]),
        ],
    )
}

#[test]
fn ac_raw_1_opens_embedded_preview_with_exif_orientation() {
    let dir = temp_dir("ac1");
    let path = dir.join("DSC_0192.dng");
    // Orientation 6 = 90° clockwise: 128×96 stored becomes 96×128 shown, 800×600 preview
    // becomes 600×800 shown, and stored top-left (red) moves to top-right.
    std::fs::write(&path, dng_with_preview(Some(6))).unwrap();
    let mut hdr = None;
    let mut screen = None;
    let mut full = None;
    media::open(&path, (1920, 1080), &Ticket::new(), |step| match step {
        Ok(Step::Header(h)) => hdr = Some(h),
        Ok(Step::Screen(px)) => screen = Some(px),
        Ok(Step::Full(px)) => full = Some(px),
        Ok(_) => {}
        Err(e) => panic!("unexpected error: {e}"),
    });
    let h = hdr.expect("header");
    assert_eq!(h.format, Format::Raw);
    assert_eq!((h.width, h.height), (96, 128), "oriented full sensor size");
    assert_eq!(h.orientation.tag(), 6);
    let px = screen.expect("embedded preview delivered as Screen");
    assert!(full.is_none(), "full develop must not run on open");
    assert_eq!((px.width, px.height), (600, 800), "oriented preview size");
    // Stored top-left was red; rotated 90° CW it is now top-right.
    let top_right = mean(&px.pixels, px.width, (px.width - 40, 10, 30, 30));
    assert!(
        near(top_right, [255, 0, 0], 25),
        "expected red at top-right after orientation 6, got {top_right:?}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn ac_raw_2_full_develop_replaces_preview_with_sensor_pixels() {
    let dir = temp_dir("ac2");
    let path = dir.join("shot.dng");
    std::fs::write(&path, dng_with_preview(Some(1))).unwrap();
    let src = decode::read(&path).unwrap();
    let h = decode::header(&src).unwrap();
    let developed = decode::full(&src, &h).unwrap();
    assert_eq!((developed.width, developed.height), (128, 96));
    // The sensor was filled with green-dominant Bayer values (distinct from the red/green/blue
    // preview quarters).
    let centre = mean(&developed.pixels, developed.width, (48, 36, 32, 24));
    assert!(
        centre[1] > centre[0] && centre[1] > centre[2],
        "expected green-dominant developed sensor, got {centre:?}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn ac_raw_3_no_preview_and_tiny_preview_develop_directly() {
    let dir = temp_dir("ac3");
    // Case 1: no embedded preview at all
    let no_prev = dir.join("no_preview.dng");
    let bytes = dng(
        64,
        48,
        |_, _| [10_000, 50_000, 10_000],
        None,
        Some(1),
        &[],
        &[],
        &[],
    );
    std::fs::write(&no_prev, &bytes).unwrap();
    let mut stages = Vec::new();
    media::open(&no_prev, (1920, 1080), &Ticket::new(), |step| match step {
        Ok(Step::Header(_)) => stages.push("header"),
        Ok(Step::Meta(_)) => stages.push("meta"),
        Ok(Step::Screen(_)) => stages.push("screen"),
        Ok(Step::Full(px)) => {
            assert_eq!((px.width, px.height), (64, 48));
            stages.push("full");
        }
        Ok(Step::Preview(_)) => stages.push("preview"),
        Ok(Step::Animated(_, _)) => stages.push("animated"),
        Err(e) => panic!("unexpected error: {e}"),
    });
    assert_eq!(stages, ["header", "meta", "full"]);

    // Case 2: tiny preview (< 640 px) -> ignored, develops directly
    let tiny_jpeg = solid_jpeg(160, 120, [255, 0, 0]);
    let tiny_prev = dir.join("tiny_preview.dng");
    let bytes = dng(
        64,
        48,
        |_, _| [10_000, 50_000, 10_000],
        Some((160, 120, &tiny_jpeg)),
        Some(1),
        &[],
        &[],
        &[],
    );
    std::fs::write(&tiny_prev, &bytes).unwrap();
    let src = decode::read(&tiny_prev).unwrap();
    let h = decode::header(&src).unwrap();
    assert!(
        decode::raw_preview(&src, &h, (1920, 1080))
            .unwrap()
            .is_none(),
        "preview < 640 px must be skipped"
    );
    let mut got_full = false;
    media::open(&tiny_prev, (1920, 1080), &Ticket::new(), |step| {
        if let Ok(Step::Full(_)) = step {
            got_full = true;
        }
    });
    assert!(got_full, "tiny preview falls back to direct full develop");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn ac_raw_4_damaged_truncated_and_empty_raw_files_never_panic() {
    let dir = temp_dir("ac4");
    // Empty file -> Error::Empty
    let empty = dir.join("empty.dng");
    std::fs::write(&empty, b"").unwrap();
    assert_eq!(decode::read(&empty).err(), Some(Error::Empty));

    // Corrupt junk -> Error::Damaged
    let junk = dir.join("junk.nef");
    std::fs::write(&junk, b"II*\0not a valid raw file at all").unwrap();
    let src = decode::read(&junk).unwrap();
    assert!(matches!(decode::header(&src), Err(Error::Damaged(_))));

    // Dimension bomb refused before allocating
    assert!(too_large(12_000, 12_000));
    assert!(!too_large(6_000, 4_000));

    // Truncation corpus over both a preview-bearing DNG and a no-preview DNG
    let fixtures = [
        dng_with_preview(Some(1)),
        dng(
            64,
            48,
            |_, _| [30_000, 30_000, 30_000],
            None,
            Some(1),
            &[],
            &[],
            &[],
        ),
    ];
    for bytes in &fixtures {
        let len = bytes.len();
        // Sample ~32 truncation offsets across header, IFDs, strips, and tail
        let mut cuts: Vec<usize> = vec![1, 2, 4, 8, 12, 16, 32, 64, 128, 256, 512];
        for i in 1..=20 {
            cuts.push(len * i / 21);
        }
        cuts.push(len - 1);
        cuts.retain(|&c| c < len);
        cuts.sort_unstable();
        cuts.dedup();
        for cut in cuts {
            let src = Source::new(bytes[..cut].to_vec(), Format::Raw);
            let _ = Meta::of(&src);
            if let Ok(h) = decode::header(&src) {
                let _ = decode::raw_preview(&src, &h, (1280, 800));
                let _ = decode::full(&src, &h);
            }
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn ac_raw_5_browse_natural_order_and_neighbour_previews_only() {
    let dir = temp_dir("ac5");
    // Natural order mixing RAWs and standard images
    for name in [
        "IMG_10.dng",
        "IMG_2.CR3",
        "IMG_1.jpg",
        "IMG_3.NEF",
        "notes.txt",
    ] {
        std::fs::write(dir.join(name), b"x").unwrap();
    }
    let sibs = crate::image::folder::siblings(&dir.join("IMG_2.CR3")).unwrap();
    let names: Vec<_> = sibs
        .files
        .iter()
        .map(|p| p.file_name().unwrap().to_string_lossy().into_owned())
        .collect();
    assert_eq!(names, ["IMG_1.jpg", "IMG_2.CR3", "IMG_3.NEF", "IMG_10.dng"]);
    assert_eq!(sibs.index, 1);

    // Neighbour open (allow_raw_develop = false) on a preview-less RAW never runs full develop
    let no_prev = dir.join("neighbour_no_prev.dng");
    let bytes = dng(
        64,
        48,
        |_, _| [10_000, 50_000, 10_000],
        None,
        Some(1),
        &[],
        &[],
        &[],
    );
    std::fs::write(&no_prev, &bytes).unwrap();
    let mut got_header = false;
    let mut got_pixels = false;
    media::open_with(
        &no_prev,
        (1280, 800),
        false,
        &Ticket::new(),
        |step| match step {
            Ok(Step::Header(_)) => got_header = true,
            Ok(Step::Screen(_) | Step::Full(_)) => got_pixels = true,
            Ok(_) => {}
            Err(e) => panic!("unexpected error: {e}"),
        },
    );
    assert!(got_header, "header still read for neighbour");
    assert!(!got_pixels, "neighbour must never full-develop");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn ac_raw_6_exif_metadata_reads_camera_lens_exposure_iso_date_gps() {
    let src = Source::new(dng_with_preview(Some(1)), Format::Raw);
    let m = Meta::of(&src);
    assert_eq!(m.taken.as_deref(), Some("2026-12-12 10:15"));
    assert_eq!(m.camera.as_deref(), Some("Nikon Z8"));
    assert_eq!(m.lens.as_deref(), Some("NIKKOR Z 50mm f/1.8 S"));
    assert_eq!(
        m.exposure_line().as_deref(),
        Some("f/2.8 · 1/500 s · ISO 400")
    );
    assert_eq!(m.focal_line().as_deref(), Some("50 mm"));
    assert_eq!(m.gps_line().as_deref(), Some("31.9539, 35.9106"));
}

#[test]
fn review_1_develop_cost_serialises_24mp_develops() {
    // Two concurrent 24 MP develops must exceed DECODE_BUDGET so budget::MEMORY serialises them.
    let one = develop_cost(6_000, 4_000);
    assert!(
        one * 2 > budget::DECODE_BUDGET as u64,
        "24 MP cost {one} must serialise two concurrent develops"
    );
    assert!(!too_large(6_000, 4_000));
    assert!(too_large(12_000, 12_000));
}

/// Patches the inline u32 value of the first IFD entry with `tag` and current value `from`
/// inside a little-endian TIFF/DNG buffer.
fn patch_ifd_long(buf: &mut [u8], tag: u16, from: u32, to: u32) {
    let mut needle = [0u8; 12];
    needle[0..2].copy_from_slice(&tag.to_le_bytes());
    needle[2..4].copy_from_slice(&4u16.to_le_bytes()); // LONG
    needle[4..8].copy_from_slice(&1u32.to_le_bytes()); // count = 1
    needle[8..12].copy_from_slice(&from.to_le_bytes());
    let pos = buf
        .windows(12)
        .position(|w| w == needle)
        .expect("IFD LONG entry");
    buf[pos + 8..pos + 12].copy_from_slice(&to.to_le_bytes());
}

#[test]
fn review_2_crop_area_bomb_is_refused_before_allocating() {
    // A hostile DNG whose uncropped sensor claims 20_000 × 20_000 while DefaultCropSize is
    // 32 × 24 (header reports 32 × 24, bypassing a header-only check).
    let mut bytes = dng(
        64,
        48,
        |_, _| [30_000, 30_000, 30_000],
        None,
        Some(1),
        &[E::Longs(0xC620, &[32, 24])], // DefaultCropSize on root/raw
        &[],
        &[],
    );
    patch_ifd_long(&mut bytes, 0x0100, 64, 20_000);
    patch_ifd_long(&mut bytes, 0x0101, 48, 20_000);
    let src = Source::new(bytes, Format::Raw);
    let h = decode::header(&src).expect("header parses");
    let t = std::time::Instant::now();
    assert_eq!(
        decode::full(&src, &h).err(),
        Some(Error::TooLarge),
        "uncropped 20000×20000 sensor must be refused before allocating"
    );
    assert!(t.elapsed() < std::time::Duration::from_millis(200));
}

#[test]
fn review_3_oversized_embedded_preview_is_refused_before_decoding() {
    // A hostile DNG whose embedded preview SubIFD claims 18_000 × 12_000.
    let mut bytes = dng_with_preview(Some(1));
    patch_ifd_long(&mut bytes, 0x0100, 800, 18_000);
    patch_ifd_long(&mut bytes, 0x0101, 600, 12_000);
    let src = Source::new(bytes, Format::Raw);
    let h = decode::header(&src).expect("header parses");
    let t = std::time::Instant::now();
    assert_eq!(
        decode::raw_preview(&src, &h, (1280, 800)).err(),
        Some(Error::TooLarge),
        "18000×12000 preview bomb must be refused before decoding"
    );
    assert!(t.elapsed() < std::time::Duration::from_millis(200));
}

#[test]
fn review_minor_exif_camera_and_lens_are_capped_and_nul_stripped() {
    let long_model = "A".repeat(500);
    let long_lens = format!("NIKKOR\0Z\0{}", "X".repeat(500));
    let bytes = dng(
        64,
        48,
        |_, _| [30_000, 30_000, 30_000],
        None,
        Some(1),
        &[E::Ascii(0x0110, &long_model)],
        &[E::Ascii(0xA434, &long_lens)],
        &[],
    );
    let m = Meta::of(&Source::new(bytes, Format::Raw));
    let cam = m.camera.expect("camera");
    assert!(cam.chars().count() <= meta::MAX_EXIF_TEXT);
    assert!(!cam.contains('\0'));
    let lens = m.lens.expect("lens");
    assert!(lens.chars().count() <= meta::MAX_EXIF_TEXT);
    assert!(!lens.contains('\0'));
}

#[test]
fn rereview_high_45mp_and_61mp_use_half_size_develop_and_stay_in_budget() {
    // 24 MP (6000×4000) stays on full PPG develop
    assert!(!use_half_develop(6_000, 4_000));
    assert!(!too_large(6_000, 4_000));
    // 45 MP (Canon R5 / Nikon Z8: 8192×5464) and 61 MP (Sony A7R V: 9504×6336) use half-size
    // superpixel develop and are NOT refused as TooLarge.
    for (label, w, h) in [
        ("45 MP (Canon R5 / Nikon Z8)", 8_192, 5_464),
        ("61 MP (Sony A7R V)", 9_504, 6_336),
        ("100 MP (Fuji GFX)", 11_648, 8_736),
    ] {
        assert!(use_half_develop(w, h), "{label} must use half-size develop");
        assert!(!too_large(w, h), "{label} must not be refused as TooLarge");
        assert!(
            develop_cost(w, h) <= budget::DECODE_BUDGET as u64,
            "{label} cost must fit in DECODE_BUDGET"
        );
    }
    // 144 MP+ bomb is still refused
    assert!(too_large(12_000, 12_000));

    // Exercise superpixel_bayer_half end-to-end on a real synthetic Bayer DNG
    let bytes = dng(
        128,
        96,
        |_, _| [10_000, 55_000, 10_000],
        None,
        Some(1),
        &[],
        &[],
        &[],
    );
    let src = Source::new(bytes, Format::Raw);
    let (raw_src, dec) = open_decoder(&src).unwrap();
    let mut raw = dec
        .raw_image(&raw_src, &RawDecodeParams::default(), false)
        .unwrap();
    assert!(superpixel_bayer_half(&mut raw), "Bayer superpixel succeeds");
    assert_eq!((raw.width, raw.height, raw.cpp), (64, 48, 3));
    let dev = RawDevelop::new_with(&[
        ProcessingStep::WhiteBalance,
        ProcessingStep::Calibrate,
        ProcessingStep::CropDefault,
        ProcessingStep::SRgb,
    ]);
    let rgba = intermediate_to_rgba(dev.develop_intermediate(&raw).unwrap());
    assert_eq!((rgba.width, rgba.height), (64, 48));
    let centre = mean(&rgba.pixels, rgba.width, (20, 16, 24, 16));
    assert!(
        centre[1] > centre[0] && centre[1] > centre[2],
        "expected green-dominant half-developed sensor, got {centre:?}"
    );
}

#[test]
fn rereview_med_dng_crop_matches_rawler_origin_plus_size_or_active_area() {
    // DefaultCropSize on root IFD (or without DefaultCropOrigin on raw IFD): rawler does NOT
    // apply it, so header must report full sensor size 64×48 (not 32×24).
    let bytes = dng(
        64,
        48,
        |_, _| [30_000, 30_000, 30_000],
        None,
        Some(1),
        &[E::Longs(0xC620, &[32, 24])],
        &[],
        &[],
    );
    let src = Source::new(bytes, Format::Raw);
    let h = decode::header(&src).unwrap();
    let dev = decode::full(&src, &h).unwrap();
    assert_eq!(
        (h.width, h.height),
        (dev.width, dev.height),
        "header dimensions must match developed dimensions"
    );
}

/// Round 3, finding 14: a DNG crop is `DefaultCropOrigin` + `DefaultCropSize` on the raw IFD, or
/// else the `ActiveArea`; the header reports it and the develop produces exactly that size.
#[test]
fn round3_14_dng_crop_origin_and_size_and_active_area_set_the_shown_size() {
    use crate::image::testing::{PatchValue, patch_entry};
    let shorts = |v: &[u16]| v.iter().flat_map(|x| x.to_le_bytes()).collect::<Vec<u8>>();
    let base = || {
        dng(
            64,
            48,
            |_, _| [30_000, 30_000, 30_000],
            None,
            Some(1),
            &[],
            &[],
            &[],
        )
    };
    let sizes = |bytes: Vec<u8>| {
        let src = Source::new(bytes, Format::Raw);
        let h = decode::header(&src).unwrap();
        let dev = decode::full(&src, &h).unwrap();
        ((h.width, h.height), (dev.width, dev.height))
    };
    let inline = |a: u16, c: u16| {
        PatchValue::Inline(
            [a.to_le_bytes(), c.to_le_bytes()]
                .concat()
                .try_into()
                .unwrap(),
        )
    };

    // DefaultCropOrigin (0xC61F) + DefaultCropSize (0xC620), SHORT x2 (inline)
    let mut b = base();
    patch_entry(&mut b, (0xC61A, 4), (0xC61F, 3, 2), inline(8, 4), 0);
    patch_entry(&mut b, (0xC61D, 4), (0xC620, 3, 2), inline(32, 24), 0);
    assert_eq!(sizes(b), ((32, 24), (32, 24)), "origin + size");

    // ActiveArea (0xC68D) [top, left, bottom, right] = [4, 8, 36, 40]: 32 x 32
    let mut b = base();
    let area = shorts(&[4, 8, 36, 40]);
    patch_entry(
        &mut b,
        (0xC61A, 4),
        (0xC68D, 3, 4),
        PatchValue::Data(&area),
        0,
    );
    assert_eq!(sizes(b), ((32, 32), (32, 32)), "active area");
}

/// Round 3, finding 14: even a preview-only open caps `rawler`'s global rayon pool first (named
/// `lucidra-raw-N`, at most 4 threads), before any JXL/rayon preview work can build the default
/// one. The pool is process-global, so the check runs in a fresh child process.
#[test]
fn round3_14_cap_rayon_pool_runs_before_the_first_preview() {
    if std::env::var_os("LUCIDRA_RAYON_CHILD").is_some() {
        let src = Source::new(dng_with_preview(Some(1)), Format::Raw);
        let h = header(&src).unwrap();
        assert!(preview(&src, &h, (1280, 800)).unwrap().is_some());
        let names = rayon::broadcast(|_| std::thread::current().name().map(str::to_owned));
        assert!(names.len() <= 4, "{} threads", names.len());
        assert!(
            names
                .iter()
                .all(|n| n.as_deref().is_some_and(|n| n.starts_with("lucidra-raw-"))),
            "{names:?}"
        );
        return;
    }
    let out = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "--test-threads=1"])
        .arg("image::raw::tests::round3_14_cap_rayon_pool_runs_before_the_first_preview")
        .env("LUCIDRA_RAYON_CHILD", "1")
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stdout)
    );
}

#[test]
fn brk_08_preview_jpeg_sof_mismatch_refused_before_decoding() {
    // A hostile DNG whose preview SubIFD claims 800×600 while the embedded JPEG SOF header
    // claims 12000×12000 (1.15 GB at 8 B/px > MAX_PREVIEW_BYTES).
    let mut prev_jpg = solid_jpeg(800, 600, [100, 150, 200]);
    let sof = prev_jpg
        .windows(2)
        .position(|w| w == [0xFF, 0xC0])
        .expect("baseline JPEG SOF0");
    prev_jpg[sof + 5..sof + 7].copy_from_slice(&12_000u16.to_be_bytes());
    prev_jpg[sof + 7..sof + 9].copy_from_slice(&12_000u16.to_be_bytes());
    let bytes = dng(
        64,
        48,
        |_, _| [30_000, 30_000, 30_000],
        Some((800, 600, &prev_jpg)),
        Some(1),
        &[],
        &[],
        &[],
    );
    let src = Source::new(bytes, Format::Raw);
    let h = decode::header(&src).unwrap();
    let t = std::time::Instant::now();
    assert_eq!(
        decode::raw_preview(&src, &h, (1280, 800)).err(),
        Some(Error::TooLarge),
        "JPEG SOF claiming 12000×12000 inside 800×600 IFD must be refused before decoding"
    );
    assert!(t.elapsed() < std::time::Duration::from_millis(200));
}

/// Round 3, finding 3: the half-size develop reads the CFA and the black levels from the active
/// area's ODD origin, on a non-green-dominant BGGR sensor (red 40000, green 20000, blue 10000
/// above per-position blacks).
#[test]
fn round3_3_half_develop_odd_active_area_origin_keeps_channels_and_black_levels() {
    let bytes = dng(64, 48, |_, _| [0, 0, 0], None, Some(1), &[], &[], &[]);
    let src = Source::new(bytes, Format::Raw);
    let (raw_src, dec) = open_decoder(&src).unwrap();
    let mut raw = dec
        .raw_image(&raw_src, &RawDecodeParams::default(), false)
        .unwrap();
    let bl = [100.0f32, 200.0, 300.0, 400.0]; // by (y % 2, x % 2) of the frame
    let sig = [40_000.0f32, 20_000.0, 10_000.0]; // R, G, B
    let colour = |y: usize, x: usize| match (y % 2, x % 2) {
        (0, 0) => 2, // BGGR
        (1, 1) => 0,
        _ => 1,
    };
    let mut px = Vec::with_capacity(64 * 48);
    for y in 0..48 {
        for x in 0..64 {
            px.push((bl[(y % 2) * 2 + x % 2] + sig[colour(y, x)]) as u16);
        }
    }
    raw.data = RawImageData::Integer(px);
    raw.blacklevel = rawler::rawimage::BlackLevel::new(&bl, 2, 2, 1);
    raw.whitelevel = rawler::rawimage::WhiteLevel::new(vec![60_000u32]);
    raw.active_area = Some(Rect::new(
        Point::new(1, 1),
        rawler::imgop::Dim2::new(60, 44),
    ));
    raw.crop_area = None;
    if let RawPhotometricInterpretation::Cfa(cfg) = &mut raw.photometric {
        cfg.cfa = rawler::CFA::new("BGGR");
    }
    assert!(superpixel_bayer_half(&mut raw));
    assert_eq!((raw.width, raw.height, raw.cpp), (30, 22, 3));
    let RawImageData::Float(out) = &raw.data else {
        panic!("half develop yields float RGB");
    };
    // Output (0,0) covers frame (1,1)=R, (1,2)+(2,1)=G, (2,2)=B: each (signal) / (60000 - black).
    let want = [
        sig[0] / (60_000.0 - bl[3]),
        (sig[1] / (60_000.0 - bl[2]) + sig[1] / (60_000.0 - bl[1])) / 2.0,
        sig[2] / (60_000.0 - bl[0]),
    ];
    for (c, w) in want.iter().enumerate() {
        assert!((out[c] - w).abs() < 1e-3, "channel {c}: {} vs {w}", out[c]);
    }
}

#[test]
fn brk_03_rawler_panic_maps_to_damaged() {
    let err: Result<(), Error> = catch_rawler(|| panic!("simulated rawler panic"));
    assert!(
        matches!(err, Err(Error::Damaged(_))),
        "rawler panic must map to Error::Damaged, got {err:?}"
    );
}
