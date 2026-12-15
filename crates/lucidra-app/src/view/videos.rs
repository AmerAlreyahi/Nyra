// SPDX-License-Identifier: GPL-3.0-or-later
//! The Videos page (docs/specs/media-folders.md): the library's videos, newest first, in the
//! Timeline's grid by day with its year rail and layout switch (`LibraryVideos.dc.html` as far as
//! it is cheap: its Continue watching, Recently added and By folder sections come later). No
//! video in the library: an empty state that offers the Videos folder. Pure.
use iced::Element;
use lucidra_core::folders::Standard;
use lucidra_kit::icon::Icon;

use crate::app::{Message, State};
use crate::i18n::Strings;
use crate::library::Which;
use crate::route::Route;

use super::library::{Body, dated_page};

pub fn page<'a>(state: &'a State, s: &'static Strings) -> Element<'a, Message> {
    dated_page(
        state,
        s,
        Route::Videos.title(s),
        Which::Videos,
        Body::of_videos(&state.library),
        &state.videos_body,
        move || {
            super::found::empty(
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
            )
        },
    )
}
