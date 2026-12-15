// SPDX-License-Identifier: GPL-3.0-or-later
//! The window's parts that more than one section draws: a section's head and a pressable row
//! (a chip, a recent search, an action) with the one look for hover, the row ↑ / ↓ lit, and the
//! keyboard's focus.
use iced::font::Weight;
use iced::widget::{button, container};
use iced::{Border, Center, Color, Element, Length};
use lucidra_kit::focus;
use lucidra_kit::icon::{self, Icon};
use lucidra_kit::text;
use lucidra_kit::themes::c;
use lucidra_kit::tokens::Role;

use crate::app::Message;

/// A section's head: 13 px semibold, upper case, in the secondary colour.
pub(super) fn head<'a>(label: &str) -> Element<'a, Message> {
    text::text(role(13.0, Weight::Semibold), label.to_uppercase())
        .color(c().text_sub)
        .into()
}

pub(super) const fn role(size: f32, weight: Weight) -> Role {
    Role {
        size,
        weight,
        mono: false,
    }
}

/// A glyph of the icon font in `colour`.
pub(super) fn glyph<'a>(icon: Icon, px: f32, colour: Color) -> Element<'a, Message> {
    icon::icon(icon, px).color(colour).into()
}

/// What a pressable row looks like.
pub(super) struct Look {
    /// `Fill` for a list row, a chip is its own width.
    pub width: Length,
    pub height: Length,
    pub padding: [f32; 2],
    pub radius: f32,
    /// A chip's fill and edge (a list row has neither until hovered).
    pub chip: bool,
}

/// `content` as a pressable row sending `on_press`; `lit`: the row ↑ / ↓ is on (an accent edge,
/// the selection language of Settings).
pub(super) fn press<'a>(
    content: impl Into<Element<'a, Message>>,
    look: Look,
    lit: bool,
    on_press: Message,
) -> Element<'a, Message> {
    let Look {
        width,
        height,
        padding,
        radius,
        chip,
    } = look;
    // (a button puts its content at the top: a row of fixed height centres it)
    let content: Element<'a, Message> = match height {
        Length::Fixed(_) => container(content)
            .height(Length::Fill)
            .align_y(Center)
            .into(),
        _ => content.into(),
    };
    let b = button(content)
        .width(width)
        .height(height)
        .padding(padding)
        .style(move |_, status| {
            let hot = matches!(status, button::Status::Hovered | button::Status::Pressed);
            let fill = match (chip, hot) {
                (true, true) => Some(c().elevated_hover),
                (true, false) => Some(c().elevated),
                (false, true) => Some(c().hover),
                (false, false) => None,
            };
            let edge = match (lit, chip) {
                (true, _) => Some(c().accent),
                (false, true) => Some(c().divider),
                (false, false) => None,
            };
            button::Style {
                background: fill.map(Into::into),
                text_color: c().text,
                border: match edge {
                    Some(colour) => Border::default().rounded(radius).width(1).color(colour),
                    None => Border::default().rounded(radius),
                },
                ..button::Style::default()
            }
        });
    focus::press(b, radius, Some(on_press)).into()
}
