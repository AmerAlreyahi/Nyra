// SPDX-License-Identifier: GPL-3.0-or-later
//! One album's songs, or one artist's albums and songs (AC-MV-2, AC-MV-4: a click on a tile opens
//! it). A back row, the album's tile (or the artist's albums as tiles), then the songs as rows;
//! a click on a song plays from it. Only the song rows on screen and a screen around them are built.
use iced::widget::{Space, button, column, container, responsive};
use iced::{Center, Element, Fill, Padding, Size};
use lucidra_kit::icon::{self, Icon};
use lucidra_kit::themes::c;
use lucidra_kit::tokens::Role;
use lucidra_kit::{dir, focus, text};

use super::covers::{album, head, tiles};
use super::rows;
use crate::app::{Message, State};
use crate::covers::Cover;
use crate::i18n::Strings;
use crate::library::music_layout::{ARTIST, CAPTION, GAP, Geo, HEAD};
use crate::library::{self, Detail, Music, songs};
use crate::view::library::{PAD_X, duration};

/// The back row's height.
const BACK_H: f32 = 44.0;
/// The album's own tile.
const ALBUM_TILE: f32 = crate::library::music_page::DETAIL_TILE;

/// The detail page of `d`.
pub fn view<'a>(state: &'a State, s: &'static Strings, d: Detail) -> Element<'a, Message> {
    column![back(s), responsive(move |size| body(state, s, d, size))]
        .width(Fill)
        .height(Fill)
        .into()
}

/// "‹ Back" at the start.
fn back<'a>(s: &'static Strings) -> Element<'a, Message> {
    let b = button(
        dir::row([
            icon::icon(Icon::Back, 14.0).color(c().text_sub).into(),
            text::sub(Role::CONTROL, s.mu_back).into(),
        ])
        .spacing(6)
        .align_y(Center),
    )
    .padding([6.0, 10.0])
    .style(|_, status| button::Style {
        background: matches!(status, button::Status::Hovered | button::Status::Pressed)
            .then(|| c().hover.into()),
        text_color: c().text_sub,
        border: iced::Border::default().rounded(8),
        ..button::Style::default()
    });
    let b = focus::press(
        b,
        8.0,
        Some(Message::Library(library::Msg::MusicPage(Music::Close))),
    );
    container(b)
        .height(BACK_H)
        .align_y(Center)
        .padding(Padding::ZERO.left(PAD_X - 10.0).right(PAD_X))
        .into()
}

/// `e` in the tiles' inset: the song rows' own 12 px padding sits inside the scroll area's.
fn inset<'a>(e: Element<'a, Message>) -> Element<'a, Message> {
    container(e).padding([0.0, 12.0]).into()
}

/// Where the song rows start in the scroll content: the album's tile row, or the artist's
/// heading and album rows, then the songs' heading.
fn songs_top(d: Detail, geo: Geo, albums: usize) -> f32 {
    match d {
        Detail::Album(_) => ALBUM_TILE + CAPTION + GAP,
        Detail::Artist(_) => HEAD + geo.rows(albums) as f32 * geo.pitch(),
    }
}

fn body<'a>(state: &'a State, s: &'static Strings, d: Detail, size: Size) -> Element<'a, Message> {
    let lib = &state.library;
    let (Some(cat), Some(m), Some(list)) =
        (lib.catalog.as_ref(), lib.index.as_ref(), lib.detail_list(d))
    else {
        return Space::new().into();
    };
    let geo = Geo::of((size.width - 2.0 * PAD_X).max(1.0), ARTIST);
    let vis = lib.visible();
    let albums: Vec<u32> = match d {
        Detail::Album(a) => vec![a],
        Detail::Artist(a) => m.artists.get(a as usize).map_or_else(Vec::new, |x| {
            // (only the albums that have a song the filter shows)
            x.albums
                .iter()
                .copied()
                .filter(|al| vis.albums.binary_search(al).is_ok())
                .collect()
        }),
    };
    let mut col = column![].width(Fill);
    match d {
        Detail::Album(a) => {
            let tile = album(state, s, a, ALBUM_TILE);
            col = col.push(inset(tiles(
                tile.into_iter().collect(),
                ALBUM_TILE + CAPTION + GAP,
            )));
        }
        Detail::Artist(_) => {
            col = col.push(inset(head(s.mu_albums)));
            for r in 0..geo.rows(albums.len()) {
                let row = albums[geo.tiles(r..r + 1, albums.len())]
                    .iter()
                    .filter_map(|&a| album(state, s, a, geo.tile))
                    .collect();
                col = col.push(inset(tiles(row, geo.pitch())));
            }
        }
    }
    col = col.push(inset(head(s.mu_songs)));
    let top = songs_top(d, geo, albums.len()) + HEAD;
    let (n, bottom) = (list.len(), state.clearance().max(24.0));
    let win = songs::rows(songs::PITCH, lib.detail_scroll.0 - top, size.height, n);
    col = col.push(Space::new().height(win.built.start as f32 * songs::PITCH));
    for k in win.built.clone() {
        let (al, song) = list[k];
        let Some((song, it)) = cat
            .songs
            .get(song as usize)
            .and_then(|x| cat.items.get(x.item as usize).map(|it| (x, it)))
        else {
            continue;
        };
        let cover = m
            .cover(cat, al)
            .and_then(|i| cat.items.get(i as usize))
            .map_or(
                Cover {
                    handle: None,
                    shown: 1.0,
                },
                |c| crate::covers::of_tile(lib, &c.id),
            );
        let name = it.name.to_string_lossy();
        col = col.push(
            container(rows::song(
                cover,
                song.title
                    .as_deref()
                    .map_or_else(|| name.into_owned(), str::to_string),
                song.artist.as_deref().unwrap_or(s.unknown_artist),
                song.album.as_deref().unwrap_or(""),
                match it.duration_ms {
                    0 => String::new(),
                    ms => duration(ms),
                },
                Message::Library(library::Msg::MusicPage(Music::PlayFrom(d, k as u32))),
            ))
            .padding(Padding::ZERO.bottom(lucidra_kit::now_playing::ROW_GAP)),
        );
    }
    col = col
        .push(Space::new().height(n.saturating_sub(win.built.end) as f32 * songs::PITCH + bottom));
    lucidra_kit::scroll::scroll(
        container(col).padding(Padding::ZERO.left(PAD_X - 12.0).right(PAD_X - 12.0)),
    )
    .id(library::music_page::DETAIL_ID)
    .on_scroll(|v| {
        Message::Library(library::Msg::MusicPage(Music::DetailScrolled(
            v.absolute_offset().y,
            v.bounds().height,
        )))
    })
    .width(Fill)
    .height(Fill)
    .into()
}
