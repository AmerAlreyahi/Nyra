// Ported from OpenCircle (https://github.com/AmerAlreyahi/OpenCircle), src/shared/kit/popover.rs. MIT License, Copyright (c) 2026 Amer Zuher Alreyahi — see LICENSES/MIT-OpenCircle.txt. Lucidra modifications: GPL-3.0-or-later.
use super::*;
use crate::testing::shot;

/// W90c item 1: every popover has the kit's X at its top end; X, an outside press and
/// (the host's) Esc all send the one `close`.
#[test]
fn w90c_a_popover_has_an_x_and_an_outside_press_closes_it() {
    let size = Size::new(300.0, 200.0);
    let view = || -> Element<'static, u8> {
        over(
            container(iced::widget::text(""))
                .width(Fill)
                .height(Fill)
                .into(),
            iced::widget::text("Position").into(),
            Corner::TopEnd,
            Padding::new(6.0),
            7,
        )
    };
    // the card hangs at the top end: its X is the last thing on its row
    let hits = (0..40)
        .filter(|i| {
            let at = iced::Point::new(size.width - 6.0 - 14.0 - *i as f32 * 0.5, 6.0 + 16.0);
            shot::click(view(), size, at) == vec![7]
        })
        .count();
    assert!(hits > 0, "the X is at the card's top end");
    assert_eq!(
        shot::click(view(), size, iced::Point::new(20.0, 150.0)),
        vec![7]
    );
}
