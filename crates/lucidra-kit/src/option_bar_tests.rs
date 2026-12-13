// Ported from OpenCircle (https://github.com/AmerAlreyahi/OpenCircle), src/shared/kit/option_bar.rs. MIT License, Copyright (c) 2026 Amer Zuher Alreyahi — see LICENSES/MIT-OpenCircle.txt. Lucidra modifications: GPL-3.0-or-later.
use super::*;

fn tall(e: &Element<'_, ()>) -> Length {
    iced::advanced::Widget::size(e.as_widget()).height
}

/// STUDIO_V3 S4 (board 10): every control of the bar is 32 high; the cells
/// are 28 and, with the group's padding, make 32.
#[test]
fn every_control_in_an_options_bar_is_32_high() {
    assert_eq!(CELL + 2.0 * PAD, HEIGHT);
    let cells = vec![
        swatch(Color::WHITE, true, Some(())),
        dot(1, false, Some(())),
        text_cell("Outline", false, Some(())),
        glyph_cell('\u{e140}', false, None),
        value("5 px".into()),
        caption("Size"),
    ];
    assert_eq!(tall(&group(cells, false)), Length::Fixed(HEIGHT));
    let done = group(vec![accent_cell("Done", Some(()))], true);
    assert_eq!(tall(&done), Length::Fixed(HEIGHT));
}
