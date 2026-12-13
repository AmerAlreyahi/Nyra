// Ported from OpenCircle (https://github.com/AmerAlreyahi/OpenCircle), src/shared/kit/tokens.rs. MIT License, Copyright (c) 2026 Amer Zuher Alreyahi — see LICENSES/MIT-OpenCircle.txt. Lucidra modifications: GPL-3.0-or-later.
use super::fixed::*;

/// U05B-8: the trim player's colours are never copies of a preview colour (reuse the one).
#[test]
fn the_trim_colours_copy_no_preview_white() {
    let whites = [
        PREVIEW_WHITE_12,
        PREVIEW_WHITE_14,
        PREVIEW_WHITE_20,
        PREVIEW_WHITE_22,
        PREVIEW_WHITE_28,
        PREVIEW_WHITE_38,
        PREVIEW_WHITE_42,
        PREVIEW_WHITE_78,
        PREVIEW_WHITE_82,
        PREVIEW_WHITE_86,
    ];
    let trim = [TRIM_LINE, TRIM_RING, TRIM_BORDER, TRIM_WAVE_BG];
    for t in trim {
        assert!(!whites.contains(&t), "{t:?} is a preview white");
    }
}
