// SPDX-License-Identifier: GPL-3.0-or-later
//! The Music page while the library has no song: Recently played alone, or the empty state
//! (owner 2026-12-12: the songs last played, newest first, each with its cover, title, artist and
//! when it played; a click plays it again).
use iced::widget::column;
use iced::{Element, Fill, Padding};
use lucidra_kit::empty_state::{self, EmptyState};
use lucidra_kit::icon::Icon;
use lucidra_kit::text;
use lucidra_kit::themes::c;
use lucidra_kit::tokens::Role;

use super::rows;
use crate::app::{Message, State};
use crate::i18n::Strings;
use crate::route::Route;
use crate::view::library::{PAD_X, head_pad, section_words};

/// The room between two rows (the queue's).
const ROW_GAP: f32 = lucidra_kit::now_playing::ROW_GAP;

/// The page head and Recently played (or the empty state).
pub fn recent<'a>(state: &'a State, s: &'static Strings) -> Element<'a, Message> {
    let title = iced::widget::container(text::line(Role::PAGE, Route::Music.title(s), c().text))
        .width(Fill)
        .padding(head_pad());
    column![title, body(state, s)]
        .width(Fill)
        .height(Fill)
        .into()
}

/// Recently played under a page head (its heading and rows, or the empty state).
fn body<'a>(state: &'a State, s: &'static Strings) -> Element<'a, Message> {
    let list = &state.settings.player.recent;
    if list.is_empty() {
        return empty_state::placed(empty_state::empty_state(EmptyState {
            glyph: Icon::Music,
            headline: s.recent_empty,
            body: s.recent_empty_d,
            primary: Some((s.open_music, Message::Player(crate::player::Msg::OpenFiles))),
            secondary: None,
            keys: &["Ctrl", "O"],
        }));
    }
    let today = state.library.today;
    let items = list.iter().enumerate().map(|(i, r)| {
        // (a cover that has just arrived fades in over the plain tile: `THUMB_IN`)
        let cover = crate::covers::of_recent(&state.player, r, state.now);
        // ponytail: the day only ("Today", "Yesterday", a weekday, a date), in UTC like the
        // Timeline's sections; add the clock time once a local zone offset is read.
        let when = section_words(r.at.div_euclid(86_400), today, 0, s).0;
        rows::played(
            cover,
            &r.title,
            r.artist.as_deref().unwrap_or(s.unknown_artist),
            when,
            Message::PlayRecent(i),
        )
    });
    let rows = column(items).spacing(ROW_GAP).padding(Padding {
        top: 0.0,
        right: PAD_X - 12.0,
        bottom: 24.0,
        left: PAD_X - 12.0,
    });
    column![
        super::songs::heading(s.recently_played),
        // (the kit's scroll area: its bar on the end side, left in RTL)
        lucidra_kit::scroll::scroll(rows).width(Fill).height(Fill)
    ]
    .width(Fill)
    .height(Fill)
    .into()
}
