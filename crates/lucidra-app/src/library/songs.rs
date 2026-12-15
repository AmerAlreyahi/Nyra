// SPDX-License-Identifier: GPL-3.0-or-later
//! All songs' covers (docs/specs/song-covers.md, AC-SC-1): which rows of the song list are built
//! and which are on screen (one rule, the view and the thumbnail requests share it), and the
//! requests for the covers of those rows through the library's thumbnail pool and cache.
use std::ops::Range;

use super::Library;

/// A list row's pitch: the queue's row and the gap under it.
pub const PITCH: f32 = lucidra_kit::tokens::player::QUEUE_ROW + lucidra_kit::now_playing::ROW_GAP;

/// The side of a row's cover texture, px: twice the 40 pt art (sharp at 200 %; a 320 px thumbnail
/// would be 16 times the memory). ponytail: a fixed 2x; take the window's scale when the library
/// knows it.
pub const ROW_PX: u32 = 2 * lucidra_media::cover::ROW_PX;

/// The rows of a list of `n` songs shown in an area `h` high, scrolled to `y`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Window {
    /// The rows built: the screen and a screen above and below it.
    pub built: Range<usize>,
    /// The rows on screen (a row partly shown counts).
    pub seen: Range<usize>,
}

/// The window of `n` songs in an area `h` high, scrolled to `y`, under `bottom` px of clearance.
pub fn window(y: f32, h: f32, n: usize, bottom: f32) -> Window {
    let content = n as f32 * PITCH + bottom;
    let y = y.clamp(0.0, (content - h.max(1.0)).max(0.0));
    rows(PITCH, y, h, n)
}

/// The rows of `n` rows `pitch` px apart, in an area `h` high, scrolled to `y` (`y` less than 0:
/// the area starts above the first row; the music grids' shelves sit there): the screen and a
/// screen above and below it are built, the rows on screen are seen.
pub fn rows(pitch: f32, y: f32, h: f32, n: usize) -> Window {
    let h = h.max(1.0);
    let row = |at: f32, up: bool| {
        let r = at / pitch;
        (if up { r.ceil() } else { r.floor() }.max(0.0) as usize).min(n)
    };
    Window {
        built: row(y - h, false)..row(y + 2.0 * h, true),
        seen: row(y, false)..row(y + h, true),
    }
}

impl Library {
    /// Asks for the covers of the song rows on screen and a screen around them, the rows on screen
    /// first; cancels the covers of rows that left (AC-SC-1). `window_h` is the window's height:
    /// the list is never taller, and unlike the height the list reports when scrolled it follows a
    /// resize (a taller window shows more rows). ponytail: a few rows more than the list's own
    /// height (the heading and the title bar) are asked; take the list's height when iced reports
    /// it on resize.
    pub fn want_songs(&mut self, bottom: f32, window_h: f32) {
        self.want_songs_sorted(bottom, window_h, Default::default());
    }

    /// `want_songs` for the list sorted by `sort` (the rows on screen are those of the sorted,
    /// filtered list).
    pub fn want_songs_sorted(
        &mut self,
        bottom: f32,
        window_h: f32,
        sort: lucidra_core::music_view::SongsSort,
    ) {
        let (Some(cat), Some(cache)) = (self.catalog.clone(), self.cache.clone()) else {
            return;
        };
        let shown = self.rows(sort);
        let w = window(self.songs_scroll.0, window_h, shown.len(), bottom);
        let items = (w.built.clone())
            .filter_map(|k| shown.song(k))
            .map(|i| cat.songs[i].item)
            .collect();
        let urgent = w.seen.start - w.built.start..w.seen.end - w.built.start;
        self.ask(&cat, cache, items, urgent, Some(ROW_PX), &|_| {
            lucidra_media::image::thumb::SIDE
        });
    }
}

#[cfg(test)]
#[path = "songs_tests.rs"]
mod tests;
