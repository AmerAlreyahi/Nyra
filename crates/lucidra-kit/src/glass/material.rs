// SPDX-License-Identifier: GPL-3.0-or-later
// Ported from liquid-rust 0.2.6 `src/material.rs` (https://github.com/al1h3n/liquid-rust, commit
// e5558ce). Copyright (c) 2026 al1h3n, MIT OR Apache-2.0, used here under MIT — see
// LICENSES/MIT-liquid-rust.txt. Lucidra modifications: GPL-3.0-or-later.
//! Glass materials: the knobs of one glass surface and how they adapt to its size and to the
//! system's appearance (`Material::resolve`, logic unchanged from liquid-rust). LUCIDRA: only
//! what Lucidra's chrome uses is kept (the `regular` preset, Lucidra's dark chrome glass,
//! resolve); presets, tints, `lerp` and the colour constants of the original are left out
//! (they were for springs and Apple's kit demos, which Lucidra does not have).

/// How the backdrop is tone-mapped under the glass ("Fill + Shadow" fills in Apple's kit).
/// Operations run in order, in sRGB-encoded space, like Figma blend modes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tone {
    /// `LINEAR_DODGE` with this grey (e.g. `#101010` = 0.063).
    pub lift: f32,
    /// Target luminance of a `LUMINOSITY` fill (1.0 = white, 0.6 = `#999999`).
    pub luminance: f32,
    /// Opacity of that `LUMINOSITY` fill.
    pub luminance_mix: f32,
    /// Opacity of a white `LIGHTEN` fill.
    pub lighten: f32,
    /// Grey of a `DARKEN` fill.
    pub darken_to: f32,
    /// Opacity of that `DARKEN` fill.
    pub darken: f32,
}

/// Drop shadow under the glass, in points (Lucidra's glass has none: §4.6 "no drawn shadows").
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shadow {
    pub offset_y: f32,
    pub blur: f32,
    pub opacity: f32,
}

/// Every parameter of one glass surface. Lengths are in points.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Material {
    /// Bevel displacement strength, `0..=1` (Figma *Refraction* / 100).
    pub refraction: f32,
    /// Bevel width in points: how far the curved edge reaches inward (Figma *Depth*).
    pub depth: f32,
    /// Chromatic split inside the bevel, `0..=1` (Figma *Dispersion* / 100).
    pub dispersion: f32,
    /// Backdrop blur radius in points (Figma *Frost*).
    pub frost: f32,
    /// How widely the specular light spreads around the rim, `0..=1` (Figma *Splay*).
    pub splay: f32,
    /// Specular rim strength, `0..=1` (Figma *Light* %).
    pub specular: f32,
    /// Bright inner rims at the lit and opposite edges (`#282828` dodge = 0.157).
    pub rim: f32,
    /// Broad soft shade under the lit edge (`#E6E6E6` burn = 0.098).
    pub rim_shade: f32,
    /// Crisp 1.25 pt inner hairlines (dock style), `0..=1`.
    pub hairline: f32,
    /// Darkened outer hairline (iOS 27 edge), burn amount `0..=1`.
    pub edge: f32,
    pub shadow: Shadow,
    /// Backdrop tone when the glass is light.
    pub light_tone: Tone,
    /// Backdrop tone when the glass is dark.
    pub dark_tone: Tone,
    /// Regular behaviour: thicker when larger, flips light/dark with the backdrop when small.
    pub adaptive: bool,
    /// Localised dimming of the backdrop, `0..=1`.
    pub dim: f32,
    /// LUCIDRA: saturation of the frosted backdrop, applied right after the blur (CSS order:
    /// blur, then `saturate()`); 1 leaves it, below 1 greys it.
    pub sat: f32,
    /// LUCIDRA: stained glass, in OKLab: lightness, a, b, strength (0 = none); the shader pulls
    /// the face toward this colour after the tone.
    pub tint: [f32; 4],
}

impl Material {
    /// The same glass with no lit rim, inner hairline or darkened edge: its shape is told by the
    /// refraction alone (owner 2026-12-12: no outer border on the floating chrome).
    pub const fn rimless(self) -> Self {
        Self {
            specular: 0.0,
            rim: 0.0,
            rim_shade: 0.0,
            hairline: 0.0,
            edge: 0.0,
            ..self
        }
    }

    /// `Glass.regular`: adaptive glass for bars, buttons, menus and anything with text.
    pub const fn regular() -> Self {
        Self {
            refraction: 0.7,
            depth: 30.0,
            dispersion: 0.2,
            frost: 10.0,
            splay: 0.2,
            specular: 0.3,
            rim: 0.157,
            rim_shade: 0.05,
            hairline: 0.0,
            edge: 0.2,
            shadow: Shadow {
                offset_y: 8.0,
                blur: 15.0,
                opacity: 0.06,
            },
            light_tone: Tone {
                lift: 0.0,
                luminance: 0.92,
                luminance_mix: 0.3,
                lighten: 0.2,
                darken_to: 0.75,
                darken: 0.1,
            },
            dark_tone: Tone {
                lift: 0.03,
                luminance: 0.25,
                luminance_mix: 0.2,
                lighten: 0.0,
                darken_to: 0.0,
                darken: 0.25,
            },
            adaptive: true,
            dim: 0.0,
            sat: 1.0,
            tint: [0.0; 4],
        }
    }

    /// LUCIDRA: the chrome glass the owner approved (ADR 0008, spike `chrome::lucidra_glass`):
    /// `regular`, never flipping with the content (labels follow the theme, not the photo),
    /// frost 13 pt (owner 2026-12-06: "a little more blur, similar to macOS Liquid Glass"), a
    /// deeper dark face (white text ≥ 6.7:1 over snow), a denser light face for light themes'
    /// dark labels over dark photos (owner 2026-12-07: the face follows the theme), and no drop
    /// shadow.
    pub const fn lucidra() -> Self {
        let regular = Self::regular();
        Self {
            frost: 13.0,
            light_tone: Tone {
                lift: 0.0,
                luminance: 0.94,
                luminance_mix: 0.6,
                lighten: 0.55,
                darken_to: 0.8,
                darken: 0.1,
            },
            dark_tone: Tone {
                lift: 0.02,
                luminance: 0.2,
                luminance_mix: 0.5,
                lighten: 0.0,
                darken_to: 0.1,
                darken: 0.5,
            },
            shadow: Shadow {
                offset_y: 0.0,
                blur: 0.0,
                opacity: 0.0,
            },
            ..regular
        }
    }
}

/// The glass looks Settings › Appearance › Glass offers (spec `docs/specs/glass-styles.md`).
/// Switching changes the material's values only: one pipeline serves all three.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Style {
    /// Option 5: stained with the theme's accent.
    #[default]
    Tinted,
    /// Option 1, the approved spike: `Material::lucidra()` over a full-resolution backdrop.
    Liquid,
    /// Option 6: near-black smoked glass with a lit rim.
    Smoked,
}

impl Style {
    /// The material of this style for a theme with `accent`, on a `dark` or light face.
    pub fn material(self, accent: iced::Color, dark: bool) -> Material {
        let base = Material::lucidra();
        match self {
            Style::Liquid => base,
            Style::Tinted => {
                let (a, b) = oklab_ab(accent);
                let (l, strength) = if dark { (0.32, 0.38) } else { (0.92, 0.26) };
                Material {
                    frost: 16.0,
                    refraction: 0.6,
                    tint: [l, a, b, strength],
                    ..base
                }
            }
            Style::Smoked => Material {
                frost: 14.0,
                refraction: 0.8,
                dispersion: 0.25,
                splay: 0.35,
                specular: 0.8,
                rim: 0.3,
                rim_shade: 0.1,
                hairline: 0.25,
                edge: 0.35,
                dark_tone: Tone {
                    lift: 0.0,
                    luminance: 0.08,
                    luminance_mix: 0.60,
                    lighten: 0.0,
                    darken_to: 0.03,
                    darken: 0.70,
                },
                light_tone: Tone {
                    lift: 0.0,
                    luminance: 0.97,
                    luminance_mix: 0.60,
                    lighten: 0.70,
                    darken_to: 0.85,
                    darken: 0.05,
                },
                sat: 0.8,
                ..base
            },
        }
    }
}

/// The a and b of an sRGB colour in OKLab (the shader's `oklab`, on the CPU).
fn oklab_ab(c: iced::Color) -> (f32, f32) {
    let lin = |v: f32| {
        if v <= 0.04045 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    };
    let (r, g, b) = (lin(c.r), lin(c.g), lin(c.b));
    let l = (0.412_221_47 * r + 0.536_332_55 * g + 0.051_445_995 * b).cbrt();
    let m = (0.211_903_5 * r + 0.680_699_5 * g + 0.107_396_96 * b).cbrt();
    let s = (0.088_302_46 * r + 0.281_718_88 * g + 0.629_978_7 * b).cbrt();
    (
        1.977_998_5 * l - 2.428_592_2 * m + 0.450_593_7 * s,
        0.025_904_037 * l + 0.782_771_8 * m - 0.808_675_8 * s,
    )
}

/// System-wide appearance shared by every glass in a scene.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Appearance {
    /// Dark colour scheme. Large regular glass follows it; small glass adapts to content.
    pub dark: bool,
    /// 0 = ultra clear, 0.5 = default, 1 = fully tinted.
    pub transparency: f32,
    /// Increase Contrast: stronger edges and a contrasting border.
    pub increase_contrast: bool,
    /// `false`: small glass follows `dark` like large glass (Lucidra's labels are always white).
    pub adapt_to_content: bool,
}

impl Appearance {
    /// LUCIDRA: the chrome's appearance: dark, non-adaptive (spike `chrome::appearance`).
    pub const LUCIDRA: Self = Self {
        dark: true,
        transparency: 0.5,
        increase_contrast: false,
        adapt_to_content: false,
    };
}

/// Material values after size and appearance adaptation, in points.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Resolved {
    pub material: Material,
    /// 0 = follow the colour scheme, 1 = flip with the backdrop.
    pub adapt: f32,
    pub contrast: f32,
}

/// How "thick" adaptive glass is, `0..=1`, from its smaller side in points.
pub fn thickness(min_side: f32) -> f32 {
    smoothstep(44.0, 320.0, min_side)
}

fn smoothstep(e0: f32, e1: f32, x: f32) -> f32 {
    let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn more_opaque(amount: f32, k: f32) -> f32 {
    if k >= 0.0 {
        amount + (1.0 - amount) * k
    } else {
        amount * (1.0 + k)
    }
}

/// Grey Apple's tinted dark glass settles on: `systemGray6` dark, `#1C1C1E`.
const NEAR_BLACK: f32 = 28.0 / 255.0;
const TINTED_DARKEN: f32 = 0.6;
const TINTED_LIGHTEN: f32 = 0.6;
const TINTED_MAX: f32 = 0.88;

/// Moves both faces toward Apple's "tinted" glass by `k` (`0..=1`).
fn tint_faces(m: &mut Material, k: f32) {
    let dark = &mut m.dark_tone;
    dark.darken_to += (NEAR_BLACK - dark.darken_to) * k;
    dark.darken = more_opaque(dark.darken, TINTED_DARKEN * k).min(TINTED_MAX.max(dark.darken));
    let light = &mut m.light_tone;
    light.lighten =
        more_opaque(light.lighten, TINTED_LIGHTEN * k).min(TINTED_MAX.max(light.lighten));
}

impl Material {
    /// Adapts the material to an element whose smaller side is `min_side` points.
    pub fn resolve(&self, min_side: f32, appearance: &Appearance) -> Resolved {
        let mut m = *self;
        let mut adapt = 0.0;
        if m.adaptive {
            // Apple: larger glass is "thicker" — deeper shadow, more lensing, softer
            // scattering, more opaque — and stops flipping light/dark.
            let tau = thickness(min_side);
            m.frost *= 1.0 + 0.6 * tau;
            m.depth *= 1.0 + 0.25 * tau;
            m.specular -= 0.05 * tau;
            // LUCIDRA: a shadow only grows where the material has one (Lucidra's has none).
            if m.shadow.opacity > 0.0 {
                m.shadow.blur += 33.0 * tau;
                m.shadow.opacity += 0.19 * tau;
            }
            m.light_tone.lighten += 0.55 * tau;
            m.light_tone.luminance_mix += 0.15 * tau;
            m.dark_tone.darken += 0.27 * tau;
            if appearance.adapt_to_content {
                adapt = 1.0 - smoothstep(0.0, 0.5, tau);
            }
        }
        let k = (appearance.transparency.clamp(0.0, 1.0) - 0.5) * 2.0;
        if k > 0.0 {
            m.frost *= (0.5 * k).exp2();
            tint_faces(&mut m, k);
            m.edge = (m.edge + 0.25 * k).min(1.0);
            m.rim += 0.08 * k;
            m.specular += 0.08 * k;
        } else {
            m.frost *= (1.1 * k).exp2();
            for tone in [&mut m.light_tone, &mut m.dark_tone] {
                tone.luminance_mix = more_opaque(tone.luminance_mix, 0.45 * k);
                tone.lighten = more_opaque(tone.lighten, 0.35 * k);
                tone.darken = more_opaque(tone.darken, 0.45 * k);
            }
        }
        let contrast = if appearance.increase_contrast {
            m.edge = (m.edge * 2.5).min(1.0);
            1.0
        } else {
            0.0
        };
        Resolved {
            material: m,
            adapt,
            contrast,
        }
    }
}

#[cfg(test)]
mod tests {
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
}
