// Ported from OpenCircle (https://github.com/AmerAlreyahi/OpenCircle), src/shared/kit/floating_card.rs. MIT License, Copyright (c) 2026 Amer Zuher Alreyahi — see LICENSES/MIT-OpenCircle.txt. Lucidra modifications: GPL-3.0-or-later.
//! Settings round 2: the floating card both the sidebar and the page sit on, over the window's
//! tone (`themes::window`): the `widget` fill, 18 px corners and no drawn shadow
//! (`arch_tests::no_drawn_shadows`). Polish 2026-12-07: it parts from the window by tone, not by
//! an outline; only where the tones are too close (Midnight OLED) a faint 7 % edge
//! (`themes::card_edge`).
use iced::widget::{Container, container};
use iced::{Border, Element};

use super::themes::c;
use super::tokens::settings::CARD_RADIUS;

/// `content` on the floating card; the caller sizes and pads it.
pub fn floating_card<'a, Message: 'a>(
    content: impl Into<Element<'a, Message>>,
) -> Container<'a, Message> {
    container(content).style(|_| card_style(CARD_RADIUS))
}

/// The floating card's look with `radius` corners: `widget`, and its edge only where its tone
/// does not part it from the window (`themes::card_edge`).
pub fn card_style(radius: f32) -> container::Style {
    let border = Border::default().rounded(radius);
    container::Style {
        background: Some(c().widget.into()),
        border,
        ..container::Style::default()
    }
}

/// The calm pane the cards float on: a window's body (or a dialog's, `radius` its corners) in `sidebar`, no rim (AC-UXF-10).
pub fn pane<'a, Message: 'a>(
    content: impl Into<Element<'a, Message>>,
    radius: f32,
) -> Container<'a, Message> {
    container(content).style(move |_| container::Style {
        background: Some(c().sidebar.into()),
        border: Border::default().rounded(radius),
        ..container::Style::default()
    })
}

#[cfg(test)]
mod tests {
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
}
