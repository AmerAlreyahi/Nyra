// Ported from OpenCircle (https://github.com/AmerAlreyahi/OpenCircle), src/shared/kit/icon_button.rs. MIT License, Copyright (c) 2026 Amer Zuher Alreyahi — see LICENSES/MIT-OpenCircle.txt. Lucidra modifications: GPL-3.0-or-later.
use super::*;
use crate::testing::shot;
use crate::themes::{self, DAYLIGHT, SAPPHIRE};

#[test]
fn u04_1_quiet_style_is_transparent_at_rest_hover_on_cursor_accent_only_when_on() {
    for theme in [&SAPPHIRE, &DAYLIGHT] {
        themes::set(theme);
        let rest = quiet_style(
            false,
            false,
            radius::FULL,
            c().text_sub,
            button::Status::Active,
        );
        assert!(
            rest.background.is_none(),
            "{}: rest must have no fill",
            theme.id
        );
        assert_eq!(rest.text_color, c().text_sub);
        assert_eq!(rest.border.radius, radius::FULL.into());

        let hovered = quiet_style(
            false,
            false,
            radius::FULL,
            c().text_sub,
            button::Status::Hovered,
        );
        assert_eq!(hovered.background, Some(c().hover.into()));
        assert_eq!(hovered.text_color, c().text);
        assert_eq!(hovered.border.radius, radius::FULL.into());

        let on_rest = quiet_style(
            true,
            false,
            radius::FULL,
            c().text_sub,
            button::Status::Active,
        );
        assert_eq!(on_rest.background, Some(c().accent_soft.into()));
        assert_eq!(on_rest.text_color, c().accent);

        let on_hover = quiet_style(
            true,
            false,
            radius::FULL,
            c().text_sub,
            button::Status::Hovered,
        );
        assert_eq!(on_hover.background, Some(c().accent_soft.into()));
        assert_eq!(on_hover.text_color, c().accent);
    }
    themes::set(&SAPPHIRE);
}

/// U04B-5: every icon button's hover is `quiet_style`'s (one rule, no copy of it in `made`);
/// the raised one keeps its own fill at rest and the dimmed one never reacts.
#[test]
fn u04b_5_made_hover_is_the_quiet_style_hover() {
    use button::Status;
    for theme in [&SAPPHIRE, &DAYLIGHT] {
        themes::set(theme);
        for look in [Look::ROUND, Look::SQUARE, Look::SQUARE_E] {
            for status in [Status::Active, Status::Hovered, Status::Pressed] {
                let plain = State::default();
                let got = made_style(look, plain, true, status);
                let want = quiet_style(false, false, look.corner, c().text_sub, status);
                assert_eq!(got.background, want.background);
                assert_eq!(got.text_color, want.text_color);
                assert_eq!(got.border, want.border);
            }
            let raised = State {
                active: true,
                focused: false,
            };
            let r = made_style(look, raised, true, Status::Active);
            assert_eq!(r.background, Some(c().elevated.into()));
            let dim = made_style(look, State::default(), false, Status::Hovered);
            assert_eq!(dim.background, None, "dimmed: no hover");
        }
    }
    themes::set(&SAPPHIRE);
}

#[test]
fn style_e_icon_buttons_render_and_fire() {
    for theme in [&SAPPHIRE, &DAYLIGHT] {
        themes::set(theme);
        let close = quiet_close(false, Some(1u8));
        assert_eq!(
            shot::click(
                close,
                iced::Size::new(28.0, 28.0),
                iced::Point::new(14.0, 14.0)
            ),
            vec![1]
        );
        let active = pill_icon(
            super::super::icon::Icon::Eye.glyph(),
            State {
                active: true,
                focused: false,
            },
            Some(2u8),
        );
        assert_eq!(
            shot::click(
                active,
                iced::Size::new(34.0, 34.0),
                iced::Point::new(17.0, 17.0)
            ),
            vec![2]
        );
        let tool = tool_icon(
            super::super::icon::Icon::Pin.glyph(),
            State {
                active: true,
                focused: false,
            },
            Some(3u8),
        );
        assert_eq!(
            shot::click(
                tool,
                iced::Size::new(34.0, 34.0),
                iced::Point::new(17.0, 17.0)
            ),
            vec![3]
        );
    }
    themes::set(&SAPPHIRE);
}
