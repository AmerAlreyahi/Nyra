// SPDX-License-Identifier: GPL-3.0-or-later
//! Common phone, tablet, and desktop screen resolutions for screenshot detection
//! (`docs/specs/tagging.md` "Rule categories").

/// Normalized `(min_side, max_side)` screen dimensions from the spec.
pub const SCREENS: &[(u32, u32)] = &[
    (720, 1280),
    (750, 1334),
    (768, 1366),
    (800, 1280),
    (828, 1792),
    (864, 1536),
    (900, 1440),
    (900, 1600),
    (1050, 1680),
    (1080, 1920),
    (1080, 2340),
    (1080, 2400),
    (1080, 2412),
    (1170, 2532),
    (1179, 2556),
    (1200, 1920),
    (1206, 2622),
    (1284, 2778),
    (1290, 2796),
    (1320, 2868),
    (1440, 2560),
    (1440, 3088),
    (1440, 3120),
    (1440, 3200),
    (1600, 2560),
    (1800, 2880),
    (1964, 3024),
    (2160, 3840),
    (2234, 3456),
    (2880, 5120),
];

/// True when `(w, h)` (in either orientation) matches a known screen resolution.
pub fn is_screen_size(w: u32, h: u32) -> bool {
    if w == 0 || h == 0 {
        return false;
    }
    let key = (w.min(h), w.max(h));
    SCREENS.binary_search(&key).is_ok()
}
