// SPDX-License-Identifier: GPL-3.0-or-later
//! The OLED mode's look (spec `docs/specs/oled-mode.md`): its theme and the few helpers that
//! switch a surface, an outline or a fill to the OLED rule. `themes` re-exports them.

use iced::Color;

use super::themes::{Colours, Theme, c, current};

/// OLED is the theme in use (AC-OLED-4: pure black, no edge, white accent).
pub fn oled() -> bool {
    current().id == OLED.id
}

/// The fill of a tray (a panel's frame, the Viewer's toolbar): `track`, or black in OLED, where
/// `track` is only a control's grey (AC-OLED-4).
pub fn tray() -> Color {
    let t = c();
    match oled() {
        true => t.bg,
        false => t.track,
    }
}

/// The flat glass over media (`fixed::GLASS`): black at the same opacity in OLED, so over a black
/// page it is #000000 (AC-OLED-4).
pub fn glass() -> Color {
    let g = super::tokens::fixed::GLASS;
    match oled() {
        true => Color {
            a: g.a,
            ..Color::BLACK
        },
        false => g,
    }
}

/// The colour of a control's outline where it has one in the colour themes (a chip's, a field
/// group's, a card's 1 px line: `divider`): nothing in OLED, which has no outline anywhere
/// (AC-OLED-4). A rule between rows (`divider` as a fill) is not an outline and stays.
pub fn edge() -> Color {
    match oled() {
        true => Color::TRANSPARENT,
        false => c().divider,
    }
}

/// A scrollbar's thumb: the `rim` hairline colour, but in OLED (where `rim` is nothing) white 22 %.
pub fn scroller() -> Color {
    match oled() {
        true => Color::from_rgba(1.0, 1.0, 1.0, OLED_SCROLLER),
        false => c().rim,
    }
}

/// The scrollbar thumb's white in OLED.
pub const OLED_SCROLLER: f32 = 0.22;

/// The OLED mode's look (spec `docs/specs/oled-mode.md`, owner 2026-12-12 / 2026-12-13): every
/// surface `#000000`, no outline of any kind (`rim`, `elevated_border`, `keycap_border` and
/// `card_ring` are nothing), a white accent, grey text. It is a mode, not one of the colour
/// themes: it is not in `THEMES` (the pickers) and `resolve` returns it for `Mode::Oled`.
pub const OLED: Theme = Theme {
    id: "oled",
    name: "OLED",
    desc: "Pure black, no borders",
    light: false,
    swatch: [
        Color::from_rgb8(0, 0, 0),
        Color::from_rgb8(0x1a, 0x1a, 0x1a),
        Color::WHITE,
    ],
    c: Colours {
        bg: Color::from_rgb8(0, 0, 0),
        sidebar: Color::from_rgb8(0, 0, 0),
        widget: Color::from_rgb8(0, 0, 0),
        dropdown: Color::from_rgb8(0, 0, 0),
        // a control's fill (`themes::control`): white 8 % over black, opaque
        track: Color::from_rgb8(0x14, 0x14, 0x14),
        track_glass: Color::TRANSPARENT,
        canvas_dark: Color::from_rgb8(22, 24, 30),
        // a raised control: white 10 %, hover 15 %
        elevated: Color::from_rgb8(0x1a, 0x1a, 0x1a),
        elevated_hover: Color::from_rgb8(0x26, 0x26, 0x26),
        elevated_hi: Color::TRANSPARENT,
        elevated_border: Color::TRANSPARENT,
        card_idle: Color::TRANSPARENT,
        card_selected: Color::from_rgb8(0x1a, 0x1a, 0x1a),
        rim: Color::TRANSPARENT,
        divider: Color::from_rgba(1.0, 1.0, 1.0, 0.07),
        hover: Color::from_rgba(1.0, 1.0, 1.0, 0.05),
        keycap: Color::from_rgb8(0x1a, 0x1a, 0x1a),
        keycap_border: Color::TRANSPARENT,
        text: Color::WHITE,
        text_sub: Color::from_rgba(1.0, 1.0, 1.0, 0.72),
        text_muted: Color::from_rgba(1.0, 1.0, 1.0, 0.56),
        accent: Color::WHITE,
        accent_soft: Color::from_rgba(1.0, 1.0, 1.0, 0.14),
        card_ring: None,
    },
};
