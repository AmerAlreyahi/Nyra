// SPDX-License-Identifier: GPL-3.0-or-later
//! The Months and Years levels' headings (docs/specs/timeline-zoom.md AC-TZ-2, AC-TZ-3): the month
//! and its count, or the year and its count; a press zooms into it.
use iced::widget::{container, mouse_area};
use iced::{Alignment, Element, Fill, Padding};
use lucidra_kit::dir;
use lucidra_kit::text;
use lucidra_kit::tokens::Role;

use super::shape::Grouping;
use crate::app::{Message, State};
use crate::i18n::Strings;
use crate::library::Ordered;
use crate::view::library::{civil, head_words, items, nth};

/// The words of a group: `December 2026` or `2026`, and `124 items`.
pub fn group_words(
    state: &State,
    ord: &Ordered,
    by: Grouping,
    sec: u32,
    s: &Strings,
) -> (String, String) {
    let n = items(ord.total(sec as usize) as usize, s);
    if let Some(h) = ord.heads.get(sec as usize) {
        return (head_words(h, state, s), n);
    }
    let day = ord.days.get(sec as usize).copied().unwrap_or(0);
    let (year, month, _) = civil(day);
    let head = match by {
        Grouping::Year => year.to_string(),
        _ => format!("{} {year}", nth(s.l_months, month as usize - 1)),
    };
    (head, n)
}

/// A month's or a year's heading row, `h` high; pressing it opens the next level at it.
pub fn group_head<'a>(
    state: &'a State,
    ord: &Ordered,
    by: Grouping,
    sec: u32,
    h: f32,
    s: &'static Strings,
) -> Element<'a, Message> {
    let (head, line) = group_words(state, ord, by, sec, s);
    let role = match by {
        Grouping::Year => Role::PAGE_TITLE,
        _ => Role::META_STRONG,
    };
    let row = container(
        dir::row([
            text::text(role, head).into(),
            text::sub(Role::NOTE, line).into(),
        ])
        .spacing(10)
        .align_y(Alignment::End),
    )
    .height(h)
    .width(Fill)
    .align_x(dir::start())
    .align_y(Alignment::End)
    .padding(Padding::ZERO.bottom(6));
    mouse_area(row)
        .on_press(Message::Zoom(super::Msg::Into(sec)))
        .interaction(iced::mouse::Interaction::Pointer)
        .into()
}
