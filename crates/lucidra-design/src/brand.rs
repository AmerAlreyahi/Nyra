// SPDX-License-Identifier: GPL-3.0-or-later
//! The brand proposals (`design/brand/README.md`): three accent options and three logos.
//! Screens render with accent A (Iris), the owner's pick of 2026-12-06. The kit itself went back to
//! OpenCircle's blues on 2026-12-07 (owner: Iris dropped, `lucidra_kit::themes::accent`), so the
//! Iris themes below no longer equal the kit's Daylight and Sapphire.
//! Ember and Lagoon stay for the brand sheet; this module shrinks to the logos once that goes.
use iced::Color;
use lucidra_kit::testing::ThemeId;
use lucidra_kit::themes::{Colours, DAYLIGHT, SAPPHIRE, Theme};

/// An accent proposal.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Accent {
    /// A — violet (the default until the owner picks).
    Iris,
    /// B — warm amber.
    Ember,
    /// C — teal.
    Lagoon,
}

impl Accent {
    pub const ALL: [Accent; 3] = [Accent::Iris, Accent::Ember, Accent::Lagoon];

    pub fn id(self) -> &'static str {
        match self {
            Accent::Iris => "iris",
            Accent::Ember => "ember",
            Accent::Lagoon => "lagoon",
        }
    }

    /// `A — Iris` …
    pub fn label(self) -> &'static str {
        match self {
            Accent::Iris => "A — Iris",
            Accent::Ember => "B — Ember",
            Accent::Lagoon => "C — Lagoon",
        }
    }

    pub fn parse(s: &str) -> Option<Accent> {
        Accent::ALL
            .into_iter()
            .find(|a| a.id() == s || a.label().starts_with(&s.to_ascii_uppercase()))
    }

    /// Daylight or Sapphire with this accent (ids unchanged, so `themes::canvas()` and the
    /// light/dark checks still know them).
    pub fn theme(self, id: ThemeId) -> &'static Theme {
        match (self, id) {
            (Accent::Iris, ThemeId::Daylight) => &IRIS_DAYLIGHT,
            (Accent::Iris, ThemeId::Sapphire) => &IRIS_SAPPHIRE,
            (Accent::Ember, ThemeId::Daylight) => &EMBER_DAYLIGHT,
            (Accent::Ember, ThemeId::Sapphire) => &EMBER_SAPPHIRE,
            (Accent::Lagoon, ThemeId::Daylight) => &LAGOON_DAYLIGHT,
            (Accent::Lagoon, ThemeId::Sapphire) => &LAGOON_SAPPHIRE,
        }
    }
}

const fn light(t: &Theme, r: u8, g: u8, b: u8) -> Theme {
    Theme {
        swatch: [t.swatch[0], t.swatch[1], Color::from_rgb8(r, g, b)],
        c: Colours {
            accent: Color::from_rgb8(r, g, b),
            accent_soft: Color::from_rgba8(r, g, b, 0.12),
            card_ring: Some(Color::from_rgba8(r, g, b, 0.18)),
            ..t.c
        },
        ..*t
    }
}

const fn dark(t: &Theme, r: u8, g: u8, b: u8) -> Theme {
    Theme {
        swatch: [t.swatch[0], t.swatch[1], Color::from_rgb8(r, g, b)],
        c: Colours {
            accent: Color::from_rgb8(r, g, b),
            accent_soft: Color::from_rgba8(r, g, b, 0.18),
            ..t.c
        },
        ..*t
    }
}

// design/brand/README.md "Accent options".
pub static IRIS_DAYLIGHT: Theme = light(&DAYLIGHT, 0x6a, 0x3f, 0xe0);
pub static IRIS_SAPPHIRE: Theme = dark(&SAPPHIRE, 0xb1, 0x97, 0xff);
pub static EMBER_DAYLIGHT: Theme = light(&DAYLIGHT, 0x9e, 0x4f, 0x00);
pub static EMBER_SAPPHIRE: Theme = dark(&SAPPHIRE, 0xff, 0xc2, 0x4d);
pub static LAGOON_DAYLIGHT: Theme = light(&DAYLIGHT, 0x0a, 0x72, 0x66);
pub static LAGOON_SAPPHIRE: Theme = dark(&SAPPHIRE, 0x3f, 0xdc, 0xc4);

/// A logo proposal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Logo {
    /// A — Prism play (the default).
    A,
    /// B — Lucid lens.
    B,
    /// C — Frame of light.
    C,
}

impl Logo {
    pub const ALL: [Logo; 3] = [Logo::A, Logo::B, Logo::C];

    /// `a` / `b` / `c` (file names).
    pub fn id(self) -> &'static str {
        match self {
            Logo::A => "a",
            Logo::B => "b",
            Logo::C => "c",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Logo::A => "A — Prism play",
            Logo::B => "B — Lucid lens",
            Logo::C => "C — Frame of light",
        }
    }

    /// The SVG source (`design/brand/logo-<x>.svg`).
    pub fn svg(self) -> &'static [u8] {
        match self {
            Logo::A => include_bytes!("../../../design/brand/logo-a.svg"),
            Logo::B => include_bytes!("../../../design/brand/logo-b.svg"),
            Logo::C => include_bytes!("../../../design/brand/logo-c.svg"),
        }
    }

    /// An iced handle of the SVG (the `svg` widget draws it at any size).
    pub fn handle(self) -> iced::widget::svg::Handle {
        iced::widget::svg::Handle::from_memory(self.svg())
    }
}

/// `logo` rasterised by resvg at `px` x `px` over transparency: straight RGBA8.
pub fn rasterise(logo: Logo, px: u32) -> Result<Vec<u8>, String> {
    let tree = resvg::usvg::Tree::from_data(logo.svg(), &resvg::usvg::Options::default())
        .map_err(|e| e.to_string())?;
    let mut pixmap = resvg::tiny_skia::Pixmap::new(px, px).ok_or("bad size")?;
    let size = tree.size();
    let k = px as f32 / size.width().max(size.height());
    resvg::render(
        &tree,
        resvg::tiny_skia::Transform::from_scale(k, k),
        &mut pixmap.as_mut(),
    );
    // tiny-skia keeps premultiplied alpha; PNG wants straight
    Ok(pixmap
        .pixels()
        .iter()
        .flat_map(|p| {
            let c = p.demultiply();
            [c.red(), c.green(), c.blue(), c.alpha()]
        })
        .collect())
}
