// Ported from OpenCircle (https://github.com/AmerAlreyahi/OpenCircle), src/shared/kit/floating_card.rs. MIT License, Copyright (c) 2026 Amer Zuher Alreyahi — see LICENSES/MIT-OpenCircle.txt. Lucidra modifications: GPL-3.0-or-later.
//! Settings round 2: the floating card both the sidebar and the page sit on, over the window's
//! tone (`themes::window`): the `widget` fill, 18 px corners and no drawn shadow
//! (`arch_tests::no_drawn_shadows`). Polish 2026-12-07: it parts from the window by tone, not by
//! an outline; no card has an edge in any theme (AC-UXF-10; OLED parts by spacing, AC-OLED-4).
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
#[path = "floating_card_tests.rs"]
mod tests;
