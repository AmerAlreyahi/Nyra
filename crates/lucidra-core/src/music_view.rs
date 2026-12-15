// SPDX-License-Identifier: GPL-3.0-or-later
//! What the Music page remembers (docs/specs/music-views.md AC-MV-1..3): which of its three
//! views is open, how big the covers are, and how the song list is sorted.
use serde::{Deserialize, Serialize};

use crate::zoom::Zoom;

/// The Music page's views (the pill at its top right).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MusicView {
    /// Albums as covers: shelves, then a grid (the default of a new install).
    #[default]
    Covers,
    Songs,
    Artists,
}

impl MusicView {
    /// Ctrl+1, Ctrl+2, Ctrl+3.
    pub fn of_key(key: &str) -> Option<MusicView> {
        match key {
            "1" => Some(MusicView::Covers),
            "2" => Some(MusicView::Songs),
            "3" => Some(MusicView::Artists),
            _ => None,
        }
    }
}

/// A column of the song list that sorts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SongCol {
    Title,
    Artist,
    Album,
    Time,
}

/// The song list's sort: the column and the way. The default (no column) is the library's own
/// order, which is the artist's, album's, track's.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct SongsSort {
    #[serde(deserialize_with = "crate::settings::lenient_opt")]
    pub col: Option<SongCol>,
    pub desc: bool,
}

impl SongsSort {
    /// A click on the one "Title · Artist" header (owner, 2026-12-15): title ascending, title
    /// descending, artist ascending, artist descending, then round again; from any other column
    /// it starts at title ascending.
    pub fn cycle_words(self) -> SongsSort {
        let (col, desc) = match (self.col, self.desc) {
            (Some(SongCol::Title), false) => (SongCol::Title, true),
            (Some(SongCol::Title), true) => (SongCol::Artist, false),
            (Some(SongCol::Artist), false) => (SongCol::Artist, true),
            _ => (SongCol::Title, false),
        };
        SongsSort {
            col: Some(col),
            desc,
        }
    }

    /// A click on `col`'s header: sorts by it, ascending; again reverses it.
    pub fn click(self, col: SongCol) -> SongsSort {
        match self.col == Some(col) {
            true => SongsSort {
                col: self.col,
                desc: !self.desc,
            },
            false => SongsSort {
                col: Some(col),
                desc: false,
            },
        }
    }
}

/// The cover sizes the Size slider steps through, smallest first (the Timeline's tile zoom
/// levels, reversed: a bigger zoom is a bigger cover).
pub const COVER_SIZES: [Zoom; 4] = [Zoom::Tiny, Zoom::Small, Zoom::Medium, Zoom::Large];

/// `z` as a cover size (the Timeline's overview levels are not sizes: the smallest).
pub fn cover_size(z: Zoom) -> Zoom {
    match z.is_overview() {
        true => Zoom::Tiny,
        false => z,
    }
}

/// The slider's position (0 smallest) of a cover size.
pub fn cover_step(z: Zoom) -> u8 {
    COVER_SIZES
        .iter()
        .position(|c| *c == cover_size(z))
        .unwrap_or(2) as u8
}

/// The cover size at a slider position (past the end: the biggest).
pub fn cover_at(step: u8) -> Zoom {
    COVER_SIZES[usize::from(step).min(COVER_SIZES.len() - 1)]
}

#[cfg(test)]
#[path = "music_view_tests.rs"]
mod tests;
