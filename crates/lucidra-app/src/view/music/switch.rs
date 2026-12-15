// SPDX-License-Identifier: GPL-3.0-or-later
//! The pill at the head's end (AC-MV-1): Covers | Songs | Artists.
use iced::Element;
use lucidra_core::music_view::MusicView;

use crate::app::{Message, State};
use crate::i18n::Strings;
use crate::library::{self, Music};

pub fn pill<'a>(state: &'a State, s: &'static Strings) -> Element<'a, Message> {
    crate::lively::inline(
        state,
        crate::lively::Pick::MusicView,
        &[
            (MusicView::Covers, s.mu_covers),
            (MusicView::Songs, s.mu_songs),
            (MusicView::Artists, s.mu_artists),
        ],
        state.settings.library.music_view,
        |v| Message::Library(library::Msg::MusicPage(Music::View(v))),
    )
}
