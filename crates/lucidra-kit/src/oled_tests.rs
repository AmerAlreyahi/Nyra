// SPDX-License-Identifier: GPL-3.0-or-later
//! AC-OLED-4 / AC-OLED-7 (spec `docs/specs/oled-mode.md`): in the OLED mode every surface the kit
//! draws is exactly `#000000` and has no edge. Each surface is rendered empty on the black window:
//! with no content, any pixel that is not black is an outline, a ring, a lit rim or a tone.
//! (The same surfaces render in Sapphire as a control: the test must be able to see an edge.)

use iced::widget::{Space, container};
use iced::{Element, Length};

use crate::themes::{self, OLED, SAPPHIRE, Theme};
use crate::{chrome, floating_card, modal, option_list, surface, testing::shot};

const W: u32 = 160;
const H: u32 = 100;

fn empty<'a>() -> Element<'a, ()> {
    Space::new().width(Length::Fill).height(Length::Fill).into()
}

/// Every kit surface, drawn empty and centred in a window of the theme's own tone (a `name` each).
fn surfaces() -> Vec<(&'static str, Element<'static, ()>)> {
    let boxed = |e: Element<'static, ()>| -> Element<'static, ()> {
        container(e)
            .width(Length::Fixed(100.0))
            .height(Length::Fixed(60.0))
            .into()
    };
    vec![
        (
            "floating card",
            boxed(
                container(empty())
                    .style(|_| floating_card::card_style(18.0))
                    .into(),
            ),
        ),
        ("pane", boxed(floating_card::pane(empty(), 12.0).into())),
        (
            "dialog card",
            boxed(container(empty()).style(|_| modal::card_style(12.0)).into()),
        ),
        (
            "menu",
            boxed(option_list::floating_menu(vec![
                Space::new().height(40).into(),
            ])),
        ),
        (
            "tooltip pill",
            boxed(surface::tooltip_pill::<()>("").into()),
        ),
        (
            "chrome bar",
            boxed(chrome::bar(vec![vec![
                Space::new().width(30).height(30).into(),
            ]])),
        ),
        ("chrome panel", boxed(chrome::panel(empty()))),
        (
            "tray",
            boxed(chrome::tray(vec![vec![
                Space::new().width(30).height(30).into(),
            ]])),
        ),
    ]
}

fn pixels(theme: &'static Theme, view: Element<'static, ()>) -> Vec<u8> {
    themes::set(theme);
    let centred = container(view).center(Length::Fill);
    let px = shot::render(centred.into(), W, H);
    themes::set(&SAPPHIRE);
    px
}

fn off_black(px: &[u8]) -> usize {
    px.chunks(4).filter(|p| p[..3] != [0, 0, 0]).count()
}

/// AC-OLED-7: every kit surface in OLED is exactly #000000 end to end: its interior, and no pixel on
/// its outer edge differs from black (no border, ring, rim or tone).
#[test]
fn ac_oled_7_every_surface_is_black_with_no_edge() {
    for (name, view) in surfaces() {
        let px = pixels(&OLED, view);
        assert_eq!(
            off_black(&px),
            0,
            "{name}: OLED pixels that are not #000000"
        );
    }
}

/// The control: the same surfaces on Sapphire are not all one tone (the test can see an edge).
#[test]
fn ac_oled_7_the_test_sees_a_surface_in_a_coloured_theme() {
    for (name, view) in surfaces() {
        let px = pixels(&SAPPHIRE, view);
        let bg = &px[..4];
        let differs = px.chunks(4).any(|p| p != bg);
        assert!(differs, "{name}: nothing drawn in Sapphire");
    }
}

/// Themes tests moved here.
mod themes_oled {
    use super::*;
    use iced::Color;

    /// AC-OLED-4 / AC-OLED-5: OLED's surfaces are all #000000, nothing draws an outline (`rim`,
    /// `elevated_border`, `keycap_border`, `elevated_hi`, `card_ring` are nothing), the accent is
    /// white with black text, and a menu separator stays at or under 8 % white.
    #[test]
    fn ac_oled_4_surfaces_are_black_and_nothing_has_an_outline() {
        use themes::on;
        let c = &OLED.c;
        let black = Color::BLACK;
        for (name, fill) in [
            ("bg", c.bg),
            ("sidebar", c.sidebar),
            ("widget", c.widget),
            ("dropdown", c.dropdown),
        ] {
            assert_eq!(fill, black, "{name}");
        }
        for (name, edge) in [
            ("rim", c.rim),
            ("elevated_border", c.elevated_border),
            ("elevated_hi", c.elevated_hi),
            ("keycap_border", c.keycap_border),
        ] {
            assert_eq!(edge.a, 0.0, "{name}");
        }
        assert!(c.card_ring.is_none());
        assert!(c.divider.a <= 0.08, "menu separators at most 8 % white");
        themes::set(&OLED);
        assert!(themes::oled());
        assert_eq!(themes::window(), black);
        assert_eq!(themes::canvas(), black);
        assert_eq!(c.track, black);
        assert_eq!(
            themes::control().into_rgba8()[..3],
            [0x14; 3],
            "a control keeps its grey"
        );
        assert!(themes::card_edge().is_none() && themes::dialog_edge().is_none());
        assert_eq!(themes::glass().r, 0.0, "the chrome's glass is black");
        // AC-OLED-5: white accent, black text on it, faint white hover (~5 %) and selection (~10 %)
        assert_eq!(c.accent, Color::WHITE);
        assert_eq!(on(c.accent), Color::BLACK);
        assert_eq!(
            c.hover,
            Color {
                a: 0.05,
                ..Color::WHITE
            }
        );
        assert_eq!(
            themes::selected(),
            Color {
                a: 0.10,
                ..Color::WHITE
            }
        );
        themes::set(&SAPPHIRE);
        assert!(!themes::oled());
    }

    /// AC-OLED-5 / AC-OLED-7: text, secondary and muted text read on black (and on a control's
    /// grey) at 4.5:1 or more, the accent and its text too. The numbers are listed in the spec.
    #[test]
    fn ac_oled_5_contrast_of_text_and_accent() {
        use themes::{contrast, on};
        let c = &OLED.c;
        let black = Color::BLACK;
        // text over a surface at its alpha: the composite is the colour times alpha
        let over = |t: Color, bg: Color| {
            Color::from_rgb(
                t.r * t.a + bg.r - bg.r * t.a,
                t.g * t.a + bg.g - bg.g * t.a,
                t.b * t.a + bg.b - bg.b * t.a,
            )
        };
        for bg in [black, c.track, c.elevated] {
            for (name, fg) in [
                ("text", c.text),
                ("text_sub", over(c.text_sub, bg)),
                ("text_muted", over(c.text_muted, bg)),
                ("accent", c.accent),
            ] {
                let got = contrast(fg, bg);
                assert!(got >= 4.5, "{name} on {bg:?}: {got:.2}");
            }
        }
        assert!(contrast(on(c.accent), c.accent) >= 4.5);
    }

    /// AC-OLED-1 / AC-OLED-3: `Mode::Oled` is the OLED look whatever the picks; Auto follows the OS.
    #[test]
    fn ac_oled_1_the_oled_mode_ignores_the_colour_themes() {
        for (dark, light, os) in [("sapphire", "daylight", true), ("nope", "", false)] {
            assert_eq!(
                themes::resolve(themes::Mode::Oled, dark, light, os).id,
                "oled"
            );
        }
        assert_eq!(
            themes::resolve(themes::Mode::Auto, "emerald", "daylight", true).id,
            "emerald"
        );
        // a stale "midnight" pick resolves to Sapphire (the settings migration turns it into OLED)
        assert_eq!(
            themes::resolve(themes::Mode::Dark, "midnight", "daylight", true).id,
            "sapphire"
        );
    }
}
