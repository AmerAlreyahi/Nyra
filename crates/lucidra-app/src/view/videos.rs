// SPDX-License-Identifier: GPL-3.0-or-later
//! The Videos page (docs/specs/media-folders.md): the library's videos, newest first, in the
//! Timeline's grid by day with its year rail and layout switch (`LibraryVideos.dc.html` as far as
//! it is cheap: its Continue watching, Recently added and By folder sections come later). No
//! video in the library: an empty state that offers the Videos folder. Pure.
use iced::Element;
use iced::widget::responsive;
use lucidra_core::folders::Standard;
use lucidra_core::settings::GridLayout;
use lucidra_kit::icon::Icon;

use crate::app::{Message, State};
use crate::i18n::Strings;
use crate::library::{Msg, Which};
use crate::route::Route;

use super::library::{dated_grid, page as titled, waiting};

pub fn page<'a>(state: &'a State, s: &'static Strings) -> Element<'a, Message> {
    let lib = &state.library;
    let title = Route::Videos.title(s);
    if lib.loading() {
        return waiting(title);
    }
    if lib.videos.order.is_empty() {
        let empty = super::found::empty(
            state,
            s,
            super::found::Offer {
                glyph: Icon::Film,
                headline: s.v_empty_title,
                body: s.v_empty_body,
                kind: Some(Standard::Videos),
                other: Some((s.l_open_file, Message::Open)),
                hint: None,
            },
        );
        return titled(title, None, empty);
    }
    let mode = state.settings.library.layout;
    let switch = crate::lively::inline(
        state,
        crate::lively::Pick::Layout,
        &[
            (GridLayout::Justified, s.l_justified),
            (GridLayout::Square, s.l_square),
        ],
        mode,
        |l| Message::Library(Msg::Layout(l)),
    );
    let grid = responsive(move |size| dated_grid(state, s, size, mode, Which::Videos));
    titled(title, Some(switch), grid.into())
}
