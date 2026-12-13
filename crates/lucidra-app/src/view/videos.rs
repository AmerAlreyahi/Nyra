// SPDX-License-Identifier: GPL-3.0-or-later
//! The Videos page (docs/specs/media-folders.md): the library's videos, newest first, in the
//! Timeline's grid by day with its year rail and layout switch (`LibraryVideos.dc.html` as far as
//! it is cheap: its Continue watching, Recently added and By folder sections come later). No
//! video in the library: an empty state that offers the Videos folder. Pure.
use iced::Element;
use iced::Fill;
use iced::widget::{Space, responsive};
use lucidra_core::folders::Standard;
use lucidra_core::settings::GridLayout;
use lucidra_kit::icon::Icon;

use crate::app::{Message, State};
use crate::i18n::Strings;
use crate::library::{Msg, Which};
use crate::route::Route;

use super::library::{Body, dated_grid, page as titled};

pub fn page<'a>(state: &'a State, s: &'static Strings) -> Element<'a, Message> {
    let lib = &state.library;
    let title = Route::Videos.title(s);
    let kind = Body::of_videos(lib);
    let mode = state.settings.library.layout;
    let switch = (kind == Body::Grid).then(|| {
        crate::lively::inline(
            state,
            crate::lively::Pick::Layout,
            &[
                (GridLayout::Justified, s.l_justified),
                (GridLayout::Square, s.l_square),
            ],
            mode,
            |l| Message::Library(Msg::Layout(l)),
        )
    });
    let content = move |k: &Body| -> Element<'a, Message> {
        match k {
            Body::Waiting => Space::new().width(Fill).height(Fill).into(),
            Body::Empty => super::found::empty(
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
            ),
            Body::Grid => {
                responsive(move |size| dated_grid(state, s, size, mode, Which::Videos)).into()
            }
        }
    };
    // (the empty state and the grid fade into each other; a state the last update has not seen
    // yet is drawn as it is)
    let body = match state.videos_body.value() == &kind {
        true => state.videos_body.view(state.now, content),
        false => content(&kind),
    };
    titled(title, switch, body)
}
