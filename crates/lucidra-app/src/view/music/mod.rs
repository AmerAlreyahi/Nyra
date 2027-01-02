// SPDX-License-Identifier: GPL-3.0-or-later
//! The Music page (docs/specs/music-views.md): three views of the library, switched by a pill at
//! the head's end and by Ctrl+1 / 2 / 3, one file per part:
//! `covers` (shelves and the album grid), `songs` (the list with sortable headers), `artists`
//! (round pictures), `detail` (one album or artist), `tile` (the picture tile with the calm
//! hover), `rows` (a song's row and the recent row, shared), `recent` (the page while the library
//! has no song), `switch` (the pill), `slot` (where the filter chips
//! of docs/specs/music-filters.md go). Pure: no IO, no clock (the day is the library's `today`).
use iced::widget::column;
use iced::{Element, Fill};
use lucidra_core::music_view::MusicView;
use lucidra_kit::empty_state::{self, EmptyState};
use lucidra_kit::icon::Icon;

use crate::app::{Message, State};
use crate::i18n::Strings;
use crate::route::Route;

mod artists;
pub(in crate::view) mod covers;
pub(super) mod detail;
mod filters;
mod recent;
pub(super) mod rows;
mod songs;
mod switch;
mod tile;

pub use recent::recent;

/// The Music page: the chosen view with the library's songs, Recently played alone while the
/// library has no song, the empty state when nothing was played either.
pub fn page<'a>(state: &'a State, s: &'static Strings) -> Element<'a, Message> {
    let lib = &state.library;
    let title = Route::Music.title(s);
    let songs = lib.catalog.as_ref().map_or(0, |c| c.songs.len());
    let end = match songs {
        0 => super::link::open_button(s),
        _ => super::link::beside(switch::pill(state, s), s),
    };
    // (an audio CD's page stands in the library's place, whether there is one or not)
    if let Some(disc) = state.cds.shown() {
        return super::library::page(title, Some(end), super::cd::page(state, disc, s));
    }
    if songs == 0 {
        if state.recent_shown().is_empty() && lib.cds == 0 {
            if lib.loading() {
                return super::library::waiting(title);
            }
            let empty = super::found::empty(
                state,
                s,
                super::found::Offer {
                    glyph: Icon::Music,
                    headline: s.mu_empty_title,
                    body: s.mu_empty_body,
                    kind: Some(lucidra_core::folders::Standard::Music),
                    other: Some((s.open_music, Message::Player(crate::player::Msg::OpenFiles))),
                    hint: None,
                },
            );
            let open = super::link::open_button(s);
            return super::library::page(title, Some(open), empty);
        }
        return recent(state, s);
    }
    let body = match (lib.detail, state.settings.library.music_view) {
        (Some(d), _) => detail::view(state, s, d),
        (None, MusicView::Covers) => covers::view(state, s),
        (None, MusicView::Songs) => songs::view(state, s),
        (None, MusicView::Artists) => artists::view(state, s),
    };
    // (the filter's chips sit under the title over every view; its checklist and suggestions hang
    // over the page; a filter that lets no song through replaces the views, not an album's page)
    let body = match lib.detail.is_none() && lib.music_shown().is_empty() {
        true => no_match(s),
        false => body,
    };
    let body = column![filters::bar(state, s), body]
        .width(Fill)
        .height(Fill);
    let page = super::library::page(title, Some(end), body.into());
    filters::with_panels(state, s, page)
}

/// The filter lets no song through: say so, with the way back.
fn no_match<'a>(s: &'static Strings) -> Element<'a, Message> {
    empty_state::placed(empty_state::empty_state(EmptyState {
        glyph: Icon::Music,
        headline: s.mf_no_match,
        body: s.sr_zero_hint,
        primary: Some((
            s.mf_clear_all,
            Message::Library(crate::library::Msg::Music(crate::music_filter::Msg::Clear)),
        )),
        secondary: None,
        keys: &[],
    }))
}
