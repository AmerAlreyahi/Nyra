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
    let viewer = viewer_rows(state.rtl(), s);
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
        .style(|_| lucidra_kit::modal::card_style(radius::DRAWER))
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

/// The Viewer's keys (the sheet shows them in the player's place while an image is open).
type Rows = [(&'static str, &'static [&'static str]); 11];

fn viewer_rows(rtl: bool, s: &'static Strings) -> Rows {
    // (the arrows are statics per direction: the rows hold 'static slices)
    let browse: &'static [&'static str] = match rtl {
        false => &["←", "→"],
        true => &["→", "←"],
    };
    [
        (s.k_v_browse, browse),
        (s.k_v_space, &["Space", "Shift Space"]),
        (s.k_v_mouse, &["Mouse 4", "Mouse 5"]),
        (s.k_v_ends, &["Home", "End"]),
        (s.k_v_zoom, &["+", "−"]),
        (s.k_v_fit, &["0", "1"]),
        (s.k_v_rotate, &["R", "Shift R"]),
        (s.k_v_info, &["I"]),
        (s.k_v_zen, &["Z", "H"]),
        (s.k_v_fullscreen, &["F", "F11"]),
        (s.k_open, &["Ctrl", "O"]),
    ]
}

#[cfg(test)]
mod tests {
    /// AC-UXF-3 (review): the sheet lists every Viewer key: Space / Shift+Space, F11 and the
    /// mouse's Back / Forward.
    #[test]
    fn ac_uxf_3_the_sheet_lists_the_new_viewer_keys() {
        let rows = super::viewer_rows(false, crate::i18n::s());
        let keys = |label: &str| rows.iter().find(|r| r.0 == label).map(|r| r.1.to_vec());
        let s = crate::i18n::s();
        assert_eq!(keys(s.k_v_space), Some(vec!["Space", "Shift Space"]));
        assert_eq!(keys(s.k_v_mouse), Some(vec!["Mouse 4", "Mouse 5"]));
        assert_eq!(keys(s.k_v_fullscreen), Some(vec!["F", "F11"]));
    }
}
