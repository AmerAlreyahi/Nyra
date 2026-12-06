// SPDX-License-Identifier: GPL-3.0-or-later
//! The shortcut sheet (`?`, PLAN.md §5.3): a small dialog listing what the shell answers to,
//! each action with its keys as keycaps (keys stay Latin and in this order in both directions).
use iced::widget::{Space, column, container};
use iced::{Border, Center, Element, Fill};
use lucidra_kit::text::{self, sub};
use lucidra_kit::themes::c;
use lucidra_kit::tokens::{Role, radius, size};
use lucidra_kit::{dir, keycap, modal};

use crate::app::{Message, State};
use crate::i18n::Strings;

/// The sheet's width: the shell's keys and the player's side by side.
pub const WIDTH: f32 = 860.0;

pub fn view<'a>(state: &'a State, s: &'static Strings) -> Element<'a, Message> {
    // the arrows as seen: right to left, the back button is at the right
    let (back, forward) = match state.rtl() {
        false => (["Alt", "←"], ["Alt", "→"]),
        true => (["Alt", "→"], ["Alt", "←"]),
    };
    let rows: [(&'static str, &[&'static str]); 7] = [
        (s.k_back, &back),
        (s.k_forward, &forward),
        (s.k_sidebar, &["Ctrl", "B"]),
        (s.k_search, &["Ctrl", "K"]),
        (s.k_settings, &["Ctrl", ","]),
        (s.k_sheet, &["?"]),
        (s.k_close, &["Esc"]),
    ];
    let player: [(&'static str, &[&'static str]); 11] = [
        (s.k_play, &["Space"]),
        (s.k_seek, &["←", "→"]),
        (s.k_track, &["N", "Shift N"]),
        (s.k_volume, &["↑", "↓"]),
        (s.k_mute, &["M"]),
        (s.k_shuffle, &["Alt", "S"]),
        (s.k_repeat, &["Alt", "R"]),
        (s.k_open, &["Ctrl", "O"]),
        (s.k_open_folder, &["Ctrl", "Shift", "O"]),
        (s.k_queue, &["Q"]),
        (s.k_queue_edit, &["Alt ↑↓", "Del"]),
    ];
    // with an image open the sheet lists the Viewer's keys in the player's place (§10.3)
    let (prev, next) = match state.rtl() {
        false => ("←", "→"),
        true => ("→", "←"),
    };
    let viewer: [(&'static str, &[&'static str]); 9] = [
        (s.k_v_browse, &[prev, next]),
        (s.k_v_ends, &["Home", "End"]),
        (s.k_v_zoom, &["+", "−"]),
        (s.k_v_fit, &["0", "1"]),
        (s.k_v_rotate, &["R", "Shift R"]),
        (s.k_v_info, &["I", "Shift I"]),
        (s.k_v_zen, &["Z"]),
        (s.k_v_fullscreen, &["F"]),
        (s.k_open, &["Ctrl", "O"]),
    ];
    let player: &[(&'static str, &[&'static str])] = match state.viewer.shown {
        true => &viewer,
        false => &player,
    };
    let column_of = |rows: &[(&'static str, &[&'static str])]| {
        column(rows.iter().map(|(label, keys)| row(label, keys)))
            .spacing(2)
            .width(Fill)
    };
    let list = dir::row([column_of(&rows).into(), column_of(player).into()]).spacing(28);
    let body = column![
        modal::header(
            s.shortcuts_title,
            Some(s.shortcuts_sub),
            Message::CloseModal
        ),
        Space::new().height(10),
        list,
    ]
    .padding([18.0, 20.0]);
    container(body)
        .width(WIDTH)
        .style(|_| container::Style {
            background: Some(c().widget.into()),
            border: Border::default()
                .rounded(radius::DRAWER)
                .width(1)
                .color(c().rim),
            ..container::Style::default()
        })
        .into()
}

fn row<'a>(label: &'static str, keys: &[&'static str]) -> Element<'a, Message> {
    let caps = keys.iter().map(|k| {
        let w = (text::width(k, text::size(Role::KEYCAP), text::font(Role::KEYCAP)) + 14.0)
            .ceil()
            .max(size::KEYCAP_H);
        container(keycap::keycap(*k)).width(w).into()
    });
    dir::row([
        sub(Role::ROW_TITLE, label).into(),
        Space::new().width(Fill).into(),
        iced::widget::Row::with_children(caps)
            .spacing(4)
            .align_y(Center)
            .into(),
    ])
    .align_y(Center)
    .height(36)
    .into()
}
