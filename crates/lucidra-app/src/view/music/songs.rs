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
use crate::music_filter::Field;
use crate::view::library::{PAD_X, duration};

/// The room between two rows (the queue's).
const ROW_GAP: f32 = lucidra_kit::now_playing::ROW_GAP;
/// The header row's height.
const HEAD_H: f32 = 28.0;

/// The Songs view: the heading, the sortable header and the list.
pub fn view<'a>(state: &'a State, s: &'static Strings) -> Element<'a, Message> {
    // (one playlist alone: the list is it)
    let mut lists = state.library.music.filter.of(Field::Playlist);
    let title = match (lists.next(), lists.next()) {
        (Some(one), None) => one,
        _ if state.library.music.filter.hearts => s.favorites,
        _ => s.mu_all_songs,
    };
    column![
        crate::view::cd::fixed(state, s),
        heading(title),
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

/// The column headers, each exactly over its column in the rows (owner, 2026-12-15, board B):
/// one "Title · Artist" button starting at the x of the rows' title text (after the cover's room),
/// which cycles title up, title down, artist up, artist down and shows which is on; Album over
/// the album column; Time at the end over the times.
fn header<'a>(sort: SongsSort, s: &'static Strings) -> Element<'a, Message> {
    let tab = |label: String, on: bool, msg: Message| -> Element<'a, Message> {
        button(text::own(Role::META, label))
            .padding([4.0, 0.0])
            .style(move |_, status| {
                let hot = on || matches!(status, button::Status::Hovered | button::Status::Pressed);
                button::Style {
                    text_color: match (on, hot) {
                        (true, _) => c().accent,
                        (false, true) => c().text,
                        _ => c().text_sub,
                    },
                    ..button::Style::default()
                }
            })
            .on_press(msg)
            .into()
    };
    let go = |col: SongCol| Message::Library(library::Msg::MusicPage(Music::Sort(col)));
    let arrow = |col: SongCol| match (sort.col == Some(col), sort.desc) {
        (false, _) => "",
        (true, false) => " ↑",
        (true, true) => " ↓",
    };
    let words = tab(
        format!(
            "{}{} · {}{}",
            s.mu_title,
            arrow(SongCol::Title),
            s.mu_artist,
            arrow(SongCol::Artist)
        ),
        matches!(sort.col, Some(SongCol::Title | SongCol::Artist)),
        Message::Library(library::Msg::MusicPage(Music::SortWords)),
    );
    let album = tab(
        format!("{}{}", s.mu_album, arrow(SongCol::Album)),
        sort.col == Some(SongCol::Album),
        go(SongCol::Album),
    );
    let time = tab(
        format!("{}{}", s.mu_time, arrow(SongCol::Time)),
        sort.col == Some(SongCol::Time),
        go(SongCol::Time),
    );
    // (the rows: 12 spacing; the cover's 40 before the words, the album's, the heart's and the time's widths;
    // the list's `PAD_X - 12` plus the row's 12 is `PAD_X` at both ends)
    dir::row([
        Space::new().width(40.0).into(),
        container(words).width(Fill).align_x(dir::start()).into(),
        container(album)
            .width(lines::ALBUM_W)
            .align_x(dir::start())
            .into(),
        Space::new().width(lines::HEART_W).into(),
        container(time)
            .width(lines::TIME_W)
            .align_x(dir::end())
            .into(),
    ])
    .spacing(12)
    .height(HEAD_H)
    .padding(Padding {
        top: 0.0,
        right: PAD_X,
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
                (
                    it.favorite,
                    Message::Library(library::Msg::Favorite(cat.item_id(song.item), !it.favorite)),
                ),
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
