// Ported from OpenCircle (https://github.com/AmerAlreyahi/OpenCircle), src/shared/kit/field.rs. MIT License, Copyright (c) 2026 Amer Zuher Alreyahi — see LICENSES/MIT-OpenCircle.txt. Lucidra modifications: GPL-3.0-or-later.
use super::*;
use crate::testing::shot;
use crate::themes::{self, DAYLIGHT, SAPPHIRE};

/// AC-POLISH-7: the title bar's search is a filled pill with no border (white 7 % dark,
/// navy 5 % light), 36 high with radius 10 and 14 px text; the accent edge only while focused.
#[test]
fn ac_polish_7_search_is_a_filled_pill() {
    for t in [&SAPPHIRE, &DAYLIGHT] {
        themes::set(t);
        let rest = pill_style(text_input::Status::Active);
        assert_eq!(rest.border.width, 0.0, "{}", t.id);
        assert_eq!(rest.background, pill_fill().into());
        assert_eq!(rest.border.radius, iced::border::Radius::from(10.0));
        let hot = pill_style(text_input::Status::Hovered);
        assert_eq!(hot.border.width, 0.0);
        let focused = pill_style(text_input::Status::Focused { is_hovered: false });
        assert_eq!(
            (focused.border.width, focused.border.color),
            (1.0, t.c.accent)
        );
    }
    themes::set(&SAPPHIRE);
    assert_eq!(pill_fill().a, 0.07);
    // 36 high as laid out: the field is the only thing in the view
    let view: iced::Element<'_, ()> = search_pill("Search", "").width(480).into();
    let h = shot::texts_at(
        iced::widget::column![view, iced::widget::text("end")].into(),
        iced::Size::new(600.0, 200.0),
    )
    .into_iter()
    .find(|(_, t)| t == "end")
    .map(|(b, _)| b.y)
    .unwrap();
    assert!((h - PILL_H).abs() < 0.5, "{h}");
}
