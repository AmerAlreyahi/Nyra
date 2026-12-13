// Ported from OpenCircle (https://github.com/AmerAlreyahi/OpenCircle), src/shared/kit/logo.rs. MIT License, Copyright (c) 2026 Amer Zuher Alreyahi — see LICENSES/MIT-OpenCircle.txt. Lucidra modifications: GPL-3.0-or-later.
use super::*;

fn by_id(id: &str) -> &'static themes::Theme {
    themes::THEMES.into_iter().find(|t| t.id == id).unwrap()
}

#[test]
fn the_ramp_follows_the_design() {
    let r = ramp([0x38, 0xbd, 0xf8]);
    assert_eq!(r[8], [0x38, 0xbd, 0xf8]);
    assert_eq!(r[0], [15, 49, 64]); // 26 % over black
    assert_eq!(r[15], [227, 246, 254]); // 14 % over white
}

/// Every opaque pixel is a ramp colour of the theme: no bake purple is left.
#[test]
fn every_tone_is_replaced_for_every_theme() {
    let bake_purple = [0x73u8, 0x29, 0xe8];
    for t in themes::THEMES {
        let accent = rgb8(t.c.accent);
        let pixels = render(accent, 512);
        let lut = lut(&ramp(accent));
        assert!(pixels.chunks(4).any(|p| p[3] > 250), "{}: drawn", t.id);
        for p in pixels.chunks(4).filter(|p| p[3] > 250) {
            assert!(
                lut.contains(&[p[0], p[1], p[2]]),
                "{}: {p:?} is off the ramp",
                t.id
            );
            assert!(p[..3] != bake_purple || accent == bake_purple, "{}", t.id);
        }
    }
}

#[test]
fn the_colour_follows_the_theme() {
    let brightest = |id: &str| {
        let p = render(rgb8(by_id(id).c.accent), 64);
        let sum = |p: &&[u8]| u32::from(p[0]) + u32::from(p[1]) + u32::from(p[2]);
        let best = p.chunks(4).filter(|p| p[3] > 250).max_by_key(sum).unwrap();
        [best[0], best[1], best[2]]
    };
    assert_ne!(brightest("sapphire"), brightest("emerald"));
}

#[test]
fn the_cache_is_rebuilt_on_a_theme_change() {
    themes::set(by_id("sapphire"));
    let (a, b) = (logo(20), logo(20));
    assert_eq!(a.id(), b.id(), "one handle per size and accent");
    themes::set(by_id("emerald"));
    assert_ne!(logo(20).id(), a.id(), "a new theme, new pixels");
    CACHE.with_borrow(|(_, h)| assert_eq!(h.len(), 1, "the old handles are dropped"));
    themes::set(by_id("sapphire"));
}
