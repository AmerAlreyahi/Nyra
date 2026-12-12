// SPDX-License-Identifier: GPL-3.0-or-later
//! The Music page until the music library exists: **Recently played** (owner 2026-12-12), the
//! songs last played, newest first, each with its cover, title, artist and when it played; a
//! click plays it again. Nothing played yet: an empty state. Pure: no IO, no clock (the day is
//! the library's `today`).
//!
//! No design board draws this page: it is the content card's page head, a section heading and
//! the queue's row look (52 px rows, 40 px art), kept minimal (see docs/specs/music-recent.md).
use iced::widget::{Space, button, column, container};
use iced::{Border, Center, Element, Fill, Padding};
use lucidra_kit::empty_state::{self, EmptyState};
use lucidra_kit::icon::Icon;
use lucidra_kit::now_playing;
use lucidra_kit::themes::c;
use lucidra_kit::tokens::{Role, player as p, radius};
use lucidra_kit::{dir, focus, text};

use crate::app::{Message, State};
use crate::i18n::Strings;
use crate::player::Msg;
use crate::route::Route;

use super::library::{PAD_X, head_pad, section_words};

/// The room between two rows (the queue's).
const ROW_GAP: f32 = now_playing::ROW_GAP;

/// The Music page's content: the page head and Recently played (or the empty state).
pub fn recent<'a>(state: &'a State, s: &'static Strings) -> Element<'a, Message> {
    let title = container(text::line(Role::PAGE, Route::Music.title(s), c().text))
        .width(Fill)
        .padding(head_pad());
    let list = &state.settings.player.recent;
    if list.is_empty() {
        let empty = empty_state::placed(empty_state::empty_state(EmptyState {
            glyph: Icon::Music,
            headline: s.recent_empty,
            body: s.recent_empty_d,
            primary: Some((s.open_music, Message::Player(Msg::OpenFiles))),
            secondary: None,
            keys: &["Ctrl", "O"],
        }));
        return column![title, empty].width(Fill).height(Fill).into();
    }
    let today = state.library.today;
    let rows = list.iter().enumerate().map(|(i, r)| {
        let art = (r.cover_key.as_deref())
            .and_then(|k| state.player.row_art(k))
            .map(|a| a.row.clone());
        // ponytail: the day only ("Today", "Yesterday", a weekday, a date), in UTC like the
        // Timeline's sections; add the clock time once a local zone offset is read.
        let when = section_words(r.at.div_euclid(86_400), today, 0, s).0;
        row(
            i,
            art,
            &r.title,
            r.artist.as_deref().unwrap_or(s.unknown_artist),
            when,
        )
    });
    let rows = column(rows).spacing(ROW_GAP).padding(Padding {
        top: 0.0,
        right: PAD_X - 12.0,
        bottom: 24.0,
        left: PAD_X - 12.0,
    });
    let heading = container(text::text(Role::PAGE_TITLE, s.recently_played))
        .width(Fill)
        .align_x(dir::start())
        .padding(Padding {
            top: 0.0,
            right: PAD_X,
            bottom: 12.0,
            left: PAD_X,
        });
    column![
        title,
        heading,
        // (the kit's scroll area: its bar on the end side, left in RTL)
        lucidra_kit::scroll::scroll(rows).width(Fill).height(Fill)
    ]
    .width(Fill)
    .height(Fill)
    .into()
}

/// One row (the queue's look: 52 high, 40 px art, title over artist), when it played at the end.
fn row<'a>(
    i: usize,
    art: Option<iced::widget::image::Handle>,
    title: &'a str,
    artist: &'a str,
    when: String,
) -> Element<'a, Message> {
    let start = dir::start();
    let line = |role: Role, s: &'a str, colour: iced::Color| {
        container(
            text::own(role, s)
                .color(colour)
                .wrapping(iced::widget::text::Wrapping::None),
        )
        .width(Fill)
        .align_x(start)
        .clip(true)
    };
    let words = column![
        line(Role::ROW_TITLE, title, c().text),
        line(Role::META, artist, c().text_sub),
    ]
    .spacing(2)
    .width(Fill);
    let content = dir::row([
        now_playing::art(art, p::QUEUE_ART, radius::MENU_ITEM),
        words.into(),
        text::sub(Role::META, when).into(),
        Space::new().width(0).into(),
    ])
    .spacing(12)
    .align_y(Center)
    .padding([0.0, 12.0]);
    let corner = lucidra_kit::scale::half(radius::TRACK);
    let b = button(container(content).center_y(Fill))
        .width(Fill)
        .height(p::QUEUE_ROW)
        .padding(0)
        .style(move |_, status| {
            let hot = matches!(status, button::Status::Hovered | button::Status::Pressed);
            button::Style {
                background: hot.then(|| c().hover.into()),
                text_color: c().text,
                border: Border::default().rounded(corner),
                ..button::Style::default()
            }
        });
    focus::press(b, corner, Some(Message::PlayRecent(i))).into()
}
