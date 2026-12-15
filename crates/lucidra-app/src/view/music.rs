// SPDX-License-Identifier: GPL-3.0-or-later
//! The Music page: **All songs** from the library (docs/specs/media-folders.md; title, artist,
//! album and length from the catalog, a click plays from that song) and **Recently played**
//! (owner 2026-12-12: the songs last played, newest first, each with its cover, title, artist and
//! when it played; a click plays it again), switched at the head's end like the
//! `LibraryMusic.dc.html` board's tabs. No songs in the library: Recently played alone, or, with
//! nothing played either, an empty state that offers the Music folder. Pure: no IO, no clock
//! (the day is the library's `today`).
//!
//! The rows are the queue's look (52 px rows, 40 px art), kept minimal (docs/specs/music-recent.md,
//! docs/specs/media-folders.md list the differences from the board).
mod filters;

use iced::widget::{Space, button, column, container, responsive};
use iced::{Border, Center, Element, Fill, Padding, Size};
use lucidra_kit::empty_state::{self, EmptyState};
use lucidra_kit::icon::Icon;
use lucidra_kit::now_playing;
use lucidra_kit::themes::c;
use lucidra_kit::tokens::{Role, player as p, radius};
use lucidra_kit::{dir, focus, text};

use crate::app::{Message, State};
use crate::covers::Cover;
use crate::i18n::Strings;
use crate::library::{self, MusicTab, songs};
use crate::player::Msg;
use crate::route::Route;

use super::library::{PAD_X, duration, head_pad, section_words};

/// The room between two rows (the queue's).
const ROW_GAP: f32 = now_playing::ROW_GAP;

/// The album column's width in All songs.
const ALBUM_W: f32 = 220.0;

/// The Music page: All songs and Recently played (the switch), Recently played alone while the
/// library has no song, the empty state when nothing was played either.
pub fn page<'a>(state: &'a State, s: &'static Strings) -> Element<'a, Message> {
    let lib = &state.library;
    let title = Route::Music.title(s);
    let songs = lib.catalog.as_ref().map_or(0, |c| c.songs.len());
    if songs == 0 {
        if state.settings.player.recent.is_empty() {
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
                    other: Some((s.open_music, Message::Player(Msg::OpenFiles))),
                    hint: None,
                },
            );
            return super::library::page(title, None, empty);
        }
        return recent(state, s);
    }
    let tab = lib.music_tab;
    let switch = crate::lively::inline(
        state,
        crate::lively::Pick::MusicTab,
        &[
            (MusicTab::Songs, s.mu_songs),
            (MusicTab::Recent, s.recently_played),
        ],
        tab,
        |t| Message::Library(library::Msg::MusicTab(t)),
    );
    let body = match tab {
        MusicTab::Songs => all_songs(state, s),
        MusicTab::Recent => recent_body(state, s),
    };
    let page = super::library::page(title, Some(switch), body);
    // (the filter's checklist and suggestions hang over the Songs page)
    match tab {
        MusicTab::Songs => filters::with_panels(state, s, page),
        MusicTab::Recent => page,
    }
}

/// All songs: a heading and the virtualised list (only the rows on screen and a screen around
/// them are built; 10,000 songs cost what 40 do).
fn all_songs<'a>(state: &'a State, s: &'static Strings) -> Element<'a, Message> {
    let rows: Element<'a, Message> = match state.library.music_shown().is_empty() {
        true => no_match(s),
        false => responsive(move |size| song_rows(state, s, size)).into(),
    };
    column![filters::bar(state, s), heading(s.mu_all_songs), rows]
        .width(Fill)
        .height(Fill)
        .into()
}

/// The filter lets no song through: say so, with the way back.
fn no_match<'a>(s: &'static Strings) -> Element<'a, Message> {
    empty_state::placed(empty_state::empty_state(EmptyState {
        glyph: Icon::Music,
        headline: s.mf_no_match,
        body: s.sr_zero_hint,
        primary: Some((
            s.mf_clear_all,
            Message::Library(library::Msg::Music(crate::music_filter::Msg::Clear)),
        )),
        secondary: None,
        keys: &[],
    }))
}

/// A section heading (the Timeline's `PAGE_TITLE`).
fn heading<'a>(label: &'a str) -> Element<'a, Message> {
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

/// The song list in an area `size` high.
fn song_rows<'a>(state: &'a State, s: &'static Strings, size: Size) -> Element<'a, Message> {
    let lib = &state.library;
    let Some(cat) = lib.catalog.as_ref() else {
        return Space::new().into();
    };
    let pitch = songs::PITCH;
    let shown = lib.music_shown();
    let n = shown.len();
    let bottom = state.clearance().max(24.0);
    let win = songs::window(lib.songs_scroll.0, size.height, n, bottom);
    let (first, last) = (win.built.start, win.built.end);
    let mut col = column![Space::new().height(first as f32 * pitch)]
        .spacing(0)
        .width(Fill);
    for k in first..last {
        let Some(at) = shown.song(k) else { continue };
        let song = &cat.songs[at];
        let Some(it) = cat.items.get(song.item as usize) else {
            continue;
        };
        let name = it.name.to_string_lossy();
        let title = song
            .title
            .as_deref()
            .map_or_else(|| name.into_owned(), str::to_string);
        let artist = song.artist.as_deref().unwrap_or(s.unknown_artist);
        let len = match it.duration_ms {
            0 => String::new(),
            ms => duration(ms),
        };
        col = col.push(
            container(song_row(
                crate::covers::of_song(lib, &it.id),
                title,
                artist,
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

/// One song of All songs: its cover (the plain tile until it is made), its title over its artist, its album, its length.
fn song_row<'a>(
    cover: Cover,
    title: String,
    artist: &'a str,
    album: &'a str,
    len: String,
    msg: Message,
) -> Element<'a, Message> {
    let start = dir::start();
    let line = |role: Role, t: String, colour: iced::Color| {
        container(
            text::own(role, t)
                .color(colour)
                .wrapping(iced::widget::text::Wrapping::None),
        )
        .width(Fill)
        .align_x(start)
        .clip(true)
    };
    let words = column![
        line(Role::ROW_TITLE, title, c().text),
        line(Role::META, artist.to_string(), c().text_sub),
    ]
    .spacing(2)
    .width(Fill);
    let album = container(
        text::own(Role::META, album.to_string())
            .color(c().text_sub)
            .wrapping(iced::widget::text::Wrapping::None),
    )
    .width(ALBUM_W)
    .align_x(start)
    .clip(true);
    let content = dir::row([
        cover.tile(),
        words.into(),
        album.into(),
        container(text::sub(Role::META, len))
            .width(48)
            .align_x(dir::end())
            .into(),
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
    focus::press(b, corner, Some(msg)).into()
}

/// The Music page's content without a song library: the page head and Recently played (or the
/// empty state).
pub fn recent<'a>(state: &'a State, s: &'static Strings) -> Element<'a, Message> {
    let title = container(text::line(Role::PAGE, Route::Music.title(s), c().text))
        .width(Fill)
        .padding(head_pad());
    column![title, recent_body(state, s)]
        .width(Fill)
        .height(Fill)
        .into()
}

/// Recently played under a page head (its heading and rows, or the empty state).
fn recent_body<'a>(state: &'a State, s: &'static Strings) -> Element<'a, Message> {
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
        return empty;
    }
    let today = state.library.today;
    let rows = list.iter().enumerate().map(|(i, r)| {
        // (a cover that has just arrived fades in over the plain tile: `THUMB_IN`)
        let cover = crate::covers::of_recent(&state.player, r, state.now);
        // ponytail: the day only ("Today", "Yesterday", a weekday, a date), in UTC like the
        // Timeline's sections; add the clock time once a local zone offset is read.
        let when = section_words(r.at.div_euclid(86_400), today, 0, s).0;
        row(
            i,
            cover,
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
    column![
        heading(s.recently_played),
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
    cover: Cover,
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
        cover.tile(),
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
