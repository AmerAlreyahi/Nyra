// Ported from OpenCircle (https://github.com/AmerAlreyahi/OpenCircle), src/shared/kit/themes.rs. MIT License, Copyright (c) 2026 Amer Zuher Alreyahi — see LICENSES/MIT-OpenCircle.txt. Lucidra modifications: GPL-3.0-or-later.
//! The design's 12 app themes as data (`newdesing/styles/tokens.css`, solid
//! values; names from `core/theme-context.js`), and the theme in use.
//! Glass values and shadows are not ported: the CPU renderer draws neither
//! (glass returns with the GPU renderer). Field names follow the design's
//! variables (`--app-bg-solid` = `bg`, `--ui-elevated-bg` = `elevated`, …).

use std::cell::Cell;

use iced::Color;

pub struct Theme {
    pub id: &'static str,
    pub name: &'static str,
    pub desc: &'static str,
    pub light: bool,
    /// The theme card's three dots: background, elevated, accent.
    pub swatch: [Color; 3],
    pub c: Colours,
}

#[derive(Debug, PartialEq)]
pub struct Colours {
    /// `--app-*-solid`: the opaque surfaces (`Material`).
    pub bg: Color,
    pub sidebar: Color,
    pub widget: Color,
    pub dropdown: Color,
    pub track: Color,
    /// `--app-track-glass`: a recessed panel laid over a window (the setup's progress).
    pub track_glass: Color,
    /// The Studio's dark stage (Settings > Studio > Background > Dark): the same in every theme.
    pub canvas_dark: Color,
    /// `--ui-elevated-*`: buttons, the chosen segment; `elevated_hi` is the 1 px top line.
    pub elevated: Color,
    pub elevated_hover: Color,
    pub elevated_hi: Color,
    pub elevated_border: Color,
    /// `--ui-card-*`; light themes ring a selected card in `card_ring`.
    pub card_idle: Color,
    pub card_selected: Color,
    pub card_ring: Option<Color>,
    /// `--app-rim-border`, `--app-divider`, `--app-hover-bg`, `--app-keycap-*`.
    pub rim: Color,
    pub divider: Color,
    pub hover: Color,
    pub keycap: Color,
    pub keycap_border: Color,
    pub text: Color,
    pub text_sub: Color,
    pub text_muted: Color,
    pub accent: Color,
    pub accent_soft: Color,
}

/// The OS mode setting: Light / Dark / System.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    System,
    Light,
    Dark,
}

thread_local! {
    /// The UI thread's theme (tests render several side by side, one per thread).
    static CURRENT: Cell<&'static Theme> = const { Cell::new(&SAPPHIRE) };
}

/// The theme in use (inside a `fade` scope: its faded copy, every colour at the scope's alpha).
pub fn current() -> &'static Theme {
    super::fade::theme(CURRENT.get())
}

/// The theme set (`set`), unfaded: what a scope that switches theme restores.
pub fn base() -> &'static Theme {
    CURRENT.get()
}

pub fn set(theme: &'static Theme) {
    CURRENT.set(theme);
}

/// The colours of the theme in use (what the components draw with).
pub fn c() -> &'static Colours {
    &current().c
}

/// The Studio's canvas behind the picture: the design's `--cvbg` where it has one (Daylight #eceff5,
/// Sapphire #08101f), else the theme's `track`.
pub fn canvas() -> Color {
    let t = current();
    match t.id {
        "daylight" => Color::from_rgb8(0xec, 0xef, 0xf5),
        "sapphire" => Color::from_rgb8(0x08, 0x10, 0x1f),
        _ => t.c.track,
    }
}

/// Surfaces separate by tone, not by outlines (polish, owner-approved 2026-12-07; proposal §3.2):
/// the window (gutters and title bar) is the darker tone, the floating cards are `widget`.
pub mod tone {
    /// Below this contrast between the window and a card the tones alone do not part them
    /// (Midnight OLED: 1:1), so the card keeps a faint edge (`CARD_EDGE`).
    pub const PARTS: f32 = 1.08;
    /// The faint edge of a card whose tone does not part it from the window: white 7 %.
    pub const CARD_EDGE: f32 = 0.07;
    /// A box raised inside a card (a Settings section): white 3 % on dark themes, `#0f172a`
    /// 2.5 % on light ones; no border.
    pub const RAISED_DARK: f32 = 0.03;
    pub const RAISED_LIGHT: f32 = 0.025;
    /// A dialog's outer frame on a dark theme: a white 10 % edge (a dimmed dark app and a dark
    /// card are only ~1.2:1 apart). Light themes: none (a white card on the dimmed app, 5:1).
    pub const DIALOG_EDGE: f32 = 0.10;
}

/// The window's own tone, behind the floating cards: `track` on dark themes, `sidebar` on light
/// ones (Daylight `#eaeef4`).
pub fn window() -> Color {
    let t = current();
    match t.light {
        true => t.c.sidebar,
        false => t.c.track,
    }
}

/// A floating card's edge: none where its tone parts it from the window, else white 7 %
/// (Midnight OLED only).
pub fn card_edge() -> Option<Color> {
    // AC-UXF-10: no card has an edge in any theme; Midnight's cards have a tone of their own
    None
}

/// The fill of a box raised inside a card (`tone::RAISED_*`).
pub fn raised() -> Color {
    super::fade::apply(match current().light {
        true => Color::from_rgba8(0x0f, 0x17, 0x2a, tone::RAISED_LIGHT),
        false => Color::from_rgba(1.0, 1.0, 1.0, tone::RAISED_DARK),
    })
}

/// The open row's soft tint (polish 2026-12-07, proposal §3.4): the accent at 16 % on dark
/// themes, 10 % on light ones (Sapphire `#16385b` on its card, Daylight `#e9effd`), with the
/// 3 x 16 accent bar at the row's start (`sidebar::bar`). Not a heavy fill.
pub fn selected() -> Color {
    let alpha = match current().light {
        true => SELECTED_LIGHT,
        false => SELECTED_DARK,
    };
    Color {
        a: alpha,
        ..c().accent
    }
}

/// `selected`'s alpha on dark and light themes.
pub const SELECTED_DARK: f32 = 0.16;
pub const SELECTED_LIGHT: f32 = 0.10;

/// A nav row's label while it is not the open page: the text at 80 % (polish 2026-12-07, proposal
/// §3.3: 9.9-12:1; `text_sub` stays for counts, group headings and secondary text, so the
/// headings are quieter than the rows).
pub fn nav_ink() -> Color {
    Color {
        a: 0.80,
        ..c().text
    }
}

/// A filled field's fill (the title bar's search, polish 2026-12-07): white 7 % on dark themes,
/// `#0f172a` 5 % on light ones.
pub fn field_fill() -> Color {
    match current().light {
        true => Color::from_rgba8(0x0f, 0x17, 0x2a, 0.05),
        false => Color::from_rgba(1.0, 1.0, 1.0, 0.07),
    }
}

/// A dialog frame's edge: white 10 % on dark themes, none on light ones.
pub fn dialog_edge() -> Option<Color> {
    // AC-UXF-10: no edge; the dialog parts by its shadow and tone
    None
}

/// The text on a `fill` (an Accent button's): the kit's dark `ON_ACCENT`, or
/// white where that reads under 4.5:1 (Daylight's blue: 3.9:1 dark, 5.2:1
/// white).
pub fn on(fill: Color) -> Color {
    let dark = super::tokens::fixed::ON_ACCENT;
    match contrast(dark, fill) >= 4.5 {
        true => dark,
        false => Color::WHITE,
    }
}

/// WCAG contrast of two opaque colours.
pub fn contrast(a: Color, b: Color) -> f32 {
    let lum = |c: Color| {
        let f = |v: f32| match v <= 0.04045 {
            true => v / 12.92,
            false => ((v + 0.055) / 1.055).powf(2.4),
        };
        0.2126 * f(c.r) + 0.7152 * f(c.g) + 0.0722 * f(c.b)
    };
    let (a, b) = (lum(a), lum(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

/// The theme to show: the dark pick or the light pick (theme ids) by `mode`,
/// `System` following the OS. An unknown id, or one of the other mode, falls
/// back to Sapphire / Daylight.
pub fn resolve(mode: Mode, dark: &str, light: &str, os_dark: bool) -> &'static Theme {
    let light_mode = match mode {
        Mode::Light => true,
        Mode::Dark => false,
        Mode::System => !os_dark,
    };
    let (id, fallback) = match light_mode {
        true => (light, &DAYLIGHT),
        false => (dark, &SAPPHIRE),
    };
    THEMES
        .into_iter()
        .find(|t| t.id == id && t.light == light_mode)
        .unwrap_or(fallback)
}

/// Daylight's and Sapphire's accent: OpenCircle's own blues again (owner, 2026-12-07: Iris dropped;
/// the values before commit a3d5f6f). ONE token per theme kind, so a later change of accent is a
/// change here: Daylight's (light) and Sapphire's (dark) accent, `accent_soft` and light
/// `card_ring` are all derived from these, as OpenCircle derived them (12 % / 18 % / 18 %).
pub mod accent {
    /// Daylight: `#2563eb` (white text on it: 5.2:1; on the white card: 5.2:1).
    pub const LIGHT: (u8, u8, u8) = (0x25, 0x63, 0xeb);
    /// Sapphire: `#38bdf8` (`ON_ACCENT` text on it: 9.4:1; on the `widget` card: 7.6:1).
    pub const DARK: (u8, u8, u8) = (0x38, 0xbd, 0xf8);
    /// `accent_soft`'s alpha on a light and a dark theme, and a light theme's card ring.
    pub const SOFT_LIGHT: f32 = 0.12;
    pub const SOFT_DARK: f32 = 0.18;
    pub const RING_LIGHT: f32 = 0.18;
}

const fn rgb((r, g, b): (u8, u8, u8)) -> Color {
    Color::from_rgb8(r, g, b)
}

const fn rgba((r, g, b): (u8, u8, u8), a: f32) -> Color {
    Color::from_rgba8(r, g, b, a)
}

pub const TITANIUM: Theme = Theme {
    id: "titanium",
    name: "Titanium",
    desc: "Warm brushed gunmetal",
    light: false,
    swatch: [
        Color::from_rgb8(0x18, 0x18, 0x1b),
        Color::from_rgb8(0x32, 0x31, 0x38),
        Color::from_rgb8(0xf5, 0xd0, 0x8a),
    ],
    c: Colours {
        bg: Color::from_rgb8(0x18, 0x18, 0x1b),
        sidebar: Color::from_rgb8(0x13, 0x13, 0x16),
        widget: Color::from_rgb8(0x1d, 0x1d, 0x21),
        dropdown: Color::from_rgb8(0x27, 0x27, 0x2c),
        track: Color::from_rgb8(0x10, 0x10, 0x13),
        track_glass: Color::from_rgba8(11, 11, 14, 0.45),
        canvas_dark: Color::from_rgb8(22, 24, 30),
        elevated: Color::from_rgb8(0x32, 0x31, 0x38),
        elevated_hover: Color::from_rgb8(0x3b, 0x3a, 0x42),
        elevated_hi: Color::from_rgba8(255, 248, 235, 0.10),
        elevated_border: Color::TRANSPARENT,
        card_idle: Color::from_rgba8(12, 12, 15, 0.36),
        card_selected: Color::from_rgb8(0x32, 0x31, 0x38),
        rim: Color::from_rgba8(255, 248, 235, 0.14),
        divider: Color::from_rgba8(255, 248, 235, 0.075),
        hover: Color::from_rgba8(255, 248, 235, 0.055),
        keycap: Color::from_rgb8(0x27, 0x27, 0x2c),
        keycap_border: Color::from_rgba8(255, 248, 235, 0.15),
        text: Color::from_rgb8(0xfa, 0xf8, 0xf5),
        text_sub: Color::from_rgba8(235, 230, 220, 0.64),
        text_muted: Color::from_rgba8(235, 230, 220, 0.42),
        accent: Color::from_rgb8(0xf5, 0xd0, 0x8a),
        accent_soft: Color::from_rgba8(245, 208, 138, 0.16),
        card_ring: None,
    },
};

pub const SAPPHIRE: Theme = Theme {
    id: "sapphire",
    name: "Sapphire",
    desc: "Deep cobalt blue",
    light: false,
    swatch: [
        Color::from_rgb8(0x0c, 0x17, 0x2e),
        Color::from_rgb8(0x1c, 0x36, 0x64),
        rgb(accent::DARK),
    ],
    c: Colours {
        bg: Color::from_rgb8(0x0c, 0x17, 0x2e),
        sidebar: Color::from_rgb8(0x09, 0x12, 0x24),
        widget: Color::from_rgb8(0x10, 0x1f, 0x3d),
        dropdown: Color::from_rgb8(0x19, 0x29, 0x49),
        track: Color::from_rgb8(0x07, 0x10, 0x21),
        track_glass: Color::from_rgba8(4, 10, 24, 0.46),
        canvas_dark: Color::from_rgb8(22, 24, 30),
        elevated: Color::from_rgb8(0x1c, 0x36, 0x64),
        elevated_hover: Color::from_rgb8(0x23, 0x42, 0x7a),
        elevated_hi: Color::from_rgba8(155, 205, 255, 0.13),
        elevated_border: Color::TRANSPARENT,
        card_idle: Color::from_rgba8(5, 12, 28, 0.40),
        card_selected: Color::from_rgb8(0x1c, 0x36, 0x64),
        rim: Color::from_rgba8(155, 205, 255, 0.17),
        divider: Color::from_rgba8(155, 205, 255, 0.085),
        hover: Color::from_rgba8(155, 205, 255, 0.065),
        keycap: Color::from_rgb8(0x15, 0x29, 0x4d),
        keycap_border: Color::from_rgba8(155, 205, 255, 0.18),
        text: Color::from_rgb8(0xf0, 0xf7, 0xff),
        text_sub: Color::from_rgba8(198, 222, 255, 0.66),
        text_muted: Color::from_rgba8(198, 222, 255, 0.42),
        accent: rgb(accent::DARK),
        accent_soft: rgba(accent::DARK, accent::SOFT_DARK),
        card_ring: None,
    },
};

pub const AMETHYST: Theme = Theme {
    id: "amethyst",
    name: "Amethyst",
    desc: "Velvet iris & violet",
    light: false,
    swatch: [
        Color::from_rgb8(0x17, 0x10, 0x29),
        Color::from_rgb8(0x32, 0x21, 0x56),
        Color::from_rgb8(0xc0, 0x84, 0xfc),
    ],
    c: Colours {
        bg: Color::from_rgb8(0x17, 0x10, 0x29),
        sidebar: Color::from_rgb8(0x12, 0x0c, 0x20),
        widget: Color::from_rgb8(0x1d, 0x14, 0x33),
        dropdown: Color::from_rgb8(0x29, 0x1d, 0x41),
        track: Color::from_rgb8(0x0d, 0x08, 0x18),
        track_glass: Color::from_rgba8(10, 5, 20, 0.46),
        canvas_dark: Color::from_rgb8(22, 24, 30),
        elevated: Color::from_rgb8(0x32, 0x21, 0x56),
        elevated_hover: Color::from_rgb8(0x3d, 0x29, 0x68),
        elevated_hi: Color::from_rgba8(216, 190, 255, 0.12),
        elevated_border: Color::TRANSPARENT,
        card_idle: Color::from_rgba8(11, 6, 22, 0.40),
        card_selected: Color::from_rgb8(0x32, 0x21, 0x56),
        rim: Color::from_rgba8(205, 175, 255, 0.16),
        divider: Color::from_rgba8(205, 175, 255, 0.085),
        hover: Color::from_rgba8(205, 175, 255, 0.065),
        keycap: Color::from_rgb8(0x26, 0x18, 0x42),
        keycap_border: Color::from_rgba8(205, 175, 255, 0.18),
        text: Color::from_rgb8(0xf7, 0xf3, 0xff),
        text_sub: Color::from_rgba8(224, 208, 255, 0.65),
        text_muted: Color::from_rgba8(224, 208, 255, 0.42),
        accent: Color::from_rgb8(0xc0, 0x84, 0xfc),
        accent_soft: Color::from_rgba8(192, 132, 252, 0.18),
        card_ring: None,
    },
};

pub const EMERALD: Theme = Theme {
    id: "emerald",
    name: "Emerald",
    desc: "Deep forest jade",
    light: false,
    swatch: [
        Color::from_rgb8(0x0b, 0x1f, 0x1c),
        Color::from_rgb8(0x17, 0x40, 0x38),
        Color::from_rgb8(0x34, 0xd3, 0x99),
    ],
    c: Colours {
        bg: Color::from_rgb8(0x0b, 0x1f, 0x1c),
        sidebar: Color::from_rgb8(0x08, 0x17, 0x15),
        widget: Color::from_rgb8(0x0f, 0x29, 0x25),
        dropdown: Color::from_rgb8(0x16, 0x33, 0x2e),
        track: Color::from_rgb8(0x06, 0x12, 0x10),
        track_glass: Color::from_rgba8(4, 15, 13, 0.46),
        canvas_dark: Color::from_rgb8(22, 24, 30),
        elevated: Color::from_rgb8(0x17, 0x40, 0x38),
        elevated_hover: Color::from_rgb8(0x1d, 0x4f, 0x45),
        elevated_hi: Color::from_rgba8(150, 242, 208, 0.12),
        elevated_border: Color::TRANSPARENT,
        card_idle: Color::from_rgba8(4, 15, 13, 0.40),
        card_selected: Color::from_rgb8(0x17, 0x40, 0x38),
        rim: Color::from_rgba8(140, 235, 200, 0.16),
        divider: Color::from_rgba8(140, 235, 200, 0.08),
        hover: Color::from_rgba8(140, 235, 200, 0.06),
        keycap: Color::from_rgb8(0x12, 0x31, 0x2b),
        keycap_border: Color::from_rgba8(140, 235, 200, 0.18),
        text: Color::from_rgb8(0xef, 0xfd, 0xf9),
        text_sub: Color::from_rgba8(196, 240, 226, 0.64),
        text_muted: Color::from_rgba8(196, 240, 226, 0.42),
        accent: Color::from_rgb8(0x34, 0xd3, 0x99),
        accent_soft: Color::from_rgba8(52, 211, 153, 0.18),
        card_ring: None,
    },
};

pub const ROSE: Theme = Theme {
    id: "rose",
    name: "Rose Quartz",
    desc: "Warm dusk crimson",
    light: false,
    swatch: [
        Color::from_rgb8(0x23, 0x12, 0x1b),
        Color::from_rgb8(0x48, 0x21, 0x33),
        Color::from_rgb8(0xfb, 0x71, 0x85),
    ],
    c: Colours {
        bg: Color::from_rgb8(0x23, 0x12, 0x1b),
        sidebar: Color::from_rgb8(0x1a, 0x0d, 0x14),
        widget: Color::from_rgb8(0x2c, 0x16, 0x22),
        dropdown: Color::from_rgb8(0x38, 0x1f, 0x2c),
        track: Color::from_rgb8(0x13, 0x09, 0x0e),
        track_glass: Color::from_rgba8(16, 7, 12, 0.46),
        canvas_dark: Color::from_rgb8(22, 24, 30),
        elevated: Color::from_rgb8(0x48, 0x21, 0x33),
        elevated_hover: Color::from_rgb8(0x57, 0x28, 0x3e),
        elevated_hi: Color::from_rgba8(254, 205, 211, 0.12),
        elevated_border: Color::TRANSPARENT,
        card_idle: Color::from_rgba8(16, 7, 12, 0.40),
        card_selected: Color::from_rgb8(0x48, 0x21, 0x33),
        rim: Color::from_rgba8(254, 205, 211, 0.16),
        divider: Color::from_rgba8(254, 205, 211, 0.08),
        hover: Color::from_rgba8(254, 205, 211, 0.06),
        keycap: Color::from_rgb8(0x36, 0x19, 0x27),
        keycap_border: Color::from_rgba8(254, 205, 211, 0.18),
        text: Color::from_rgb8(0xff, 0xf2, 0xf5),
        text_sub: Color::from_rgba8(248, 210, 220, 0.65),
        text_muted: Color::from_rgba8(248, 210, 220, 0.42),
        accent: Color::from_rgb8(0xfb, 0x71, 0x85),
        accent_soft: Color::from_rgba8(251, 113, 133, 0.18),
        card_ring: None,
    },
};

pub const GRAPHITE: Theme = Theme {
    id: "graphite",
    name: "Graphite",
    desc: "Calm neutral carbon",
    light: false,
    swatch: [
        Color::from_rgb8(0x1f, 0x22, 0x28),
        Color::from_rgb8(0x34, 0x39, 0x44),
        Color::from_rgb8(0x94, 0xa3, 0xb8),
    ],
    c: Colours {
        bg: Color::from_rgb8(0x1f, 0x22, 0x28),
        sidebar: Color::from_rgb8(0x18, 0x1a, 0x1f),
        widget: Color::from_rgb8(0x26, 0x29, 0x30),
        dropdown: Color::from_rgb8(0x2e, 0x32, 0x3a),
        track: Color::from_rgb8(0x13, 0x15, 0x19),
        track_glass: Color::from_rgba8(14, 15, 18, 0.44),
        canvas_dark: Color::from_rgb8(22, 24, 30),
        elevated: Color::from_rgb8(0x34, 0x39, 0x44),
        elevated_hover: Color::from_rgb8(0x3e, 0x44, 0x51),
        elevated_hi: Color::from_rgba8(255, 255, 255, 0.09),
        elevated_border: Color::TRANSPARENT,
        card_idle: Color::from_rgba8(15, 17, 21, 0.36),
        card_selected: Color::from_rgb8(0x34, 0x39, 0x44),
        rim: Color::from_rgba8(255, 255, 255, 0.13),
        divider: Color::from_rgba8(255, 255, 255, 0.07),
        hover: Color::from_rgba8(255, 255, 255, 0.055),
        keycap: Color::from_rgb8(0x2b, 0x2f, 0x38),
        keycap_border: Color::from_rgba8(255, 255, 255, 0.15),
        text: Color::from_rgb8(0xe6, 0xe8, 0xec),
        text_sub: Color::from_rgba8(200, 205, 215, 0.64),
        text_muted: Color::from_rgba8(200, 205, 215, 0.42),
        accent: Color::from_rgb8(0x94, 0xa3, 0xb8),
        accent_soft: Color::from_rgba8(148, 163, 184, 0.18),
        card_ring: None,
    },
};

pub const MIDNIGHT: Theme = Theme {
    id: "midnight",
    name: "Midnight OLED",
    desc: "Pitch-black high contrast",
    light: false,
    swatch: [
        Color::from_rgb8(0x00, 0x00, 0x00),
        Color::from_rgb8(0x17, 0x20, 0x33),
        Color::from_rgb8(0x38, 0xbd, 0xf8),
    ],
    c: Colours {
        bg: Color::from_rgb8(0, 0, 0),
        sidebar: Color::from_rgb8(0, 0, 0),
        widget: Color::from_rgb8(0x12, 0x12, 0x14),
        dropdown: Color::from_rgb8(0x1e, 0x1e, 0x20),
        track: Color::from_rgb8(0, 0, 0),
        track_glass: Color::from_rgba8(0, 0, 0, 0.58),
        canvas_dark: Color::from_rgb8(22, 24, 30),
        elevated: Color::from_rgb8(0x17, 0x20, 0x33),
        elevated_hover: Color::from_rgb8(0x1e, 0x2a, 0x42),
        elevated_hi: Color::from_rgba8(125, 211, 252, 0.12),
        elevated_border: Color::TRANSPARENT,
        card_idle: Color::from_rgba8(0, 0, 0, 0.55),
        card_selected: Color::from_rgb8(0x17, 0x20, 0x33),
        rim: Color::from_rgba8(255, 255, 255, 0.13),
        divider: Color::from_rgba8(255, 255, 255, 0.07),
        hover: Color::from_rgba8(255, 255, 255, 0.05),
        keycap: Color::from_rgb8(0x11, 0x17, 0x26),
        keycap_border: Color::from_rgba8(255, 255, 255, 0.15),
        text: Color::from_rgb8(0xff, 0xff, 0xff),
        text_sub: Color::from_rgba8(203, 213, 225, 0.64),
        text_muted: Color::from_rgba8(203, 213, 225, 0.56),
        accent: Color::from_rgb8(0x38, 0xbd, 0xf8),
        accent_soft: Color::from_rgba8(56, 189, 248, 0.18),
        card_ring: None,
    },
};

pub const DAYLIGHT: Theme = Theme {
    id: "daylight",
    name: "Daylight",
    desc: "Crisp alabaster light",
    light: true,
    swatch: [
        Color::from_rgb8(0xf5, 0xf7, 0xfa),
        Color::from_rgb8(0xff, 0xff, 0xff),
        rgb(accent::LIGHT),
    ],
    c: Colours {
        bg: Color::from_rgb8(0xf5, 0xf7, 0xfa),
        sidebar: Color::from_rgb8(0xea, 0xee, 0xf4),
        widget: Color::from_rgb8(0xff, 0xff, 0xff),
        dropdown: Color::from_rgb8(0xee, 0xf1, 0xf6),
        track: Color::from_rgb8(0xe2, 0xe7, 0xf0),
        track_glass: Color::from_rgba8(15, 23, 42, 0.07),
        canvas_dark: Color::from_rgb8(22, 24, 30),
        elevated: Color::from_rgb8(0xff, 0xff, 0xff),
        elevated_hover: Color::from_rgb8(0xf8, 0xfa, 0xfc),
        elevated_hi: Color::from_rgba8(255, 255, 255, 1.0),
        elevated_border: Color::from_rgba8(15, 23, 42, 0.08),
        card_idle: Color::from_rgba8(15, 23, 42, 0.035),
        card_selected: Color::from_rgb8(0xff, 0xff, 0xff),
        rim: Color::from_rgba8(15, 23, 42, 0.11),
        divider: Color::from_rgba8(15, 23, 42, 0.075),
        hover: Color::from_rgba8(15, 23, 42, 0.045),
        keycap: Color::from_rgb8(0xff, 0xff, 0xff),
        keycap_border: Color::from_rgba8(15, 23, 42, 0.14),
        text: Color::from_rgb8(0x0f, 0x14, 0x1e),
        text_sub: Color::from_rgba8(15, 20, 30, 0.62),
        text_muted: Color::from_rgba8(15, 20, 30, 0.42),
        accent: rgb(accent::LIGHT),
        accent_soft: rgba(accent::LIGHT, accent::SOFT_LIGHT),
        card_ring: Some(rgba(accent::LIGHT, accent::RING_LIGHT)),
    },
};

pub const SANDSTONE: Theme = Theme {
    id: "sandstone",
    name: "Sandstone",
    desc: "Warm paper & dune ivory",
    light: true,
    swatch: [
        Color::from_rgb8(0xf3, 0xed, 0xe2),
        Color::from_rgb8(0xff, 0xfd, 0xf9),
        Color::from_rgb8(0xd9, 0x77, 0x06),
    ],
    c: Colours {
        bg: Color::from_rgb8(0xf3, 0xed, 0xe2),
        sidebar: Color::from_rgb8(0xe7, 0xdf, 0xd1),
        widget: Color::from_rgb8(0xfa, 0xf6, 0xf0),
        dropdown: Color::from_rgb8(0xf0, 0xe8, 0xdb),
        track: Color::from_rgb8(0xdf, 0xd6, 0xc7),
        track_glass: Color::from_rgba8(40, 30, 20, 0.075),
        canvas_dark: Color::from_rgb8(22, 24, 30),
        elevated: Color::from_rgb8(0xff, 0xfd, 0xf9),
        elevated_hover: Color::from_rgb8(0xfa, 0xf5, 0xec),
        elevated_hi: Color::from_rgba8(255, 255, 255, 0.95),
        elevated_border: Color::from_rgba8(40, 30, 20, 0.09),
        card_idle: Color::from_rgba8(40, 30, 20, 0.04),
        card_selected: Color::from_rgb8(0xff, 0xfd, 0xf9),
        rim: Color::from_rgba8(40, 30, 20, 0.12),
        divider: Color::from_rgba8(40, 30, 20, 0.08),
        hover: Color::from_rgba8(40, 30, 20, 0.045),
        keycap: Color::from_rgb8(0xff, 0xfd, 0xf9),
        keycap_border: Color::from_rgba8(40, 30, 20, 0.15),
        text: Color::from_rgb8(0x1c, 0x18, 0x13),
        text_sub: Color::from_rgba8(28, 24, 19, 0.64),
        text_muted: Color::from_rgba8(28, 24, 19, 0.44),
        accent: Color::from_rgb8(0xd9, 0x77, 0x06),
        accent_soft: Color::from_rgba8(217, 119, 6, 0.14),
        card_ring: Some(Color::from_rgba8(217, 119, 6, 0.22)),
    },
};

/// Sapphire first: the default and the owner's pick to lead the list (2026-10-28).
pub const THEMES: [&Theme; 9] = [
    &SAPPHIRE, &TITANIUM, &AMETHYST, &EMERALD, &ROSE, &GRAPHITE, &MIDNIGHT, &DAYLIGHT, &SANDSTONE,
];

#[cfg(test)]
mod tests {
    use iced::Color;

    /// F-04: every theme has a Studio canvas; Daylight and Sapphire carry the design's `--cvbg`, the
    /// rest take their own `track`.
    #[test]
    fn f04_every_theme_has_a_studio_canvas() {
        assert_eq!(super::THEMES.len(), 9);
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
    /// edge (Midnight OLED alone keeps a white 7 % edge: window and card are both #000000); light themes: the
    /// window is `sidebar` (Daylight #eaeef4), cards white, no edge. Every card parts from its
    /// window by tone or by that edge.
    #[test]
    fn ac_polish_3_cards_part_from_the_window_by_tone() {
        use super::{card_edge, contrast, window};
        for t in super::THEMES {
            super::set(t);
            let want = if t.light { t.c.sidebar } else { t.c.track };
            assert_eq!(window(), want, "{}", t.id);
            // AC-UXF-10: no card has an edge, so every card parts by tone (Midnight's too)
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

    /// AC-TC-1: the three removed themes are gone, the other nine keep their order.
    #[test]
    fn ac_tc_1_nine_themes_in_order() {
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
                "midnight",
                "daylight",
                "sandstone"
            ]
        );
    }

    /// AC-TC-3: Midnight OLED is true black (window, sidebar, cards, menus), white text, a faint
    /// card edge; secondary text, muted text, accent and the accent's text keep AA on black.
    #[test]
    fn ac_tc_3_midnight_is_true_black_and_readable() {
        use super::{MIDNIGHT, contrast, on};
        let c = &MIDNIGHT.c;
        let black = Color::from_rgb8(0, 0, 0);
        // (the window, sidebar and track are true black; cards and menus a step above it, so
        // they part without an edge: AC-UXF-10)
        for fill in [c.bg, c.sidebar, c.track] {
            assert_eq!(fill, black);
        }
        for fill in [c.widget, c.dropdown] {
            assert!(contrast(fill, black) >= super::tone::PARTS);
        }
        assert_eq!(c.text, Color::WHITE);
        super::set(&super::SAPPHIRE);
        // text over black at its alpha: the composite is the colour times alpha
        let over = |t: Color| Color::from_rgb(t.r * t.a, t.g * t.a, t.b * t.a);
        for (name, fg) in [
            ("text_sub", over(c.text_sub)),
            ("text_muted", over(c.text_muted)),
            ("accent", c.accent),
            ("text", c.text),
        ] {
            assert!(
                contrast(fg, black) >= 4.5,
                "{name}: {}",
                contrast(fg, black)
            );
        }
        assert!(contrast(on(c.accent), c.accent) >= 4.5);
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
}
