// SPDX-License-Identifier: GPL-3.0-or-later
//! The words and the round ✕ a glass bar or toast carries (the selection's action bar, the Undo
//! toast: `design/canvas/LibrarySelection.dc.html`, `docs/research/2026-12-17-undo-stack-mock-
//! v3.png`): a transparent capsule with a label, lighter under the pointer, in the colour of its
//! tone; never a tile behind an icon. One focus stop each.
use iced::widget::{Space, button, container};
use iced::{Border, Center, Element};

use super::icon::{Icon, icon};
use super::scale::len;
use super::text::{font, text};
use super::themes::c;
use super::tokens::{Role, fixed, radius};

/// What a label says by its colour.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    /// The bar's own text colour.
    Plain,
    /// Bold, the bar's text colour (the toast's "Undo all").
    Strong,
    /// A destructive action (Trash).
    Danger,
}

/// The height of a word button (the board's 36 px).
pub const H: f32 = 36.0;

/// A label button, `H` tall, padded 12 px.
pub fn word<'a, M: Clone + 'a>(label: &'a str, tone: Tone, on_press: M) -> Element<'a, M> {
    let ink = match tone {
        Tone::Danger => fixed::DANGER,
        _ => c().text,
    };
    let role = match tone {
        Tone::Strong => Role::CTA,
        _ => Role::CONTROL,
    };
    let label = text(role, label)
        .font(font(role))
        .color(ink)
        .wrapping(iced::widget::text::Wrapping::None);
    super::focus::press(
        button(container(label).center_y(len(H)).padding([0.0, len(12.0)]))
            .padding(0.0)
            .style(|_, status| button::Style {
                background: match status {
                    button::Status::Hovered | button::Status::Pressed => Some(c().hover.into()),
                    _ => None,
                },
                border: Border::default().rounded(len(H) / 2.0),
                ..button::Style::default()
            }),
        len(H) / 2.0,
        Some(on_press),
    )
    .into()
}

/// A round ✕ (the board's 34 px, `elevated` fill): closes a bar or a toast.
pub fn close<'a, M: Clone + 'a>(on_press: M) -> Element<'a, M> {
    let side = 34.0;
    super::focus::press(
        button(
            container(icon(Icon::Close, 13.0).color(c().text))
                .center(len(side)),
        )
        .padding(0.0)
        .style(move |_, status| button::Style {
            background: Some(match status {
                button::Status::Hovered | button::Status::Pressed => c().elevated_hover.into(),
                _ => c().elevated.into(),
            }),
            border: Border::default().rounded(len(side) / 2.0),
            ..button::Style::default()
        }),
        radius::FULL,
        Some(on_press),
    )
    .into()
}

/// A bare ✕ (no fill; the toast's, parted by a divider).
pub fn close_bare<'a, M: Clone + 'a>(on_press: M) -> Element<'a, M> {
    super::focus::press(
        button(container(icon(Icon::Close, 12.0).color(c().text_sub)).center(len(28.0)))
            .padding(0.0)
            .style(|_, status| button::Style {
                background: match status {
                    button::Status::Hovered | button::Status::Pressed => Some(c().hover.into()),
                    _ => None,
                },
                border: Border::default().rounded(14.0),
                ..button::Style::default()
            }),
        14.0,
        Some(on_press),
    )
    .into()
}

/// A little plate of `h` px under a stacked toast, `alpha` of the surface (the plates peeking
/// above it, variant 1): inert, no content.
pub fn plate<'a, M: 'a>(w: f32, h: f32, alpha: f32) -> Element<'a, M> {
    container(Space::new().width(w).height(h))
        .style(move |_| container::Style {
            background: Some(c().text.scale_alpha(alpha).into()),
            border: Border::default().rounded(h / 2.0),
            ..container::Style::default()
        })
        .align_y(Center)
        .into()
}
