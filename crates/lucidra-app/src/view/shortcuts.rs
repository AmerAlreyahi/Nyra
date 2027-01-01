// SPDX-License-Identifier: GPL-3.0-or-later
//! The shortcut sheet (`?`, PLAN.md §5.3): a small dialog listing what the shell answers to,
//! each action with its keys as keycaps (keys stay Latin and in this order in both directions).
use iced::widget::{Space, column, container};
use iced::{Center, Element, Fill};
use lucidra_kit::text::{self, sub};
use lucidra_kit::tokens::{Role, radius, size};
use lucidra_kit::{dir, keycap, modal};

use crate::app::{Message, State};
use crate::i18n::Strings;
use crate::settings_search::Words;

/// The sheet's width: the shell's keys and the player's side by side.
pub const WIDTH: f32 = 860.0;

pub fn view<'a>(state: &'a State, s: &'static Strings) -> Element<'a, Message> {
    // with an image open the sheet lists the Viewer's keys in the player's place (§10.3)
    let second = match state.viewer.shown {
        true => Group::Viewer,
        false => Group::Player,
    };
    let column_of = |group: Group| {
        column(
            rows(group, state.rtl(), s)
                .into_iter()
                .map(|(label, keys)| row(label, keys)),
        )
        .spacing(2)
        .width(Fill)
    };
    let list = dir::row([column_of(Group::General).into(), column_of(second).into()]).spacing(28);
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
        .style(|_| lucidra_kit::modal::card_style(radius::DRAWER))
        .into()
}

pub(crate) fn row<'a>(label: &'static str, keys: &[&'static str]) -> Element<'a, Message> {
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

/// The sheet's groups: the shell's keys, the player's, the Viewer's.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Group {
    General,
    Player,
    Viewer,
}

impl Group {
    /// The group's name (the Settings page's section head).
    pub fn title(self) -> Words {
        match self {
            Group::General => |s| s.settings_general,
            Group::Player => |s| s.settings_player,
            Group::Viewer => |s| s.settings_viewer,
        }
    }
}

/// A shortcut's keys: the same either way, or mirrored in a right-to-left view (the arrows as
/// seen: right to left, the back button is at the right).
#[derive(Debug, Clone, Copy)]
pub enum Keys {
    Same(&'static [&'static str]),
    /// (left to right, right to left).
    Mirrored(&'static [&'static str], &'static [&'static str]),
}

/// One row of the sheet.
#[derive(Debug, Clone, Copy)]
pub struct Shortcut {
    pub group: Group,
    pub label: Words,
    pub keys: Keys,
}

impl Shortcut {
    pub fn keys(&self, rtl: bool) -> &'static [&'static str] {
        match (self.keys, rtl) {
            (Keys::Same(k), _) | (Keys::Mirrored(k, _), false) | (Keys::Mirrored(_, k), true) => k,
        }
    }
}

const fn sc(group: Group, label: Words, keys: &'static [&'static str]) -> Shortcut {
    Shortcut {
        group,
        label,
        keys: Keys::Same(keys),
    }
}

const fn mirrored(
    group: Group,
    label: Words,
    ltr: &'static [&'static str],
    rtl: &'static [&'static str],
) -> Shortcut {
    Shortcut {
        group,
        label,
        keys: Keys::Mirrored(ltr, rtl),
    }
}

use Group::{General as G, Player as P, Viewer as V};

/// Every shortcut the sheet and Settings › Shortcuts list: the ONE source of both (and of the
/// Settings search's shortcut entries, `settings_search::SHORTCUTS`).
pub const SHEET: [Shortcut; 42] = [
    mirrored(G, |s| s.k_back, &["Alt", "←"], &["Alt", "→"]),
    mirrored(G, |s| s.k_forward, &["Alt", "→"], &["Alt", "←"]),
    sc(G, |s| s.k_sidebar, &["Ctrl", "B"]),
    sc(G, |s| s.k_search, &["Ctrl", "K"]),
    sc(G, |s| s.k_settings, &["Ctrl", ","]),
    sc(G, |s| s.k_music_view, &["Ctrl", "1 2 3"]),
    sc(G, |s| s.k_sheet, &["?"]),
    sc(G, |s| s.k_close, &["Esc"]),
    sc(P, |s| s.k_play, &["Space"]),
    sc(P, |s| s.k_seek, &["←", "→"]),
    sc(P, |s| s.k_track, &["N", "P"]),
    sc(P, |s| s.k_volume, &["↑", "↓"]),
    sc(P, |s| s.k_p_zoom, &["Ctrl", "Wheel"]),
    sc(P, |s| s.k_mute, &["M"]),
    sc(P, |s| s.k_shuffle, &["Alt", "S"]),
    sc(P, |s| s.k_repeat, &["Alt", "R"]),
    sc(P, |s| s.k_v_favorite, &["Ctrl", "D"]),
    sc(P, |s| s.v_trash, &["Del"]),
    sc(P, |s| s.k_open, &["Ctrl", "O"]),
    sc(P, |s| s.k_open_folder, &["Ctrl", "Shift", "O"]),
    sc(P, |s| s.k_queue, &["Q"]),
    sc(P, |s| s.k_queue_edit, &["Alt ↑↓", "Del"]),
    mirrored(V, |s| s.k_v_browse, &["←", "→"], &["→", "←"]),
    sc(V, |s| s.k_v_space, &["Space", "Shift Space"]),
    sc(V, |s| s.k_v_mouse, &["Mouse 4", "Mouse 5"]),
    sc(V, |s| s.k_v_ends, &["Home", "End"]),
    sc(V, |s| s.k_v_zoom, &["+", "−"]),
    sc(V, |s| s.k_v_fit, &["0", "Shift 0", "1"]),
    sc(V, |s| s.k_v_pan, &["←", "→", "↑", "↓"]),
    sc(V, |s| s.k_v_rotate, &["R", "Shift R"]),
    sc(V, |s| s.k_v_info, &["I"]),
    sc(V, |s| s.k_v_zen, &["Z", "H"]),
    sc(V, |s| s.k_v_fullscreen, &["F", "F11"]),
    sc(V, |s| s.k_v_slideshow, &["F5", "Space", "Esc"]),
    sc(V, |s| s.k_v_anim_play, &["Space"]),
    sc(V, |s| s.k_v_anim_prev, &["Shift Space"]),
    sc(V, |s| s.k_v_anim_step, &[",", "."]),
    sc(V, |s| s.k_v_favorite, &["Ctrl", "D"]),
    sc(V, |s| s.v_trash, &["Del"]),
    sc(V, |s| s.v_rename, &["F2"]),
    sc(V, |s| s.v_undo, &["Ctrl", "Z"]),
    sc(V, |s| s.k_open, &["Ctrl", "O"]),
];

/// The keys of the shell's shortcut named `label` (the sheet's own words), when it has one.
pub fn keys_for(label: &str, rtl: bool, s: &'static Strings) -> Option<&'static [&'static str]> {
    SHEET
        .iter()
        .find(|r| r.group == Group::General && (r.label)(s) == label)
        .map(|r| r.keys(rtl))
}

/// A group's rows as (label, keys) in a language and direction.
pub fn rows(
    group: Group,
    rtl: bool,
    s: &'static Strings,
) -> Vec<(&'static str, &'static [&'static str])> {
    (SHEET.iter().filter(|r| r.group == group))
        .map(|r| ((r.label)(s), r.keys(rtl)))
        .collect()
}

#[cfg(test)]
#[path = "shortcuts_tests.rs"]
mod tests;
