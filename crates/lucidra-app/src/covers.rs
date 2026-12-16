// SPDX-License-Identifier: GPL-3.0-or-later
//! The one lookup of a song's cover (docs/specs/song-covers.md, AC-SC-1): Recently played, All
//! songs, the song stage, the mini player and the queue all ask here, so a cover is found the same
//! way everywhere (embedded picture, else the folder's: `lucidra_core::folder_art`) and drawn the
//! same way (the queue's 40 px tile, fading in when it arrives). Pure: no IO.
//!
//! ponytail: one *lookup*, two *caches*. The queue, pill, stage and Recently played read the
//! player's decoded art (one cover per album folder, stage size too); All songs reads the
//! library's row textures (one per song). Fold them into one cache when the player's queue is
//! library-backed (songs known by catalog id); until then a cover can be decoded once by each.
use std::time::Instant;

use iced::Element;
use iced::widget::image::Handle;
use lucidra_core::settings::Played;
use lucidra_kit::tokens::{player as p, radius};
use lucidra_library::ident::Id;

use crate::library::{Library, Thumb};
use crate::player::{Player, Track};

/// A row's cover: the picture if it is made, and how much of it shows (it fades in as it arrives).
#[derive(Debug, Clone)]
pub struct Cover {
    pub handle: Option<Handle>,
    pub shown: f32,
}

impl Cover {
    /// The 40 px tile: the plain tile with the picture fading in over it while `shown` < 1.
    pub fn tile<'a, M: 'a>(self) -> Element<'a, M> {
        self.art(p::QUEUE_ART, radius::MENU_ITEM)
    }

    /// The cover `px` square with rounded `corner`s (the Music page's tiles use it at their size):
    /// the plain tile, the picture fading in over it while `shown` < 1.
    pub fn art<'a, M: 'a>(self, px: f32, corner: f32) -> Element<'a, M> {
        let make = |h| lucidra_kit::now_playing::art(h, px, corner);
        match (self.handle, self.shown < 1.0) {
            (Some(h), true) => iced::widget::stack![
                make(None),
                lucidra_kit::fade::fade(self.shown, lucidra_kit::fade::Shift::NONE, || make(Some(
                    h
                )))
            ]
            .into(),
            (art, _) => make(art),
        }
    }
}

/// The queue's, the mini player's and the pill's art for a track: its row-size cover, once decoded.
pub fn of_track<'a>(pl: &'a Player, t: &Track) -> Option<&'a Handle> {
    t.art_key().and_then(|k| pl.row_art(k)).map(|a| &a.row)
}

/// The art's mean colour for a track (the song view's backdrop), once its cover is decoded.
pub fn tint_of(pl: &Player, t: &Track) -> Option<iced::Color> {
    t.art_key().and_then(|k| pl.row_art(k)).map(|a| a.tint)
}

/// The cover key and on-disk/embedded source of `t` (shared by OS now-playing metadata, AC-MK-2).
pub fn source_of(t: &Track) -> Option<(&str, &lucidra_player::tags::Art)> {
    Some((t.art_key()?, t.tags.as_ref()?.art.as_ref()?))
}

/// The stage's art for a track: its large cover, once decoded (never another track's).
pub fn stage_of(pl: &Player, t: &Track) -> Option<Handle> {
    pl.stage_art
        .as_ref()
        .and_then(|(k, h)| (t.art_key() == Some(k.as_str())).then(|| h.clone()))
}

/// Recently played's cover for a song played before (its saved key), at `now`.
pub fn of_recent(pl: &Player, r: &Played, now: Instant) -> Cover {
    let key = r.cover_key.as_deref();
    Cover {
        handle: key.and_then(|k| pl.row_art(k)).map(|a| a.row.clone()),
        shown: key.map_or(1.0, |k| pl.art_alpha(k, now)),
    }
}

/// All songs' cover for the library item `id`: the small picture the library made for its row, fading in if
/// it has just arrived.
pub fn of_song(lib: &Library, id: &Id) -> Cover {
    let handle = match lib.rows.peek(id) {
        Some(Thumb::Picture { handle, .. }) => Some(handle.clone()),
        _ => None,
    };
    Cover {
        shown: lib.thumb_alpha(id),
        handle,
    }
}

/// An album's or artist's cover tile: the grid-sized thumbnail the library made of its cover song
/// (the Music page asks for those: `Library::want_covers`), fading in if it has just arrived.
pub fn of_tile(lib: &Library, id: &Id) -> Cover {
    let handle = match lib.thumbs.peek(id) {
        Some(Thumb::Picture { handle, .. }) => Some(handle.clone()),
        _ => None,
    };
    Cover {
        shown: lib.thumb_alpha(id),
        handle,
    }
}
