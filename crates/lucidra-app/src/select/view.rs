// SPDX-License-Identifier: GPL-3.0-or-later
//! What the selection draws outside the tiles (`design/canvas/LibrarySelection.dc.html`):
//! the mode bar in the page head, the action bar at the bottom centre, the day heads' words, the
//! rectangle's drag area, and the delete card (`docs/research/2026-12-17-local-delete-card.png`).
use iced::widget::{Space, button, container};
use iced::{Center, Element, Fill, Padding, Point};
use lucidra_kit::button::{self as kb, Kind};
use lucidra_kit::glass_words::{self as gw, Tone};
use lucidra_kit::text::{self, text};
use lucidra_kit::themes::c;
use lucidra_kit::tokens::{Role, radius};
use lucidra_kit::{chrome, dir, focus};

use super::update::Msg;
use crate::app::{Message, State};
use crate::i18n::{self, Strings};
use crate::library::Which;

fn sm(m: Msg) -> Message {
    Message::Select(m)
}

/// The action bar stands this far above the window's bottom edge.
const BAR_LIFT: f32 = 20.0;
/// The delete card's width, and how far above the window's bottom edge it stands as a share of the
/// window's height (the approved card, owner 2026-12-17: ~25 % above the bottom bar).
pub const CARD_W: f32 = 300.0;
pub const CONFIRM_LIFT: f32 = 0.15;

/// The page head's end while this grid is selecting: the hint, Select all and Done.
pub fn mode_bar<'a>(s: &'static Strings) -> Element<'a, Message> {
    // (both buttons as wide as the wider word: the board's 32 px buttons)
    let w = kb::dialog_width(&[s.sel_all, s.sel_done]);
    dir::row([
        text::sub(Role::NOTE, s.sel_hint).into(),
        kb::dialog(s.sel_all, w, Kind::Elevated, sm(Msg::All)),
        kb::dialog(s.sel_done, w, Kind::Accent, sm(Msg::Done)),
    ])
    .spacing(8)
    .align_y(Center)
    .into()
}

/// `normal` (the layout switch), or the mode bar while grid `which` is selecting.
pub fn head_end<'a>(
    state: &State,
    s: &'static Strings,
    which: Which,
    normal: impl FnOnce() -> Element<'a, Message>,
) -> Element<'a, Message> {
    match state.select.active_in(which) {
        true => mode_bar(s),
        false => normal(),
    }
}

/// The bar at the bottom centre while something is selected: "N selected · ♥ Favorite · Trash · ✕"
/// (what is not built yet is not shown, owner 2026-12-07).
pub fn action_bar<'a>(state: &'a State, s: &'static Strings) -> Element<'a, Message> {
    let sel = &state.select;
    if !sel.active() {
        return Space::new().into();
    }
    let fav = match state.selection_all_favorite() {
        true => s.sel_unfavorite,
        false => s.sel_favorite,
    };
    let count = text(Role::CTA, sel.label()).color(c().text);
    let bar = chrome::bar(vec![
        vec![container(count).padding([0.0, 8.0]).into()],
        vec![
            gw::word(fav, Tone::Plain, sm(Msg::Favorite)),
            gw::word(s.sel_trash, Tone::Danger, sm(Msg::Trash)),
        ],
        vec![gw::close(sm(Msg::Done))],
    ]);
    container(lucidra_kit::tooltip::tip(
        iced::widget::opaque(bar),
        s.sel_clear,
        iced::widget::tooltip::Position::Top,
    ))
    .width(Fill)
    .height(Fill)
    .center_x(Fill)
    .align_bottom(Fill)
    .padding(Padding::ZERO.bottom(BAR_LIFT))
    .into()
}

/// "· N selected" for a day header (empty when none of it is).
pub fn day_words(n: u32, s: &Strings) -> String {
    match n {
        0 => String::new(),
        n => format!(
            " · {}",
            i18n::fmt(s.sel_n, &[&crate::view::library::group(u64::from(n))])
        ),
    }
}

/// "Select day" (with part or none of the day selected) or "Deselect day" (with all of it).
pub fn day_link<'a>(sec: u32, n: u32, len: usize, s: &'static Strings) -> Element<'a, Message> {
    let all = n as usize >= len && len > 0;
    let (label, msg) = match all {
        true => (s.sel_day_off, sm(Msg::Day(sec, false))),
        false => (s.sel_day, sm(Msg::Day(sec, true))),
    };
    let word = text(Role::NOTE, label).color(c().accent);
    focus::press(
        button(word)
            .padding([2.0, 6.0])
            .style(|_, _| button::Style::default()),
        radius::CONTROL,
        Some(msg),
    )
    .into()
}

/// `content` (a grid's scroll area) with the rectangle drag over its empty space.
pub fn sweepable<'a>(
    state: &'a State,
    which: Which,
    content: impl Into<Element<'a, Message>>,
) -> Element<'a, Message> {
    let y = state.library.scroll.get(&which).map_or(0.0, |v| v.0);
    let rect = state.select.sweep.as_ref().map(|sw| {
        (
            Point::new(sw.from.x, sw.from.y - y),
            Point::new(sw.to.x, sw.to.y - y),
        )
    });
    lucidra_kit::drag::area(content, rect, |s| sm(Msg::Sweep(s)))
}
