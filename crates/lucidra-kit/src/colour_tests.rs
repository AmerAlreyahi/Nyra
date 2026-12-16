// Ported from OpenCircle (https://github.com/AmerAlreyahi/OpenCircle), src/shared/kit/colour.rs. MIT License, Copyright (c) 2026 Amer Zuher Alreyahi — see LICENSES/MIT-OpenCircle.txt. Lucidra modifications: GPL-3.0-or-later.
use super::*;
use crate::testing::shot;

/// F15 (#220): the colour button is a filled rounded square (a round dot read as a record
/// button): the colour fills the middle AND the corner region a round dot would leave bare.
#[test]
fn f15_the_swatch_is_a_filled_rounded_square() {
    let red = Color::from_rgb8(220, 30, 30);
    let side = size::ICON_BUTTON;
    let px = shot::render_with(
        swatch(red, false, Some(())),
        iced::Size::new(side, side),
        None,
        &[],
    );
    let at = |x: f32, y: f32| {
        let i = ((y as usize) * (side as usize) + x as usize) * 4;
        [px[i], px[i + 1], px[i + 2]]
    };
    let mid = side / 2.0;
    assert_eq!(at(mid, mid), [220, 30, 30], "the colour in the middle");
    // 6 px right and down: inside a square of 18, outside a circle of 18
    // near the corner, where a round dot leaves the button bare, the square is still colour
    let near = at(mid + 6.0, mid + 5.0);
    assert!(
        near[0] > 190 && near[1] < 70,
        "a square, not a dot: {near:?}"
    );
    // and the corner itself is rounded off
    assert_ne!(at(mid + 8.5, mid + 8.5), [220, 30, 30]);
}
