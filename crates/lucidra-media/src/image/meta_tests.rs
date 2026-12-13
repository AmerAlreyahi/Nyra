// SPDX-License-Identifier: GPL-3.0-or-later
use super::super::decode::Source;
use super::super::format::Format;
use super::super::testing::{ExifEntry as E, jpeg_with_exif, solid_jpeg};
use super::*;

#[test]
fn ac_view_8_reads_what_the_panel_shows() {
    let jpeg = jpeg_with_exif(
        &solid_jpeg(16, 12, [200, 100, 50]),
        &[E::Ascii(0x010F, "Google"), E::Ascii(0x0110, "Pixel 8 Pro")],
        &[
            E::Ascii(0x9003, "2025:06:14 18:42:07"),
            E::Rational(0x829D, &[(17, 10)]),
            E::Rational(0x829A, &[(1, 120)]),
            E::Short(0x8827, 64),
            E::Rational(0x920A, &[(69, 10)]),
        ],
        &[
            E::Ascii(0x0001, "N"),
            E::Rational(0x0002, &[(31, 1), (57, 1), (14, 1)]),
            E::Ascii(0x0003, "E"),
            E::Rational(0x0004, &[(35, 1), (54, 1), (38, 1)]),
        ],
        None,
        None,
    );
    let m = Meta::of(&Source::new(jpeg, Format::Jpeg));
    assert_eq!(m.taken.as_deref(), Some("2025-06-14 18:42"));
    assert_eq!(m.camera.as_deref(), Some("Google Pixel 8 Pro"));
    assert_eq!(
        m.exposure_line().as_deref(),
        Some("f/1.7 · 1/120 s · ISO 64")
    );
    assert_eq!(m.focal_line().as_deref(), Some("6.9 mm"));
    assert_eq!(m.gps_line().as_deref(), Some("31.9539, 35.9106"));
}

#[test]
fn ac_view_8_missing_and_junk_values_are_none() {
    let m = Meta::of(&Source::new(solid_jpeg(8, 8, [0, 0, 0]), Format::Jpeg));
    assert_eq!(m, Meta::default());
    assert_eq!(m.exposure_line(), None);
    assert_eq!(exif_date("0000:00:00 00:00:00"), None);
    assert_eq!(exif_date("yesterday"), None);
    // a make the model already names is not repeated
    let jpeg = jpeg_with_exif(
        &solid_jpeg(8, 8, [0, 0, 0]),
        &[
            E::Ascii(0x010F, "Canon"),
            E::Ascii(0x0110, "Canon EOS R100"),
        ],
        &[E::Rational(0x829A, &[(2, 1)])],
        &[],
        None,
        None,
    );
    let m = Meta::of(&Source::new(jpeg, Format::Jpeg));
    assert_eq!(m.camera.as_deref(), Some("Canon EOS R100"));
    assert_eq!(m.exposure_line().as_deref(), Some("2 s"));
}

#[test]
fn brk_09_exif_strips_bidi_and_drops_invalid_utf8() {
    assert_eq!(clean_exif_text("!!!INVALID UTF8!!!"), None);
    assert_eq!(clean_exif_text("prefix !!!INVALID UTF8!!!"), None);
    assert_eq!(clean_exif_text("bad\u{FFFD}text"), None);
    let spoofed = "Nikon \u{202E}8Z\u{202C} \u{2066}S\u{2069}";
    assert_eq!(clean_exif_text(spoofed).as_deref(), Some("Nikon 8Z S"));
    let only_bidi = "\u{202A}\u{202E}\u{2066}\u{2069}\0";
    assert_eq!(clean_exif_text(only_bidi), None);
}
