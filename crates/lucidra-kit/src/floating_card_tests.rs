// Ported from OpenCircle (https://github.com/AmerAlreyahi/OpenCircle), src/shared/kit/floating_card.rs. MIT License, Copyright (c) 2026 Amer Zuher Alreyahi — see LICENSES/MIT-OpenCircle.txt. Lucidra modifications: GPL-3.0-or-later.
use super::*;
use crate::testing::shot;
use crate::themes::{self, THEMES};

/// AC-UXF-10: a pane and a dialog card have no outline in any theme: the outermost row of
/// pixels is the fill, as the row just inside it.
#[test]
fn ac_uxf_10_panes_and_dialog_cards_have_no_edge_in_any_theme() {
    for t in THEMES {
        themes::set(t);
        let (w, h) = (80usize, 60usize);
        let view: Element<'_, ()> = pane(
            iced::widget::Space::new()
                .width(iced::Fill)
                .height(iced::Fill),
            12.0,
        )
        .width(w as f32)
        .height(h as f32)
        .into();
        let px = shot::render(view, w as u32, h as u32);
        let at = |x: usize, y: usize| &px[(y * w + x) * 4..(y * w + x) * 4 + 4];
        assert_eq!(at(w / 2, 0), at(w / 2, 4), "{}: pane edge", t.id);
        assert_eq!(at(0, h / 2), at(4, h / 2), "{}: pane edge", t.id);
        let card = crate::modal::card_style(12.0);
        assert_eq!(card.border.width, 0.0, "{}: dialog card", t.id);
        assert!(themes::card_edge().is_none() && themes::dialog_edge().is_none());
        assert!(themes::contrast(themes::window(), t.c.widget) >= themes::tone::PARTS);
    }
    themes::set(&themes::SAPPHIRE);
}
