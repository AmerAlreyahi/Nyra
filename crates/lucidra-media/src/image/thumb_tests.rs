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
