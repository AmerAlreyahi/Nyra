// SPDX-License-Identifier: GPL-3.0-or-later
//! The Songs view (AC-MV-3): today's list, the virtualised rows (only the rows on screen and a
//! screen around them are built; 10,000 songs cost what 40 do), under a header row whose columns
//! (Title, Artist, Album, Time) sort the list on a click and reverse on another.
use iced::widget::{Space, button, column, container, responsive};
use iced::{Element, Fill, Padding, Size};
use lucidra_core::music_view::{SongCol, SongsSort};
use lucidra_kit::themes::c;
use lucidra_kit::tokens::Role;
use lucidra_kit::{dir, text};

use super::rows as lines;
use crate::app::{Message, State};
use crate::i18n::Strings;
use crate::library::{self, Music, songs};
use crate::view::library::{PAD_X, duration};

/// The room between two rows (the queue's).
const ROW_GAP: f32 = lucidra_kit::now_playing::ROW_GAP;
/// The header row's height.
const HEAD_H: f32 = 28.0;

/// The Songs view: the heading, the sortable header and the list.
pub fn view<'a>(state: &'a State, s: &'static Strings) -> Element<'a, Message> {
    column![
        heading(s.mu_all_songs),
        header(state.settings.library.songs_sort, s),
        responsive(move |size| list(state, s, size))
    ]
    .width(Fill)
    .height(Fill)
    .into()
}

/// A section heading (the Timeline's `PAGE_TITLE`).
pub fn heading<'a>(label: &'a str) -> Element<'a, Message> {
    container(text::text(Role::PAGE_TITLE, label))
        .width(Fill)
        .align_x(dir::start())
        .padding(Padding {
            top: 0.0,
            right: PAD_X,
            bottom: 12.0,
            left: PAD_X,
        })
        .into()
}

/// The column headers: over the cover's room, then Title and Artist (the words' column), Album
/// and Time over theirs.
fn header<'a>(sort: SongsSort, s: &'static Strings) -> Element<'a, Message> {
    let col = |label: &'static str, col: SongCol| -> Element<'a, Message> {
        let on = sort.col == Some(col);
        let arrow = match (on, sort.desc) {
            (false, _) => "",
            (true, false) => " ↑",
            (true, true) => " ↓",
        };
        button(text::own(Role::META, format!("{label}{arrow}")))
            .padding([4.0, 6.0])
            .style(move |_, status| {
                let hot = on || matches!(status, button::Status::Hovered | button::Status::Pressed);
                button::Style {
                    text_color: if hot { c().text } else { c().text_sub },
                    background: matches!(status, button::Status::Hovered | button::Status::Pressed)
                        .then(|| c().hover.into()),
                    border: iced::Border::default().rounded(6),
                    ..button::Style::default()
                }
            })
            .on_press(Message::Library(library::Msg::MusicPage(Music::Sort(col))))
            .into()
    };
    let words = dir::row([
        col(s.mu_title, SongCol::Title),
        col(s.mu_artist, SongCol::Artist),
    ])
    .spacing(4)
    .width(Fill);
    let album = container(col(s.mu_album, SongCol::Album)).width(lines::ALBUM_W);
    let time = container(col(s.mu_time, SongCol::Time))
        .width(lines::TIME_W + 12.0)
        .align_x(dir::end());
    // (the rows' own padding: 12 inside the list's PAD_X - 12; the cover's 40 and gap 12)
    dir::row([
        Space::new().width(40.0 + 12.0 - 6.0).into(),
        words.into(),
        album.into(),
        time.into(),
    ])
    .spacing(12)
    .height(HEAD_H)
    .padding(Padding {
        top: 0.0,
        right: PAD_X - 6.0,
        bottom: 4.0,
        left: PAD_X,
    })
    .into()
}

/// The song list in an area `size` high.
fn list<'a>(state: &'a State, s: &'static Strings, size: Size) -> Element<'a, Message> {
    let lib = &state.library;
    let Some(cat) = lib.catalog.as_ref() else {
        return Space::new().into();
    };
    let sort = state.settings.library.songs_sort;
    let pitch = songs::PITCH;
    let rows = lib.rows(sort);
    let n = rows.len();
    let bottom = state.clearance().max(24.0);
    let win = songs::window(lib.songs_scroll.0, size.height, n, bottom);
    let (first, last) = (win.built.start, win.built.end);
    let mut col = column![Space::new().height(first as f32 * pitch)]
        .spacing(0)
        .width(Fill);
    for at in first..last {
        let Some(song) = rows.song(at).and_then(|i| cat.songs.get(i)) else {
            continue;
        };
        let Some(it) = cat.items.get(song.item as usize) else {
            continue;
        };
        let name = it.name.to_string_lossy();
        let title = song
            .title
            .as_deref()
            .map_or_else(|| name.into_owned(), str::to_string);
        let len = match it.duration_ms {
            0 => String::new(),
            ms => duration(ms),
        };
        col = col.push(
            container(lines::song(
                crate::covers::of_song(lib, &it.id),
                title,
                song.artist.as_deref().unwrap_or(s.unknown_artist),
                song.album.as_deref().unwrap_or(""),
                len,
                Message::Library(library::Msg::PlaySong(at as u32, it.id)),
            ))
            .padding(Padding::ZERO.bottom(ROW_GAP)),
        );
    }
    col = col.push(Space::new().height((n - last) as f32 * pitch + bottom));
    let list = container(col).padding(Padding {
        top: 0.0,
        right: PAD_X - 12.0,
        bottom: 0.0,
        left: PAD_X - 12.0,
    });
    lucidra_kit::scroll::scroll(list)
        .id(library::SONGS_ID)
        .on_scroll(|v| {
            Message::Library(library::Msg::SongsScrolled(
                v.absolute_offset().y,
                v.bounds().height,
            ))
        })
        .width(Fill)
        .height(Fill)
        .into()
}
