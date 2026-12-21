// SPDX-License-Identifier: GPL-3.0-or-later
use super::*;

fn png(w: u32, h: u32, rgb: [u8; 3]) -> Vec<u8> {
    let img = image::RgbaImage::from_pixel(w, h, image::Rgba([rgb[0], rgb[1], rgb[2], 255]));
    let mut out = std::io::Cursor::new(Vec::new());
    img.write_to(&mut out, image::ImageFormat::Png).unwrap();
    out.into_inner()
}

#[test]
fn ac_audio_5_a_cover_decodes_to_the_stage_and_row_sizes_with_its_colour() {
    let c = decode(&png(1200, 1000, [200, 100, 50]), 1.0).unwrap();
    assert_eq!((c.stage.width, c.stage.height), (480, 480));
    assert_eq!((c.row.width, c.row.height), (40, 40));
    assert_eq!(c.row.pixels.len(), 40 * 40 * 4);
    assert_eq!(c.mean, [200, 100, 50]);
    // HiDPI: twice the pixels; a small cover is never scaled up
    let c = decode(&png(600, 600, [0, 0, 0]), 2.0).unwrap();
    assert_eq!(c.stage.width, 600);
    assert_eq!(c.row.width, 80);
}

/// Review should-fix 9: a huge cover is refused before it takes hundreds of MB.
#[test]
fn ac_audio_5_an_oversized_cover_is_refused() {
    let big = png(MAX_SIDE + 1, 8, [9, 9, 9]);
    assert_eq!(decode(&big, 1.0), None);
    assert!(decode(&png(MAX_SIDE, 8, [9, 9, 9]), 1.0).is_some());
}

#[test]
fn ac_audio_5_junk_and_other_formats_give_nothing() {
    assert_eq!(decode(b"not an image", 1.0), None);
    assert_eq!(decode(&[], 1.0), None);
    // a GIF header: not a cover format Lucidra decodes here
    assert_eq!(decode(b"GIF89a\x01\x00\x01\x00\x00\x00\x00", 1.0), None);
    // a PNG cut short
    let mut cut = png(64, 64, [1, 2, 3]);
    cut.truncate(cut.len() / 2);
    assert_eq!(decode(&cut, 1.0), None);
}

/// AC-PEOPLE-4b: the person's picture is a square around the face, inside the picture, never
/// larger than asked; an empty box is none.
#[test]
fn ac_people_4_face_from_thumb_is_a_square_around_the_face() {
    let px: Vec<u8> = (0..320 * 240).flat_map(|_| [10u8, 20, 30, 255]).collect();
    let thumb = crate::image::Rgba {
        width: 320,
        height: 240,
        pixels: px,
    };
    let out = face_from_thumb(&thumb, [0.4, 0.3, 0.2, 0.3], 96).unwrap();
    assert_eq!((out.width, out.height), (96, 96));
    assert_eq!(out.pixels.len(), 96 * 96 * 4);
    // a face at the very edge still gives a square inside the picture
    assert!(face_from_thumb(&thumb, [0.0, 0.0, 0.1, 0.1], 112).is_some());
    assert!(face_from_thumb(&thumb, [0.9, 0.9, 0.1, 0.1], 112).is_some());
    assert!(face_from_thumb(&thumb, [0.4, 0.3, 0.0, 0.3], 112).is_none());
    // a small thumbnail is never scaled up
    let small = face_from_thumb(&thumb, [0.4, 0.4, 0.05, 0.05], 112).unwrap();
    assert!(small.width < 112);
}
