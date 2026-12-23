// SPDX-License-Identifier: GPL-3.0-or-later
//! Where the Music page's cover tiles sit (docs/specs/music-views.md AC-MV-2, AC-MV-4, AC-MV-6):
//! one fixed-pitch grid of square pictures with a two-line caption, shared by the views that draw
//! it and by the requests for the covers on screen (so what is drawn is what is asked). Pure.
use std::ops::Range;

use lucidra_core::zoom::Zoom;

use super::songs;

/// The room between tiles, both ways.
pub const GAP: f32 = 16.0;
/// The caption under a picture: the name and the artist.
pub const CAPTION: f32 = 46.0;
/// A shelf's or the grid's heading line, with its room below.
pub const HEAD: f32 = 44.0;
/// The artist pictures' size (a little smaller than the middle cover size).
pub const ARTIST: Zoom = Zoom::Small;

/// The least a cover is wide at a size, px (the grid stretches tiles to fill the row).
pub fn least(z: Zoom) -> f32 {
    match z {
        Zoom::Large => 210.0,
        Zoom::Medium => 168.0,
        Zoom::Small => 136.0,
        _ => 108.0,
    }
}

/// A grid of tiles in a width.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Geo {
    /// The tiles' side (the picture is square).
    pub tile: f32,
    /// Tiles in a row.
    pub cols: usize,
}

impl Geo {
    /// As many tiles of at least `least(z)` as the `width` holds, stretched to fill it.
    pub fn of(width: f32, z: Zoom) -> Geo {
        let least = least(z);
        let cols = (((width + GAP) / (least + GAP)).floor() as usize).max(1);
        let tile = ((width - GAP * (cols - 1) as f32) / cols as f32).max(32.0);
        Geo { tile, cols }
    }

    /// A row's pitch: picture, caption, gap.
    pub fn pitch(&self) -> f32 {
        self.tile + CAPTION + GAP
    }

    /// The rows `n` tiles make.
    pub fn rows(&self, n: usize) -> usize {
        n.div_ceil(self.cols)
    }

    /// The tiles (indices) of rows `rows`, clipped to `n`.
    pub fn tiles(&self, rows: Range<usize>, n: usize) -> Range<usize> {
        (rows.start * self.cols).min(n)..(rows.end * self.cols).min(n)
    }
}

/// The Covers view's vertical plan: the shelves (each a heading and one row), then the grid.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Plan {
    pub geo: Geo,
    /// Shelves shown above the grid (Recently played, Recently added).
    pub shelves: usize,
}

impl Plan {
    /// Where the grid's first row starts (its heading above).
    pub fn grid_top(&self) -> f32 {
        self.shelves as f32 * (HEAD + self.geo.pitch()) + HEAD
    }

    /// The grid's rows (of `n` albums) built and seen with the page scrolled to `y` in `h`.
    pub fn grid(&self, y: f32, h: f32, n: usize) -> songs::Window {
        songs::rows(self.geo.pitch(), y - self.grid_top(), h, self.geo.rows(n))
    }

    /// The shelves are on screen or about to be (the screen and one above and below it).
    pub fn shelves_seen(&self, y: f32, h: f32) -> bool {
        self.shelves > 0 && y - h < self.grid_top()
    }
}

/// Where the song rows start in the scroll content: the album's tile row, or the artist's
/// heading and album rows, then the songs' heading.
pub fn songs_top(d: super::Detail, geo: Geo, albums: usize) -> f32 {
    match d {
        super::Detail::Album(_) => super::music_page::DETAIL_TILE + CAPTION + GAP,
        super::Detail::Artist(_) => HEAD + geo.rows(albums) as f32 * geo.pitch(),
    }
}

#[cfg(test)]
#[path = "music_layout_tests.rs"]
mod tests;
