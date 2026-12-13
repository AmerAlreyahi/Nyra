// Ported from OpenCircle (https://github.com/AmerAlreyahi/OpenCircle), src/shared/kit/mod.rs. MIT License, Copyright (c) 2026 Amer Zuher Alreyahi — see LICENSES/MIT-OpenCircle.txt. Lucidra modifications: GPL-3.0-or-later.
//! The one UI kit: tokens, themes, looks and motion, and one implementation
//! of each control (a component joins as its first screen uses it; each has a
//! gallery sheet, `testing::gallery`). Depends only on `iced` (with
//! `iced_selection` and `syntect` for the AI's answers), `std` and itself
//! (`arch_tests::kit_depends_only_on_tokens`); components read no
//! config and no clock (animation progress comes in as an `f32`).

pub mod height_of;
pub mod looks;
pub mod motion;
pub mod themes;
pub mod tokens;

pub mod anim;
pub mod button;
pub mod card;
pub mod chip;
pub mod choice_card;
pub mod chrome;
pub mod colour;
pub mod colour_picker;
pub mod compare_view;
pub mod context_menu;
pub mod dir;
pub mod divider;
pub mod dotted;
pub mod dropdown;
pub mod edge_slide;
pub mod empty_state;
pub mod error_card;
pub mod fade;
pub mod field;
pub mod float_player;
pub mod floating_card;
pub mod floating_toolbar;
pub mod focus;
pub mod glass;
pub mod grip;
pub mod header;
pub mod icon;
pub mod icon_button;
pub mod info_panel;
pub mod key_hint;
pub mod keycap;
pub mod logo;
pub mod media;
pub mod mini_player;
pub mod modal;
pub mod nav_card;
pub mod now_playing;
pub mod oled;
pub mod option_bar;
pub mod option_list;
pub mod page_head;
pub mod panel_frame;
pub mod popover;
pub mod progress;
pub mod scale;
pub mod scroll;
pub mod scrubber;
pub mod search_card;
pub mod section;
pub mod segmented;
pub mod setting_row;
pub mod side_panel;
pub mod sidebar;
pub mod slide_over;
pub mod slide_pages;
pub mod slider;
pub mod spinner;
pub mod surface;
pub mod table;
pub mod text;
pub mod text_area;
pub mod theme_preview;
pub mod toast;
pub mod tooltip;
pub mod waveform;
pub mod wrap;
pub mod zoom_input;

#[cfg(feature = "testing")]
pub mod testing;

/// The GPU renderer blends translucent colours in sRGB, as the design, the tiny-skia goldens and
/// OpenCircle do: iced's `web-colors` feature is on (kit `Cargo.toml`; ADR 0001 amendment
/// 2026-12-07). Without it wgpu blends in linear light and every token with alpha draws 2.5-3x
/// too strong on dark surfaces (`docs/design/research/2026-12-07-why-ms-photos-looks-better.md`
/// §2.1). The CPU goldens cannot see this, so the build itself refuses to go on without it.
pub const SRGB_BLENDING: bool = !iced::advanced::graphics::color::GAMMA_CORRECTION;
const _: () = assert!(
    SRGB_BLENDING,
    "iced's `web-colors` feature is off: translucent colours would blend in linear light"
);

#[cfg(test)]
mod oled_review_tests;
#[cfg(test)]
mod oled_tests;
#[cfg(test)]
mod zoom_input_tests;

#[cfg(test)]
mod tests {
    use super::themes::{self, Colours, DAYLIGHT, Mode, SAPPHIRE, THEMES};
    use super::{looks, tokens};
    use iced::Color;

    /// WCAG contrast of `fg` (laid over `bg` by its alpha) against opaque `bg`.
    fn contrast(fg: Color, bg: Color) -> f32 {
        let mix = |a: f32, b: f32| a * fg.a + b * (1.0 - fg.a);
        themes::contrast(
            Color::from_rgb(mix(fg.r, bg.r), mix(fg.g, bg.g), mix(fg.b, bg.b)),
            bg,
        )
    }

    fn materials(c: &Colours) -> [(&str, Color); 9] {
        [
            ("bg", c.bg),
            ("sidebar", c.sidebar),
            ("widget", c.widget),
            ("dropdown", c.dropdown),
            ("track", c.track),
            ("elevated", c.elevated),
            ("elevated_hover", c.elevated_hover),
            ("card_selected", c.card_selected),
            ("keycap", c.keycap),
        ]
    }

    /// AC-POLISH-1: the GPU renderer blends translucent colours in sRGB (`web-colors` on), as the
    /// goldens and the design; the build also refuses to compile without it (`SRGB_BLENDING`).
    #[test]
    fn ac_polish_1_gpu_blends_in_srgb() {
        const { assert!(super::SRGB_BLENDING) };
        const { assert!(!iced::advanced::graphics::color::GAMMA_CORRECTION) };
    }

    /// An Accent button's text reads on its fill in every theme (4.5:1):
    /// Daylight's blue took the dark text at 3.9:1 (owner, 2026-10-30: Snip's Copy).
    #[test]
    fn text_on_the_accent_reads_in_every_theme() {
        for t in THEMES {
            let on = themes::on(t.c.accent);
            let got = contrast(on, t.c.accent);
            assert!(got >= 4.5, "{}: {got:.2}", t.id);
        }
        assert_eq!(themes::on(DAYLIGHT.c.accent), Color::WHITE);
        assert_eq!(themes::on(SAPPHIRE.c.accent), tokens::fixed::ON_ACCENT);
    }

    #[test]
    fn every_surface_is_opaque_in_every_theme() {
        for t in THEMES {
            for (name, c) in materials(&t.c) {
                assert_eq!(c.a, 1.0, "{}.{name}", t.id);
            }
        }
    }

    /// Text reads on every surface it sits on: 4.5:1 (WCAG AA), secondary 3:1.
    #[test]
    fn text_is_readable_on_every_surface_in_every_theme() {
        for t in THEMES {
            for (name, s) in materials(&t.c).into_iter().take(6) {
                let (main, sub) = (contrast(t.c.text, s), contrast(t.c.text_sub, s));
                assert!(main >= 4.5, "{}: text on {name} {main:.2}", t.id);
                assert!(sub >= 3.0, "{}: text_sub on {name} {sub:.2}", t.id);
            }
        }
    }

    #[test]
    fn ids_are_unique_and_light_themes_ring_their_cards() {
        for (i, t) in THEMES.iter().enumerate() {
            assert!(THEMES[..i].iter().all(|o| o.id != t.id), "{}", t.id);
            assert_eq!(t.light, t.c.card_ring.is_some(), "{}", t.id);
        }
        for (i, l) in looks::LOOKS.iter().enumerate() {
            assert!(looks::LOOKS[..i].iter().all(|o| o.id != l.id), "{}", l.id);
        }
        assert_eq!(THEMES.iter().filter(|t| t.light).count(), 2);
    }

    /// AC-POLISH-2: Sapphire and Daylight use OpenCircle's own accents again (Iris dropped,
    /// owner 2026-12-07), with `accent_soft` and the light card ring derived as OpenCircle did,
    /// and the accent reads: text on it 4.5:1, the accent itself on the card (`widget`) 4.5:1.
    #[test]
    fn ac_polish_2_accents_are_opencircles_and_read() {
        let rgb = Color::from_rgb8;
        assert_eq!(SAPPHIRE.c.accent, rgb(0x38, 0xbd, 0xf8));
        assert_eq!(DAYLIGHT.c.accent, rgb(0x25, 0x63, 0xeb));
        assert_eq!(
            SAPPHIRE.c.accent_soft,
            Color::from_rgba8(0x38, 0xbd, 0xf8, 0.18)
        );
        assert_eq!(
            DAYLIGHT.c.accent_soft,
            Color::from_rgba8(0x25, 0x63, 0xeb, 0.12)
        );
        assert_eq!(
            DAYLIGHT.c.card_ring,
            Some(Color::from_rgba8(0x25, 0x63, 0xeb, 0.18))
        );
        for t in [&SAPPHIRE, &DAYLIGHT] {
            assert_eq!(t.swatch[2], t.c.accent, "{}: swatch", t.id);
            let on = contrast(themes::on(t.c.accent), t.c.accent);
            let glyph = contrast(t.c.accent, t.c.widget);
            assert!(on >= 4.5 && glyph >= 4.5, "{}: {on:.2} / {glyph:.2}", t.id);
        }
        // no theme keeps Iris
        for t in THEMES {
            assert_ne!(t.c.accent, rgb(0xb1, 0x97, 0xff), "{}", t.id);
            assert_ne!(t.c.accent, rgb(0x6a, 0x3f, 0xe0), "{}", t.id);
        }
    }

    /// The setup's tokens (before the kit) are the kit's Sapphire and Daylight, with OpenCircle's
    /// accents (`themes::accent`; owner, 2026-12-07: Iris dropped).
    #[test]
    fn sapphire_and_daylight_keep_the_setup_tokens() {
        let rgb = Color::from_rgb8;
        let rgba = Color::from_rgba8;
        let old = [
            (
                &SAPPHIRE.c,
                [
                    rgb(0x0c, 0x17, 0x2e),
                    rgb(0x07, 0x10, 0x21),
                    rgba(4, 10, 24, 0.46),
                    rgb(0x1c, 0x36, 0x64),
                    rgb(0x23, 0x42, 0x7a),
                    Color::TRANSPARENT,
                    rgba(155, 205, 255, 0.17),
                    rgba(155, 205, 255, 0.085),
                    rgba(155, 205, 255, 0.065),
                    rgb(0xf0, 0xf7, 0xff),
                    rgba(198, 222, 255, 0.66),
                    rgba(198, 222, 255, 0.42),
                    rgb(0x38, 0xbd, 0xf8),
                    rgba(56, 189, 248, 0.18),
                ],
            ),
            (
                &DAYLIGHT.c,
                [
                    rgb(0xf5, 0xf7, 0xfa),
                    rgb(0xe2, 0xe7, 0xf0),
                    rgba(15, 23, 42, 0.07),
                    Color::WHITE,
                    rgb(0xf8, 0xfa, 0xfc),
                    rgba(15, 23, 42, 0.08),
                    rgba(15, 23, 42, 0.11),
                    rgba(15, 23, 42, 0.075),
                    rgba(15, 23, 42, 0.045),
                    rgb(0x0f, 0x14, 0x1e),
                    rgba(15, 20, 30, 0.62),
                    rgba(15, 20, 30, 0.42),
                    rgb(0x25, 0x63, 0xeb),
                    rgba(37, 99, 235, 0.12),
                ],
            ),
        ];
        for (c, want) in old {
            let got = [
                c.bg,
                c.track,
                c.track_glass,
                c.elevated,
                c.elevated_hover,
                c.elevated_border,
                c.rim,
                c.divider,
                c.hover,
                c.text,
                c.text_sub,
                c.text_muted,
                c.accent,
                c.accent_soft,
            ];
            assert_eq!(got, want);
        }
        assert_eq!(tokens::fixed::ON_ACCENT, rgb(0x02, 0x06, 0x17));
    }

    #[test]
    fn resolve_picks_by_mode_and_falls_back() {
        let id = |m, os_dark| themes::resolve(m, "emerald", "sandstone", os_dark).id;
        assert_eq!(id(Mode::Dark, false), "emerald");
        assert_eq!(id(Mode::Light, true), "sandstone");
        assert_eq!(id(Mode::Auto, true), "emerald");
        assert_eq!(id(Mode::Auto, false), "sandstone");
        // unknown, or a pick of the other mode
        assert_eq!(themes::resolve(Mode::Dark, "nope", "", true).id, "sapphire");
        assert_eq!(
            themes::resolve(Mode::Light, "", "nope", true).id,
            "daylight"
        );
    }
}
