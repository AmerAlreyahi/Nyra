// SPDX-License-Identifier: GPL-3.0-or-later
//! docs/specs/icc.md AC-CM-1 and AC-CM-4 through the real decode paths: the screen level, the full
//! level, the library thumbnail and the EXIF preview of files that carry a profile.
use super::super::decode::{self, Source};
use super::super::testing::{self, halves, mean};
use super::super::{Ticket, thumb};
use super::*;
use crate::colour::tests::{p3, srgb};
use image::ImageFormat as F;

const W: u32 = 32;
const H: u32 = 24;

fn px() -> Vec<u8> {
    halves(W, H, false)
}

fn opened(bytes: Vec<u8>) -> decode::Rgba {
    let src = Source::new(bytes.clone(), Format::sniff(&bytes).unwrap());
    let head = decode::header(&src).unwrap();
    decode::full(&src, &head).unwrap()
}

fn left(rgba: &decode::Rgba) -> [u8; 3] {
    mean(&rgba.pixels, rgba.width, (2, 2, 12, 8))
}

/// The same picture with no profile: what the pixels were before this feature.
fn plain(format: F) -> [u8; 3] {
    left(&opened(testing::encode_with_icc(&px(), W, H, format, &[])))
}

#[test]
fn ac_cm_1_p3_photos_are_converted_in_every_format_that_carries_a_profile() {
    for format in [F::Jpeg, F::Png, F::WebP] {
        let tagged = left(&opened(testing::encode_with_icc(
            &px(),
            W,
            H,
            format,
            &p3(),
        )));
        let before = plain(format);
        // P3 (200, 100, 50) is a more saturated sRGB colour: red up, blue down
        assert!(
            tagged[0] >= before[0] && tagged[2] < before[2],
            "{format:?}: {tagged:?} vs {before:?}"
        );
        assert_ne!(tagged, before, "{format:?}");
    }
}

#[test]
fn ac_cm_1_an_srgb_profile_leaves_the_pixels_as_decoded() {
    for format in [F::Jpeg, F::Png, F::WebP] {
        let tagged = opened(testing::encode_with_icc(&px(), W, H, format, &srgb()));
        let untagged = opened(testing::encode_with_icc(&px(), W, H, format, &[]));
        assert_eq!(tagged.pixels, untagged.pixels, "{format:?}");
    }
}

#[test]
fn ac_cm_1_the_screen_level_and_the_thumbnail_are_converted_too() {
    let big = testing::encode_with_icc(&halves(640, 480, false), 640, 480, F::Jpeg, &p3());
    let src = Source::new(big.clone(), Format::Jpeg);
    let head = decode::header(&src).unwrap();
    let screen = decode::screen(&src, &head, (200, 150)).unwrap();
    let plain_src = Source::new(
        testing::encode_with_icc(&halves(640, 480, false), 640, 480, F::Jpeg, &[]),
        Format::Jpeg,
    );
    let plain_screen = decode::screen(&plain_src, &head, (200, 150)).unwrap();
    assert_ne!(left(&screen), left(&plain_screen));

    let dir = std::env::temp_dir().join(format!("lucidra-icc-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("p3.jpg");
    std::fs::write(&path, &big).unwrap();
    let thumb = thumb::make(&path, &Ticket::default(), |_| {}).unwrap();
    std::fs::remove_dir_all(&dir).ok();
    let tile = mean(&thumb.pixels, thumb.width, (2, 2, 20, 20));
    assert_ne!(tile, plain_tile(&plain_screen));
}

fn plain_tile(screen: &decode::Rgba) -> [u8; 3] {
    let t = decode::halve_to(screen.clone(), None, thumb::SIDE);
    mean(&t.pixels, t.width, (2, 2, 20, 20))
}

#[test]
fn ac_cm_4_a_damaged_profile_shows_the_image_unconverted_with_no_error() {
    let plain = testing::encode_with_icc(&px(), W, H, F::Jpeg, &[]);
    let want = opened(plain).pixels;
    for icc in [b"garbage".to_vec(), p3()[..80].to_vec(), vec![0u8; 5 << 20]] {
        let jpeg = testing::encode_with_icc(&px(), W, H, F::Jpeg, &icc);
        // the encoder splits a 5 MB blob into APP2 parts; the reader refuses it, the image opens
        assert_eq!(opened(jpeg).pixels, want);
    }
}

#[test]
fn ac_cm_4_a_cmyk_profile_on_rgb_pixels_is_not_applied() {
    let mut cmyk = p3();
    cmyk[16..20].copy_from_slice(b"CMYK");
    let jpeg = testing::encode_with_icc(&px(), W, H, F::Jpeg, &cmyk);
    assert_eq!(
        opened(jpeg).pixels,
        opened(testing::encode_with_icc(&px(), W, H, F::Jpeg, &[])).pixels
    );
}

#[test]
fn ac_cm_1_the_embedded_exif_preview_follows_the_photos_profile() {
    let size = |w, h| halves(w, h, false);
    let thumb = testing::encode_with_icc(&size(16, 12), 16, 12, F::Jpeg, &[]);
    let with = |icc: &[u8]| {
        let main = testing::encode_with_icc(&size(64, 48), 64, 48, F::Jpeg, icc);
        let jpeg = testing::jpeg_with_exif(&main, &[], &[], &[], None, Some(&thumb));
        let src = Source::new(jpeg, Format::Jpeg);
        let head = decode::header(&src).unwrap();
        decode::preview(&src, &head).expect("the IFD1 thumbnail")
    };
    let (tagged, plain) = (with(&p3()), with(&[]));
    assert_ne!(
        mean(&tagged.pixels, 16, (1, 1, 5, 5)),
        mean(&plain.pixels, 16, (1, 1, 5, 5))
    );
}

#[test]
fn ac_cm_1_a_small_tiff_with_a_profile_is_converted() {
    let tagged = testing::tiff_with_icc(&px(), W, H, &p3());
    let plain = testing::tiff_with_icc(&px(), W, H, &srgb());
    let (a, b) = (left(&opened(tagged)), left(&opened(plain)));
    assert_ne!(a, b);
    assert!(a[0] >= b[0] && a[2] < b[2], "{a:?} vs {b:?}");
}
