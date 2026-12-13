// Ported from OpenCircle (https://github.com/AmerAlreyahi/OpenCircle), src/shared/kit/themes.rs. MIT License, Copyright (c) 2026 Amer Zuher Alreyahi — see LICENSES/MIT-OpenCircle.txt. Lucidra modifications: GPL-3.0-or-later.
use iced::Color;

/// F-04: every theme has a Studio canvas; Daylight and Sapphire carry the design's `--cvbg`, the
/// rest take their own `track`.
#[test]
fn f04_every_theme_has_a_studio_canvas() {
    assert_eq!(super::THEMES.len(), 8);
    for t in super::THEMES {
        super::set(t);
        let want = match t.id {
            "daylight" => Color::from_rgb8(0xec, 0xef, 0xf5),
            "sapphire" => Color::from_rgb8(0x08, 0x10, 0x1f),
            _ => t.c.track,
        };
        assert_eq!(super::canvas(), want, "{}", t.id);
        assert_eq!(super::canvas().a, 1.0, "{}: opaque", t.id);
    }
    super::set(&super::SAPPHIRE);
}

/// AC-POLISH-3: surfaces part by tone. Dark themes: the window is `track`, cards `widget`, no
/// edge; light themes: the
/// window is `sidebar` (Daylight #eaeef4), cards white, no edge. Every card parts from its
/// window by tone or by that edge.
#[test]
fn ac_polish_3_cards_part_from_the_window_by_tone() {
    use super::{card_edge, contrast, window};
    for t in super::THEMES {
        super::set(t);
        let want = if t.light { t.c.sidebar } else { t.c.track };
        assert_eq!(window(), want, "{}", t.id);
        // AC-UXF-10: no card has an edge, so every card parts by tone
        assert!(card_edge().is_none(), "{}: edge", t.id);
        assert!(
            contrast(window(), t.c.widget) >= super::tone::PARTS,
            "{}",
            t.id
        );
    }
    super::set(&super::DAYLIGHT);
    assert_eq!(window(), Color::from_rgb8(0xea, 0xee, 0xf4));
    assert_eq!(super::c().widget, Color::WHITE);
    super::set(&super::SAPPHIRE);
}

/// AC-UXF-10: with no outline a menu parts from the card it opens over (`widget`) by tone
/// alone, in every theme.
#[test]
fn ac_uxf_10_a_menu_parts_from_its_card_by_tone() {
    for t in super::THEMES {
        assert!(
            super::contrast(t.c.dropdown, t.c.widget) >= super::tone::PARTS,
            "{}: {}",
            t.id,
            super::contrast(t.c.dropdown, t.c.widget)
        );
    }
}

/// AC-TC-1 / AC-OLED-2: the removed themes are gone and Midnight OLED left the list (it is a
/// mode now): the other eight keep their order, six dark and two light.
#[test]
fn ac_oled_2_eight_themes_in_order_and_midnight_is_gone() {
    let ids: Vec<_> = super::THEMES.iter().map(|t| t.id).collect();
    assert_eq!(
        ids,
        [
            "sapphire",
            "titanium",
            "amethyst",
            "emerald",
            "rose",
            "graphite",
            "daylight",
            "sandstone"
        ]
    );
}

/// A solid release (glass returns with the GPU renderer): no card
/// promises glass.
#[test]
fn no_theme_promises_glass() {
    for t in super::THEMES {
        let d = t.desc.to_lowercase();
        for word in [
            "glass",
            "translucent",
            "refraction",
            "mica",
            "frost",
            "blur",
        ] {
            assert!(!d.contains(word), "{}: {}", t.name, t.desc);
        }
    }
}
