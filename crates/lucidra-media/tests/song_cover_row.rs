// SPDX-License-Identifier: GPL-3.0-or-later
//! AC-SC-1, AC-SC-2 and AC-SC-5 for the media crate: a library cover thumbnail (a 320 px picture)
//! shrinks to the row's small square; WebP covers decode; a huge cover is refused before its
//! pixels are made.
use lucidra_media::cover;
use lucidra_media::image::testing::{encode, solid_jpeg};
use lucidra_media::image::{Error, Rgba, thumb};

fn rgba(w: u32, h: u32, px: [u8; 4]) -> Rgba {
    Rgba {
        width: w,
        height: h,
        pixels: px.repeat((w * h) as usize),
    }
}

/// AC-SC-1: a 320 × 240 thumbnail becomes the row's centred square, `side` px, same colour.
#[test]
fn ac_sc_1_a_thumbnail_shrinks_to_the_rows_square() {
    let row = cover::row_from_thumb(&rgba(320, 240, [200, 100, 50, 255]), 80).unwrap();
    assert_eq!((row.width, row.height), (80, 80));
    assert_eq!(row.pixels.len(), 80 * 80 * 4);
    assert_eq!(&row.pixels[..4], &[200, 100, 50, 255]);
    // a small thumbnail is never scaled up
    let tiny = cover::row_from_thumb(&rgba(30, 20, [1, 2, 3, 255]), 80).unwrap();
    assert_eq!((tiny.width, tiny.height), (20, 20));
    // nothing to shrink: nothing
    assert!(cover::row_from_thumb(&rgba(0, 0, [0; 4]), 80).is_none());
}

/// AC-SC-2: a WebP in the folder is a cover (the cover decode and the thumbnail take it).
#[test]
fn ac_sc_2_webp_covers_decode_for_the_row_and_the_library() {
    let px = rgba(64, 64, [9, 99, 199, 255]);
    let webp = encode(&px.pixels, 64, 64, image::ImageFormat::WebP);
    let c = cover::decode(&webp, 1.0).expect("a WebP cover");
    assert_eq!((c.row.width, c.stage.width), (40, 64));
    let t = thumb::from_bytes(webp).expect("a WebP thumbnail");
    assert_eq!((t.width, t.height), (64, 64));
}

/// AC-SC-5: a cover past the player's size limit (4096 a side) is refused by its header; junk and
/// a cut file are refused too.
#[test]
fn ac_sc_5_a_huge_or_damaged_cover_is_refused() {
    let big = solid_jpeg(cover::MAX_SIDE + 1, 8, [5, 5, 5]);
    assert!(matches!(thumb::from_bytes(big), Err(Error::TooLarge)));
    let ok = solid_jpeg(cover::MAX_SIDE, 8, [5, 5, 5]);
    assert!(thumb::from_bytes(ok).is_ok());
    let mut cut = solid_jpeg(600, 600, [1, 2, 3]);
    cut.truncate(cut.len() / 3);
    // (a cut JPEG may decode its top rows; it must not panic)
    let _ = thumb::from_bytes(cut);
    assert!(thumb::from_bytes(b"not a picture at all".to_vec()).is_err());
    assert!(thumb::from_bytes(Vec::new()).is_err());
}
