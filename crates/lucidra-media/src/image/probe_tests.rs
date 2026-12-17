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
    assert_eq!(wall_seconds("1970-01-01 00:00:42"), Some(42));
    assert_eq!(wall_seconds("2000-03-01 00:00"), Some(951_868_800));
    assert_eq!(wall_seconds("2026-13-01 00:00"), None);
    assert_eq!(wall_seconds("garbage"), None);
}

#[test]
fn ac_tag_1_probe_reads_lens_user_comment_and_taken_sub_ms() {
    let mut uc = b"ASCII\0\0\0Screenshot".to_vec();
    uc.push(0);
    let bytes = jpeg_with_exif(
        &solid_jpeg(64, 32, [10, 20, 30]),
        &[
            ExifEntry::Ascii(0x010F, "Apple"),
            ExifEntry::Ascii(0x0110, "iPhone 15"),
        ],
        &[
            ExifEntry::Ascii(0x9003, "2024:10:12 10:15:03"),
            ExifEntry::Ascii(0x9291, "5"),
            ExifEntry::Ascii(0xA434, "iPhone 15 front TrueDepth camera"),
            ExifEntry::Undefined(0x9286, &uc),
        ],
        &[],
        Some(1),
        None,
    );
    let p = probe(&bytes, Path::new("IMG_0001.jpg")).expect("an image");
    assert_eq!(p.taken.as_deref(), Some("2024-10-12 10:15"));
    assert_eq!(
        p.taken_secs,
        Some(days_from_civil(2024, 10, 12) * 86_400 + 10 * 3600 + 15 * 60 + 3)
    );
    assert_eq!(p.taken_sub_ms, Some(500));
    assert_eq!(p.lens.as_deref(), Some("iPhone 15 front TrueDepth camera"));
    assert_eq!(p.user_comment.as_deref(), Some("Screenshot"));

    // Two-digit subsec ("07" -> 70 ms) and UTF-16BE UserComment ("UNICODE\0" + UTF-16BE)
    let mut uc_uni = b"UNICODE\0".to_vec();
    for unit in "Screenshot".encode_utf16() {
        uc_uni.extend_from_slice(&unit.to_be_bytes());
    }
    let bytes2 = jpeg_with_exif(
        &solid_jpeg(32, 32, [10, 20, 30]),
        &[],
        &[
            ExifEntry::Ascii(0x9003, "2024:10:12 10:15:09"),
            ExifEntry::Ascii(0x9291, "07"),
            ExifEntry::Undefined(0x9286, &uc_uni),
        ],
        &[],
        None,
        None,
    );
    let p2 = probe(&bytes2, Path::new("IMG_0002.jpg")).expect("an image");
    assert_eq!(p2.taken_sub_ms, Some(70));
    assert_eq!(p2.user_comment.as_deref(), Some("Screenshot"));
}
