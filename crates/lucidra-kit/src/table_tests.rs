// Ported from OpenCircle (https://github.com/AmerAlreyahi/OpenCircle), src/shared/kit/table.rs. MIT License, Copyright (c) 2026 Amer Zuher Alreyahi — see LICENSES/MIT-OpenCircle.txt. Lucidra modifications: GPL-3.0-or-later.
use iced::Size;

use super::super::testing::shot;

/// A row's x is hidden until hover, but a keyboard-focused one shows its
/// glyph, not only the focus fill.
#[test]
fn a_focused_x_shows_its_glyph() {
    let size = Size::new(48.0, 48.0);
    let view = || {
        iced::widget::container(super::cross(false, ()))
            .center(iced::Fill)
            .into()
    };
    let bright = |px: &[u8]| {
        // the middle 14 x 14 px: pixels of a light glyph on the dark theme
        (17..31)
            .flat_map(|y| (17..31).map(move |x| (y * 48 + x) * 4))
            .filter(|&i| px[i] as u32 + px[i + 1] as u32 + px[i + 2] as u32 > 300)
            .count()
    };
    assert_eq!(bright(&shot::render(view(), 48, 48)), 0, "hidden at rest");
    let focused = shot::after_focus(view, size);
    assert!(bright(&focused) >= 6, "{} glyph pixels", bright(&focused));
}
