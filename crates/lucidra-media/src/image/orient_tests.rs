// SPDX-License-Identifier: GPL-3.0-or-later
use super::*;

/// A 3 × 2 image whose pixels are numbered 1..6 in reading order (the red byte).
///   1 2 3
///   4 5 6
fn pattern() -> Vec<u8> {
    (1..=6u8).flat_map(|v| [v, 0, 0, 255]).collect()
}

fn shown(o: u32) -> (Vec<u8>, u32, u32) {
    let (px, w, h) = Orientation::new(o).apply(pattern(), 3, 2);
    (px.chunks(4).map(|p| p[0]).collect(), w, h)
}

#[test]
fn ac_view_6_every_orientation_turns_the_stored_pixels_upright() {
    // what a viewer shows for each tag (the EXIF 2.32 table, CIPA DC-008)
    assert_eq!(shown(1), (vec![1, 2, 3, 4, 5, 6], 3, 2));
    assert_eq!(shown(2), (vec![3, 2, 1, 6, 5, 4], 3, 2), "mirrored");
    assert_eq!(shown(3), (vec![6, 5, 4, 3, 2, 1], 3, 2), "180°");
    assert_eq!(
        shown(4),
        (vec![4, 5, 6, 1, 2, 3], 3, 2),
        "upside down mirror"
    );
    assert_eq!(shown(5), (vec![1, 4, 2, 5, 3, 6], 2, 3), "transposed");
    assert_eq!(shown(6), (vec![4, 1, 5, 2, 6, 3], 2, 3), "90° clockwise");
    assert_eq!(shown(7), (vec![6, 3, 5, 2, 4, 1], 2, 3), "transversed");
    assert_eq!(
        shown(8),
        (vec![3, 6, 2, 5, 1, 4], 2, 3),
        "90° counter-clockwise"
    );
}

#[test]
fn ac_view_6_junk_tags_are_upright() {
    assert_eq!(Orientation::new(0), Orientation::UPRIGHT);
    assert_eq!(Orientation::new(9), Orientation::UPRIGHT);
    assert_eq!(Orientation::new(65535).tag(), 1);
    assert_eq!(Orientation::new(6).shown(4000, 3000), (3000, 4000));
}
