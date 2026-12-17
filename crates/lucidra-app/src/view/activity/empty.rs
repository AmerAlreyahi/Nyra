// SPDX-License-Identifier: GPL-3.0-or-later
//! The empty state (`pill-empty-open`): nothing is running, nothing to read: a bare accent check,
//! "All caught up" and when the library was last looked at (AC-ACT-5e), then the updater's line
//! with "Check now" (AC-ACT-4f).
use iced::widget::column;
use iced::{Center, Element, Fill};
use lucidra_kit::icon::{self, Icon};
use lucidra_kit::text;
use lucidra_kit::themes::c;
use lucidra_kit::tokens::Role;

use super::words::{ago, fmt};
use crate::app::{Message, State};
use crate::i18n::Strings;

pub fn view<'a>(state: &'a State, s: &'static Strings) -> Element<'a, Message> {
    let sub = match state.activity.checked {
        Some(at) => fmt(s.act_empty_sub, &[&ago(at, state.now, s)]),
        None => s.act_empty_ok.to_string(),
    };
    let top = column![
        icon::icon(Icon::Check, 40.0).color(c().accent),
        text::text(Role::CARD_HEADING, s.act_idle)
            .size(16.0)
            .color(c().text),
        text::own(Role::META, sub).color(c().text_sub),
    ]
    .spacing(8)
    .align_x(Center)
    .width(Fill)
    .padding([14.0, 0.0]);
    match super::updates::line(state, s, true) {
        Some(line) => column![top, line].spacing(10).width(Fill).into(),
        None => top.into(),
    }
}
