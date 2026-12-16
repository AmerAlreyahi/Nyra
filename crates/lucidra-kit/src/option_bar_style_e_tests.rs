// Ported from OpenCircle (https://github.com/AmerAlreyahi/OpenCircle), src/shared/kit/option_bar.rs. MIT License, Copyright (c) 2026 Amer Zuher Alreyahi — see LICENSES/MIT-OpenCircle.txt. Lucidra modifications: GPL-3.0-or-later.
use super::*;
use crate::testing::shot;
use crate::themes::{self, DAYLIGHT, SAPPHIRE};

#[test]
fn style_e_scope_raises_option_groups_without_affecting_studio() {
    for theme in [&SAPPHIRE, &DAYLIGHT] {
        themes::set(theme);
        // a group's first two rows (from the first one that is not the page), down a column
        let bg = {
            let t = theme.c.bg.into_rgba8();
            [t[0], t[1], t[2]]
        };
        let near = |a: [u8; 3], b: [u8; 3]| (0..3).all(|k| a[k].abs_diff(b[k]) <= 3);
        let rows = |px: &[u8]| -> [[u8; 3]; 2] {
            let at = |y: usize| {
                let i = (y * 100 + 25) * 4;
                [px[i], px[i + 1], px[i + 2]]
            };
            let top = (0..8).find(|&y| !near(at(y), bg)).unwrap_or(0);
            [at(top), at(top + 1)]
        };
        let rgb = |c: Color| {
            let t = c.into_rgba8();
            [t[0], t[1], t[2]]
        };
        // Studio (outside scope): a flat `track` group, no raised edge
        let studio_px = shot::render(
            group(vec![text_cell("Outline", false, Some(1u8))], false),
            100,
            36,
        );
        let [first, second] = rows(&studio_px);
        assert!(
            near(first, rgb(theme.c.track)) && near(second, rgb(theme.c.track)),
            "{}: studio group must stay a flat track",
            theme.id
        );
        // Snip floating row (inside scope): a raised group, an edge row then `widget`
        let (snip_group, stops) = scope(None, false, || {
            group(vec![text_cell("Outline", false, Some(1u8))], false)
        });
        assert_eq!(stops.len(), 1);
        let snip_px = shot::render(snip_group, 100, 36);
        let [edge, fill] = rows(&snip_px);
        assert!(
            near(edge, rgb(theme.c.widget)) && near(fill, rgb(theme.c.widget)),
            "{}: snip row group must be a raised `widget` segment with no edge (AC-UXF-10)",
            theme.id
        );
    }
    themes::set(&SAPPHIRE);
}
