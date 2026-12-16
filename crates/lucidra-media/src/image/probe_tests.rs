// SPDX-License-Identifier: GPL-3.0-or-later
use super::*;
use crate::image::testing::{ExifEntry, jpeg_with_exif, solid_jpeg};

#[test]
fn ac_lib_3_a_jpeg_prefix_gives_size_orientation_and_date() {
    let bytes = jpeg_with_exif(
        &solid_jpeg(64, 32, [200, 10, 10]),
        &[
            ExifEntry::Ascii(0x010F, "Pixel"),
            ExifEntry::Ascii(0x0110, "Pixel 9"),
        ],
        &[ExifEntry::Ascii(0x9003, "2026:12:06 14:30:00")],
        &[],
        Some(6),
        None,
    );
    let p = probe(&bytes, Path::new("a.jpg")).expect("an image");
    assert_eq!(p.format, Format::Jpeg);
    assert_eq!(p.size, Some((32, 64)), "orientation 6 turns it");
    assert_eq!(p.orientation, 6);
    assert_eq!(p.taken.as_deref(), Some("2026-12-06 14:30"));
    assert_eq!(p.camera.as_deref(), Some("Pixel 9"));
}

#[test]
fn ac_lib_3_content_wins_over_the_name_and_junk_is_not_an_image() {
    let bytes = solid_jpeg(10, 20, [9, 9, 9]);
    let p = probe(&bytes, Path::new("misnamed.png")).expect("sniffed");
    assert_eq!((p.format, p.size), (Format::Jpeg, Some((10, 20))));
    // a truncated header: still an image (by name), no size
    let p = probe(&bytes[..8], Path::new("cut.jpg")).expect("by name");
    assert_eq!(p.size, None);
    assert!(probe(b"hello", Path::new("notes.txt")).is_none());
    assert!(probe(&[], Path::new("empty.bin")).is_none());
}

#[test]
fn wall_seconds_round_trip() {
    assert_eq!(wall_seconds("1970-01-01 00:00"), Some(0));
    assert_eq!(wall_seconds("2000-03-01 00:00"), Some(951_868_800));
    assert_eq!(wall_seconds("2026-13-01 00:00"), None);
    assert_eq!(wall_seconds("garbage"), None);
}
