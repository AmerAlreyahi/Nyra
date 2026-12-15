// Ported from OpenCircle (https://github.com/AmerAlreyahi/OpenCircle), src/shared/kit/logo.rs. MIT License, Copyright (c) 2026 Amer Zuher Alreyahi — see LICENSES/MIT-OpenCircle.txt. Lucidra modifications: GPL-3.0-or-later.
use super::*;

/// Every bundled size decodes as RGBA, is square, is its stated side, and has a transparent
/// corner (the window sits on transparency, not a plate).
#[test]
fn the_bundled_sizes_decode_square_and_transparent() {
    for (side, png) in SIZES {
        let (w, h, px) = try_decode(png).expect("a plain RGBA PNG");
        assert_eq!((w, h), (side, side));
        assert_eq!(px[3], 0, "{side}: the corner is transparent");
        assert!(
            px.chunks(4).any(|p| p[3] == 255),
            "{side}: the art is opaque somewhere"
        );
    }
}

#[test]
fn a_size_picks_the_smallest_bundle_with_two_pixels_per_logical_pixel() {
    let side = |px| {
        let h = logo(px);
        HANDLES
            .with(|all| all.iter().position(|x| x.id() == h.id()))
            .map(|i| SIZES[i].0)
    };
    assert_eq!(side(16), Some(32));
    assert_eq!(side(22), Some(64));
    assert_eq!(side(40), Some(128));
    assert_eq!(side(64), Some(128));
    assert_eq!(side(500), Some(256), "bigger than any: the largest");
}

#[test]
fn one_handle_per_size() {
    assert_eq!(logo(22).id(), logo(22).id());
}
