// SPDX-License-Identifier: GPL-3.0-or-later
//! The Artists view (AC-MV-4): a grid of round pictures, each made from the artist's first album
//! cover, with its name and song count; a click opens the artist's albums and songs. Only the
//! rows on screen and a screen around them are built, and only their covers are asked for.
use iced::widget::{Space, column, container, responsive};
use iced::{Element, Fill, Padding, Size};

use super::covers::{head, tiles};
use super::tile::{Tile, tile};
use crate::app::{Message, State};
use crate::covers::Cover;
use crate::i18n::{self, Strings};
use crate::library::music_layout::{ARTIST, Geo, HEAD};
use crate::library::{self, Detail, Music, songs};
use crate::view::library::PAD_X;

/// The Artists view.
pub fn view<'a>(state: &'a State, s: &'static Strings) -> Element<'a, Message> {
    responsive(move |size| body(state, s, size)).into()
}

/// An artist as a round tile `size` wide: a picture of its own songs, name and song count.
pub fn artist<'a>(
    state: &'a State,
    s: &'static Strings,
    a: u32,
    songs: u32,
    size: f32,
) -> Option<Element<'a, Message>> {
    let lib = &state.library;
    let (cat, m) = (lib.catalog.as_ref()?, lib.index.as_ref()?);
    let ar = m.artists.get(a as usize)?;
    let cover = m
        .artist_cover(cat, a)
        .and_then(|i| cat.items.get(i as usize))
        .map_or(
            Cover {
                handle: None,
                shown: 1.0,
            },
            |it| crate::covers::of_tile(lib, &it.id),
        );
    let msg = |m| Message::Library(library::Msg::MusicPage(m));
    Some(tile(
        Tile {
            cover,
            size,
            round: true,
            name: match ar.name.is_empty() {
                true => s.unknown_artist.to_string(),
                false => ar.name.to_string(),
            },
            sub: i18n::fmt(
                if songs == 1 {
                    s.tracks_one
                } else {
                    s.tracks_many
                },
                &[&songs],
            ),
            open: msg(Music::Open(Detail::Artist(a))),
            play: msg(Music::PlayFrom(Detail::Artist(a), 0)),
        },
        None,
    ))
}

fn body<'a>(state: &'a State, s: &'static Strings, size: Size) -> Element<'a, Message> {
    let lib = &state.library;
    if lib.index.is_none() {
        return Space::new().into();
    }
    let vis = lib.visible();
    let geo = Geo::of((size.width - 2.0 * PAD_X).max(1.0), ARTIST);
    let (n, pitch) = (vis.artists.len(), geo.pitch());
    let bottom = state.clearance().max(24.0);
    let above = crate::view::drive::height(lib.cds);
    let win = songs::rows(
        pitch,
        lib.covers_scroll.0 - above - HEAD,
        size.height,
        geo.rows(n),
    );
    let mut col = column![
        container(crate::view::cd::cards(state, s, size.width - 2.0 * PAD_X)).height(above),
        head(s.mu_artists),
        Space::new().height(win.built.start as f32 * pitch)
    ]
    .width(Fill);
    for r in win.built.clone() {
        let row = geo
            .tiles(r..r + 1, n)
            .filter_map(|a| {
                let (ar, songs) = vis.artists[a];
                artist(state, s, ar, songs, geo.tile)
            })
            .collect();
        col = col.push(tiles(row, pitch));
    }
    col = col.push(
        Space::new().height(geo.rows(n).saturating_sub(win.built.end) as f32 * pitch + bottom),
    );
    lucidra_kit::scroll::scroll(container(col).padding(Padding::ZERO.left(PAD_X).right(PAD_X)))
        .id(library::music_page::ARTISTS_ID)
        .on_scroll(|v| {
            Message::Library(library::Msg::MusicPage(Music::Scrolled(
                v.absolute_offset().y,
                v.bounds().height,
            )))
        })
        .width(Fill)
        .height(Fill)
        .into()
}
