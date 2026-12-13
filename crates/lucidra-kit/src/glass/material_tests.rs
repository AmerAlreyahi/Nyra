// SPDX-License-Identifier: GPL-3.0-or-later
use super::*;
use iced::Color;

// the app's own accents (themes.rs), not copies of them
const SAPPHIRE: Color = crate::themes::SAPPHIRE.c.accent;
const DAYLIGHT: Color = crate::themes::DAYLIGHT.c.accent;

/// AC-GS-2: Tinted is frost 16, refraction 0.6, the rest of `lucidra()`, with the tint from
/// the current accent: dark (L 0.32, strength 0.38), light (L 0.92, strength 0.26); another
/// accent re-tints.
#[test]
fn ac_gs_2_tinted_material_follows_the_accent() {
    let dark = Style::Tinted.material(SAPPHIRE, true);
    let light = Style::Tinted.material(DAYLIGHT, false);
    let base = Material::lucidra();
    for m in [dark, light] {
        assert_eq!((m.frost, m.refraction), (16.0, 0.6));
        assert_eq!(m.dark_tone, base.dark_tone);
        assert_eq!(m.edge, base.edge);
        assert_eq!(m.sat, 1.0);
    }
    assert_eq!((dark.tint[0], dark.tint[3]), (0.32, 0.38));
    assert_eq!((light.tint[0], light.tint[3]), (0.92, 0.26));
    // Sapphire #38bdf8: OKLab (0.74, -0.09, -0.12), a cyan-blue; Daylight's blue is bluer
    assert!(
        dark.tint[1] < -0.05 && dark.tint[2] < -0.05,
        "{:?}",
        dark.tint
    );
    assert!(light.tint[2] < dark.tint[2], "another accent, another tint");
    let rose = Style::Tinted.material(Color::from_rgb8(0xfb, 0x71, 0x85), true);
    assert!(
        rose.tint[1] > 0.1,
        "a warm accent leans red: {:?}",
        rose.tint
    );
    // (a grey accent has no a/b: the tint only greys)
    let grey = Style::Tinted.material(Color::from_rgb(0.5, 0.5, 0.5), true);
    assert!(grey.tint[1].abs() < 0.01 && grey.tint[2].abs() < 0.01);
}

/// AC-GS-3: Liquid is `lucidra()` unchanged (the approved spike's material).
#[test]
fn ac_gs_3_liquid_is_the_approved_material() {
    assert_eq!(Style::Liquid.material(SAPPHIRE, true), Material::lucidra());
}

/// AC-GS-4: Smoked's values, with the saturation knob below 1.
#[test]
fn ac_gs_4_smoked_material() {
    let m = Style::Smoked.material(SAPPHIRE, true);
    assert_eq!((m.frost, m.refraction, m.dispersion), (14.0, 0.8, 0.25));
    assert_eq!(
        (m.splay, m.specular, m.rim, m.rim_shade),
        (0.35, 0.8, 0.3, 0.1)
    );
    assert_eq!((m.hairline, m.edge, m.sat), (0.25, 0.35, 0.8));
    assert_eq!(
        [
            m.dark_tone.luminance,
            m.dark_tone.luminance_mix,
            m.dark_tone.darken_to
        ],
        [0.08, 0.60, 0.03]
    );
    assert_eq!(m.dark_tone.darken, 0.70);
    assert_eq!(m.light_tone.lighten, 0.70);
    assert_eq!(m.tint[3], 0.0, "no stain");
}

/// AC-CHROME-3: the approved material — frost 13 pt, no drop shadow, a dark face that does
/// not flip over bright media — and the default transparency leaves it as tuned.
#[test]
fn ac_chrome_3_the_approved_material() {
    let m = Material::lucidra();
    assert_eq!(m.frost, 13.0);
    assert_eq!(m.shadow.opacity, 0.0);
    let small = m.resolve(44.0, &Appearance::LUCIDRA);
    assert_eq!(small.material.frost, 13.0, "a 44 px pill keeps frost 13");
    assert_eq!(small.adapt, 0.0, "never flips to a light face");
    assert_eq!(small.material.shadow.opacity, 0.0);
    let panel = m.resolve(380.0, &Appearance::LUCIDRA);
    assert!(panel.material.frost > 13.0, "large glass is frostier");
    assert_eq!(
        panel.material.shadow.opacity, 0.0,
        "and still has no shadow"
    );
}
