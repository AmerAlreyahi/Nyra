// SPDX-License-Identifier: GPL-3.0-or-later
//! How a video's length pill fits its tile (docs/specs/timeline-zoom.md, AC-TZ-2): the whole
//! pill (`▶ 0:42`) when the tile has room for it, the compact one (the length alone, a smaller
//! margin) on a narrow tile, nothing when even that does not fit. By the pill's own width, not
//! a fixed tile size: a portrait phone video at Medium (about 94 px) and a Months cell (72 px)
//! keep it; only the Tiny level hides it.
use lucidra_kit::tokens::media as m;

/// One digit of the pill's text (`Role::META_STRONG`), in px.
// ponytail: an estimate, not a measured text width; measure the laid-out text when a font with
// very different digit widths ships.
const CHAR: f32 = 7.0;
/// The play glyph and its gap.
const GLYPH: f32 = 14.0;
/// The shortest tile that holds the pill and its margins.
const TALL: f32 = 44.0;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Pill {
    /// `▶ 0:42`, 8 px from the corner.
    Full,
    /// `0:42`, 4 px from the corner.
    Compact,
    None,
}

impl Pill {
    /// The form for a `w` x `h` tile and a length of `chars` characters.
    pub fn fit(w: f32, h: f32, chars: usize) -> Pill {
        let text = CHAR * chars as f32 + 2.0 * m::GLASS_PAD[1];
        match (w, h) {
            _ if h < TALL => Pill::None,
            _ if w >= text + GLYPH + 16.0 => Pill::Full,
            _ if w >= text + 8.0 => Pill::Compact,
            _ => Pill::None,
        }
    }

    /// The margin from the tile's corner.
    pub fn margin(self) -> f32 {
        match self {
            Pill::Compact => 4.0,
            _ => 8.0,
        }
    }
}
