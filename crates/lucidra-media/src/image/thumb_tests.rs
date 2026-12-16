// SPDX-License-Identifier: GPL-3.0-or-later
use super::*;
use crate::image::testing::{encode as enc, halves, solid_jpeg};

#[test]
fn ac_lib_6_a_big_photo_becomes_a_320_px_jpeg_that_reads_back() {
    let dir = std::env::temp_dir().join(format!("lucidra-thumb-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("big.jpg");
    std::fs::write(&path, solid_jpeg(1600, 900, [10, 120, 200])).unwrap();
    let mut previews = 0;
    let t = make(&path, &Ticket::new(), |_| previews += 1).expect("decodes");
    assert_eq!((t.width, t.height), (320, 180));
    assert_eq!(previews, 0, "no EXIF preview in this file");
    let bytes = encode(&t).expect("encodes");
    assert_eq!(Format::sniff(&bytes), Some(Format::Jpeg));
    let back = decode_cached(&bytes).expect("reads back");
    assert_eq!((back.width, back.height), (320, 180));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn ac_lib_6_transparency_is_kept_as_qoi() {
    let px = halves(40, 20, true);
    let png = enc(&px, 40, 20, image::ImageFormat::Png);
    let t = from_bytes(png).expect("a PNG cover");
    let bytes = encode(&t).expect("encodes");
    assert_eq!(Format::sniff(&bytes), Some(Format::Qoi));
    assert_eq!(decode_cached(&bytes).unwrap().pixels, t.pixels);
}

#[test]
fn review_a_replaced_cache_file_is_refused_by_its_header_not_decoded() {
    // a JPEG whose header says 30000 × 30000 (its scan data is a few bytes): the size check
    // comes first, so this is TooLarge at once, never a decode of 900 MP
    let mut bytes = solid_jpeg(16, 16, [1, 2, 3]);
    let sof = bytes
        .windows(2)
        .position(|w| w == [0xFF, 0xC0])
        .expect("a baseline JPEG");
    bytes[sof + 5..sof + 7].copy_from_slice(&30_000u16.to_be_bytes());
    bytes[sof + 7..sof + 9].copy_from_slice(&30_000u16.to_be_bytes());
    let t = std::time::Instant::now();
    assert!(matches!(decode_cached(&bytes), Err(Error::TooLarge)));
    assert!(t.elapsed() < std::time::Duration::from_millis(200));
}

#[test]
fn ac_lib_6_a_cancelled_ticket_stops_and_junk_is_refused() {
    let dir = std::env::temp_dir().join(format!("lucidra-thumb-c-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("a.jpg");
    std::fs::write(&path, solid_jpeg(64, 64, [1, 2, 3])).unwrap();
    let t = Ticket::new();
    t.cancel();
    assert!(make(&path, &t, |_| {}).is_err());
    assert!(decode_cached(b"not a thumbnail").is_err());
    assert!(from_bytes(b"GIF89a....".to_vec()).is_err());
    let _ = std::fs::remove_dir_all(&dir);
}

/// AC-RAW-9 (was `rereview_low_thumb_skips_raw_files`): a RAW's library thumbnail is its
/// embedded preview fitted to the tile, never a develop; a RAW with no usable preview is
/// `Unsupported` (the tile keeps its placeholder).
#[test]
fn ac_raw_9_thumb_uses_the_embedded_preview_and_never_develops() {
    let dir = std::env::temp_dir().join(format!("lucidra-thumb-raw-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let prev_jpg = solid_jpeg(800, 600, [10, 120, 200]);
    let dng_with = |prev: bool| {
        crate::image::testing::dng(
            64,
            48,
            |_, _| [30_000, 30_000, 30_000],
            prev.then_some((800, 600, prev_jpg.as_slice())),
            Some(1),
            &[],
            &[],
            &[],
        )
    };
    let none = dir.join("no_prev.dng");
    std::fs::write(&none, dng_with(false)).unwrap();
    assert!(matches!(
        make(&none, &Ticket::new(), |_| {}),
        Err(Error::Unsupported(_))
    ));
    let some = dir.join("with_prev.dng");
    std::fs::write(&some, dng_with(true)).unwrap();
    let t = make(&some, &Ticket::new(), |_| {}).unwrap();
    assert_eq!((t.width, t.height), (400, 300)); // 800 halved once: stops above SIDE
    // the preview's colour (blue-ish), not the grey sensor
    assert!(t.pixels[2] > t.pixels[0]);
    let _ = std::fs::remove_dir_all(&dir);
}

/// AC-TT-1: the grid picks the smallest tier that covers the tile's physical size.
#[test]
fn ac_tt_1_the_smallest_tier_that_covers_the_tile_is_picked() {
    assert_eq!(TIERS, [320, 640, 1280]);
    for (px, tier) in [
        (1.0, 320),
        (320.0, 320),
        (320.5, 640),
        (391.0, 640),
        (640.0, 640),
        (641.0, 1280),
        (900.0 * 1.0, 1280),
        (1280.0, 1280),
        (5000.0, 1280),
    ] {
        assert_eq!(tier_for(px), tier, "{px} px");
    }
}

/// AC-TT-4: a larger tier decodes the real image to that size (never an upscale of the small
/// one), and the cached bytes of a tier read back only at that tier's size.
#[test]
fn ac_tt_4_a_larger_tier_is_decoded_from_the_photo_and_read_back_at_its_size() {
    let dir = std::env::temp_dir().join(format!("lucidra-thumb-t-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("big.jpg");
    std::fs::write(&path, solid_jpeg(3000, 2000, [10, 120, 200])).unwrap();
    let t = |side| make_at(&path, &Ticket::new(), side, |_| {}).unwrap();
    assert_eq!((t(640).width, t(640).height), (640, 427));
    let big = t(1280);
    assert_eq!((big.width, big.height), (1280, 853));
    let bytes = encode(&big).unwrap();
    assert_eq!(decode_cached_at(&bytes, 1280).unwrap().width, 1280);
    assert!(matches!(
        decode_cached_at(&bytes, 640),
        Err(Error::TooLarge)
    ));
    assert!(matches!(decode_cached(&bytes), Err(Error::TooLarge)));
    // a small picture is never made bigger than it is
    std::fs::write(&path, solid_jpeg(500, 300, [1, 2, 3])).unwrap();
    assert_eq!(t(1280).width, 500);
    let _ = std::fs::remove_dir_all(&dir);
}
