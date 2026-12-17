// SPDX-License-Identifier: GPL-3.0-or-later
//! The Activity card (AC-ACT-2, AC-ACT-3, AC-ACT-5): one glass card hung from the content card's
//! top-end corner, a fixed header and a body that scrolls when it is taller than the content card.
//! Its sections come in the order of the model: the indexing section, the notices history; with
//! none of them, the empty state. The updates section (a download, a restart) sits above indexing;
//! the updater's other states are one plain line under the sections (`updates.rs`).
use iced::widget::{column, container};
use iced::{Element, Length, Rectangle};
use lucidra_kit::icon::{self, Icon};
use lucidra_kit::themes::c;
use lucidra_kit::tokens::{Role, settings::CARD_RADIUS};
use lucidra_kit::{chrome, dir, scroll::scroll, text};

use crate::app::{Message, State};
use crate::i18n::Strings;

/// The Activity card's width, the empty state's, and the padding inside both.
pub const WIDTH: f32 = 440.0;
pub const EMPTY_WIDTH: f32 = 380.0;
/// The Storage card (v0.3, with sources: 500).
pub const WIDTH_STORAGE: f32 = 460.0;
pub const PAD: f32 = 20.0;

/// A glass card `width` wide (never wider than the content card) with `title` and `glyph` in its
/// header, `body` scrolling under it.
pub fn frame<'a>(
    glyph: Icon,
    title: &'a str,
    body: Element<'a, Message>,
    width: f32,
    content: Rectangle,
) -> Element<'a, Message> {
    let header = dir::row([
        icon::icon(glyph, 12.0).color(c().text_muted).into(),
        text::text(Role::META_STRONG, title)
            .color(c().text_muted)
            .into(),
    ])
    .spacing(8)
    .align_y(iced::Center);
    let inner = column![header, scroll(body).height(Length::Shrink)]
        .spacing(12)
        .width(Length::Fill)
        .align_x(dir::start());
    chrome::card(
        container(inner)
            .padding(PAD)
            .width(width.min(content.width))
            .max_height(content.height),
        CARD_RADIUS,
    )
}

/// The Activity card.
pub fn view<'a>(state: &'a State, s: &'static Strings, content: Rectangle) -> Element<'a, Message> {
    let a = &state.activity;
    let mut sections: Vec<Element<'a, Message>> = Vec::new();
    // (a download or a restart sits above everything: R1, `activity-C-both-open`)
    if let Some(u) = super::updates::section(state, s) {
        sections.push(u);
    }
    if let Some(i) = &a.indexing {
        sections.push(super::indexing::section_view(state, s, i));
    }
    if !a.notices.is_empty() {
        sections.push(super::history::view(state, s));
    }
    // (under the sections: the plain line of the updater's other states)
    if !sections.is_empty()
        && let Some(line) = super::updates::line(state, s, false)
    {
        sections.push(line);
    }
    let (body, width) = match sections.is_empty() {
        true => (super::empty::view(state, s), EMPTY_WIDTH),
        false => (
            column(sections)
                .spacing(18)
                .width(Length::Fill)
                .align_x(dir::start())
                .into(),
            WIDTH,
        ),
    };
    frame(Icon::Pulse, s.act_title, body, width, content)
}
