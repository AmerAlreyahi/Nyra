// SPDX-License-Identifier: GPL-3.0-or-later
//! The Favorites page (docs/specs/favorites.md, AC-FAV-2): the favourite photos and videos in the
//! Timeline's grid (its layout, zoom, tiles and year rail), newest first. Nothing marked yet: an
//! empty state that says how. Pure.
use iced::Element;
use lucidra_kit::empty_state::{self, EmptyState};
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
        Route::Favorites.title(s),
        Which::Favorites,
        Body::of_favorites(&state.library),
        &state.favorites_body,
        move || {
            empty_state::placed(empty_state::empty_state(EmptyState {
                glyph: Icon::Heart,
                headline: s.fav_empty_title,
                body: s.fav_empty_body,
                primary: Some((s.fav_go_timeline, Message::Go(Route::Timeline))),
                secondary: None,
                keys: &[],
            }))
        },
    )
}
