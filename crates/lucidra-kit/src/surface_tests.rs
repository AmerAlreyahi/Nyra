// Ported from OpenCircle (https://github.com/AmerAlreyahi/OpenCircle), src/shared/kit/surface.rs. MIT License, Copyright (c) 2026 Amer Zuher Alreyahi — see LICENSES/MIT-OpenCircle.txt. Lucidra modifications: GPL-3.0-or-later.
use super::*;
use crate::testing::shot;
use crate::themes::{DAYLIGHT, SAPPHIRE};

/// Owner 2026-11-27: a tray's joined edge has small corners (it sits flush on its neighbour),
/// the other edge stays round.
#[test]
fn a_joined_tray_squares_the_corners_on_the_joined_edge() {
    let corner_filled = |join: Join, top: bool| {
        let v: Element<'_, ()> = tray(
            false,
            26.0,
            join,
            iced::widget::Space::new().width(120).height(52),
        )
        .into();
        let px = shot::render(v, 120, 52);
        let y = if top { 3 } else { 48 };
        // a pixel just inside the left edge: tray fill when the corner is small, background when round
        let i = ((y * 120 + 3) * 4) as usize;
        px[i..i + 3] != themes::c().bg.into_rgba8()[..3]
    };
    assert!(corner_filled(Join::Below, false) && !corner_filled(Join::Below, true));
    assert!(corner_filled(Join::Above, true) && !corner_filled(Join::Above, false));
    assert!(!corner_filled(Join::None, true) && !corner_filled(Join::None, false));
}

#[test]
fn style_e_tray_and_segment_render_two_distinct_tones() {
    for theme in [&SAPPHIRE, &DAYLIGHT] {
        themes::set(theme);
        let view: Container<'_, ()> = tray(
            false,
            radius::FULL,
            Join::None,
            segment_row([super::super::text::text(Role::CONTROL, "Action").into()]),
        )
        .padding([len(widget_e::TRAY_PAD_Y), len(widget_e::TRAY_PAD_X)]);
        let px = shot::render(view.into(), 140, 48);
        let has = |col: Color| {
            let target = col.into_rgba8();
            px.as_chunks::<4>().0.iter().any(|p| {
                p[0].abs_diff(target[0]) <= 3
                    && p[1].abs_diff(target[1]) <= 3
                    && p[2].abs_diff(target[2]) <= 3
            })
        };
        assert!(has(theme.c.track), "{}: tray track missing", theme.id);
        assert!(has(theme.c.widget), "{}: segment widget missing", theme.id);
    }
    themes::set(&SAPPHIRE);
}
