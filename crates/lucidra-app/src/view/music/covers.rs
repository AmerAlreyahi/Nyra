// SPDX-License-Identifier: GPL-3.0-or-later
//! The Covers view (AC-MV-2): shelves, "Recently played" (the songs last played) and "Recently
//! added" (the newest albums), then "All albums" as a grid of cover tiles. Only the grid rows on
//! screen and a screen around them are built, and only their covers are asked for
//! (`Library::want_covers`: visible first, cancelled when scrolled away). The Size slider and
//! Ctrl + wheel set the cover size.
use iced::widget::{Space, column, container, responsive};
use iced::{Element, Fill, Padding, Size};
use lucidra_core::music_view::cover_size;
use lucidra_kit::dir;
use lucidra_kit::tokens::Role;
use lucidra_kit::{text, themes::c};

use super::tile::{Tile, tile};
use crate::app::{Message, State};
use crate::covers::Cover;
use crate::i18n::Strings;
use crate::library::music_layout::{GAP, HEAD};
use crate::library::{self, Detail, Music};
use crate::view::library::PAD_X;

/// The Covers view: the shelves and the grid in a scroll area.
pub fn view<'a>(state: &'a State, s: &'static Strings) -> Element<'a, Message> {
    // (no Size slider any more, owner 2026-12-15: Ctrl + wheel sets the size, the size is remembered)
    responsive(move |size| body(state, s, size)).into()
}

/// A shelf's or the grid's heading: `HEAD` high, so the rows' places are known.
pub fn head<'a>(label: &'a str) -> Element<'a, Message> {
    container(text::line(Role::PAGE_TITLE, label, c().text))
        .width(Fill)
        .height(HEAD)
        .align_y(iced::alignment::Vertical::Bottom)
        .padding(Padding::ZERO.bottom(10))
        .into()
}

/// A row of tiles under a shelf or in the grid: as high as its pitch.
pub fn tiles<'a>(tiles: Vec<Element<'a, Message>>, pitch: f32) -> Element<'a, Message> {
    // (a row that is not full starts at the start edge: the right in Arabic)
    container(dir::row(tiles).spacing(GAP))
        .width(Fill)
        .align_x(dir::start())
        .height(pitch)
        .into()
}

/// A Recently played tile's cover: the tile-sized thumbnail the library made of the song (asked
/// with the albums' covers: `Library::want_covers`), else the player's small row picture (a song
/// outside the library, or until the thumbnail comes).
fn recent_cover(state: &State, r: &lucidra_core::settings::Played) -> Cover {
    let lib = &state.library;
    let tile = lib.catalog.as_ref().and_then(|cat| {
        let i = cat.find(std::path::Path::new(&r.path))?;
        cat.items
            .get(i as usize)
            .map(|it| crate::covers::of_tile(lib, &it.id))
    });
    match tile {
        Some(c) if c.handle.is_some() => c,
        _ => crate::covers::of_recent(&state.player, r, state.now),
    }
}

/// The album `a` as a tile `size` wide.
pub fn album<'a>(
    state: &'a State,
    s: &'static Strings,
    a: u32,
    size: f32,
) -> Option<Element<'a, Message>> {
    let lib = &state.library;
    let (cat, m) = (lib.catalog.as_ref()?, lib.index.as_ref()?);
    let al = m.albums.get(a as usize)?;
    let cover = m
        .cover(cat, a)
        .and_then(|i| cat.items.get(i as usize))
        .map_or(
            Cover {
                handle: None,
                shown: 1.0,
            },
            |it| crate::covers::of_tile(lib, &it.id),
        );
    let sub = match (&al.artist, al.various) {
        (Some(artist), _) => artist.to_string(),
        (None, true) => s.mu_various.to_string(),
        (None, false) => s.unknown_artist.to_string(),
    };
    let msg = |m| Message::Library(library::Msg::MusicPage(m));
    Some(tile(
        Tile {
            cover,
            size,
            round: false,
            name: match al.name.is_empty() {
                true => s.mu_unknown_album.to_string(),
                false => al.name.to_string(),
            },
            sub,
            open: msg(Music::Open(Detail::Album(a))),
            play: msg(Music::PlayFrom(Detail::Album(a), 0)),
        },
        None,
    ))
}

/// The scroll content and area in `size`.
fn body<'a>(state: &'a State, s: &'static Strings, size: Size) -> Element<'a, Message> {
    let lib = &state.library;
    if lib.index.is_none() {
        return Space::new().into();
    }
    let vis = lib.visible();
    let recent = state.recent_shown();
    let width = (size.width - 2.0 * PAD_X).max(1.0);
    let plan = lib.plan(
        width,
        cover_size(state.settings.library.cover_size),
        !recent.is_empty(),
    );
    let (geo, pitch) = (plan.geo, plan.geo.pitch());
    let mut col = column![].width(Fill);
    let above = crate::view::drive::height(lib.cds);
    if above > 0.0 {
        col = col.push(container(crate::view::cd::cards(state, s, width)).height(above));
    }
    if !recent.is_empty() {
        let played = recent.iter().enumerate().take(geo.cols).map(|(i, r)| {
            tile(
                Tile {
                    cover: recent_cover(state, r),
                    size: geo.tile,
                    round: false,
                    name: r.title.clone(),
                    sub: r
                        .artist
                        .clone()
                        .unwrap_or_else(|| s.unknown_artist.to_string()),
                    open: Message::PlayRecent(i),
                    play: Message::PlayRecent(i),
                },
                None,
            )
        });
        col = col
            .push(head(s.recently_played))
            .push(tiles(played.collect(), pitch));
    }
    if !vis.albums.is_empty() {
        let added = vis
            .added
            .iter()
            .take(geo.cols)
            .filter_map(|&a| album(state, s, a, geo.tile))
            .collect();
        col = col.push(head(s.mu_recent_added)).push(tiles(added, pitch));
    }
    col = col.push(head(s.mu_all_albums));
    let n = vis.albums.len();
    let bottom = state.clearance().max(24.0);
    let win = plan.grid(lib.covers_scroll.0 - above, size.height, n);
    col = col.push(Space::new().height(win.built.start as f32 * pitch));
    for r in win.built.clone() {
        let row = geo
            .tiles(r..r + 1, n)
            .filter_map(|a| album(state, s, vis.albums[a], geo.tile))
            .collect();
        col = col.push(tiles(row, pitch));
    }
    let rows = geo.rows(n);
    col = col.push(Space::new().height(rows.saturating_sub(win.built.end) as f32 * pitch + bottom));
    let area =
        lucidra_kit::scroll::scroll(container(col).padding(Padding::ZERO.left(PAD_X).right(PAD_X)))
            .id(library::music_page::COVERS_ID)
            .on_scroll(|v| {
                Message::Library(library::Msg::MusicPage(Music::Scrolled(
                    v.absolute_offset().y,
                    v.bounds().height,
                )))
            })
            .width(Fill)
            .height(Fill);
    // (Ctrl + wheel sets the cover size instead of scrolling, as it zooms the Timeline)
    lucidra_kit::zoom_input::zoomable(area, |z| {
        Message::Library(library::Msg::MusicPage(Music::Wheel(z)))
    })
}
