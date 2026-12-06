// SPDX-License-Identifier: GPL-3.0-or-later
//! Lucidra's screen designs as code (PLAN.md §16, `docs/design/screens.md`): every screen is a
//! plain function that builds an iced view from real `lucidra-kit` parts and static mock data
//! (no engine, no disk, no mpv), registered as a [`Screen`]. The `render-screens` binary draws
//! each one headlessly (tiny-skia) in Daylight and Sapphire, LTR and RTL, at 1x and 2x, to
//! `design/screens/<group>-<name>/<theme>-<dir>@<scale>x.png`.
//!
//! This crate is for design mocks only: it is never shipped and nothing depends on it.
//!
//! **Adding a screen:** write `fn my_state() -> Element<'static, ()>` in your group's module
//! (`src/screens/<group>/`) and add it to that module's `screens()`:
//!
//! ```ignore
//! Screen::new("viewer", "toolbar", REVIEW, toolbar)
//! ```
//!
//! The view is built while the theme and the direction are set (kit parts read both while they
//! are built): read them with `lucidra_kit::themes::current()` / `lucidra_kit::dir::rtl()`, and
//! pick strings with [`mock::t`] (English or Arabic by direction).
use iced::{Element, Size};

pub mod brand;
pub mod mock;
pub mod render;
pub mod screens;

/// The review window size of every screen unless it says otherwise (`screens.md`).
pub const REVIEW: Size = Size::new(1280.0, 800.0);
/// The layout-defining size (◆ in `screens.md`).
pub const WIDE: Size = Size::new(1920.0, 1080.0);
/// The smallest window (spec §10).
pub const MIN: Size = Size::new(720.0, 480.0);

/// One rendered state of a screen.
#[derive(Clone, Copy)]
pub struct Screen {
    /// `viewer`, `player`, `library`, `organise`, `settings`, `sources`, `brand`.
    pub group: &'static str,
    /// The state: `toolbar`, `info-docked` … (kebab-case; the folder is `<group>-<name>`).
    pub name: &'static str,
    /// Logical window size.
    pub size: Size,
    /// The view, built inside the render's theme and direction.
    pub view: fn() -> Element<'static, ()>,
}

impl Screen {
    pub const fn new(
        group: &'static str,
        name: &'static str,
        size: Size,
        view: fn() -> Element<'static, ()>,
    ) -> Screen {
        Screen {
            group,
            name,
            size,
            view,
        }
    }

    /// `<group>-<name>`: the folder under `design/screens/`.
    pub fn id(&self) -> String {
        format!("{}-{}", self.group, self.name)
    }
}

/// Every registered screen, group by group.
pub fn all() -> Vec<Screen> {
    screens::all()
}

#[cfg(test)]
mod tests {
    #[test]
    fn screen_ids_are_unique_and_kebab_case() {
        let all = super::all();
        let mut ids: Vec<String> = all.iter().map(|s| s.id()).collect();
        for id in &ids {
            assert!(
                id.chars()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-'),
                "{id}"
            );
        }
        let n = ids.len();
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), n, "two screens share an id");
    }

    /// The brand sheet draws (one variant, 1x): a smoke test of the whole pipeline, SVG and
    /// generated images included.
    #[test]
    fn a_screen_renders() {
        let s = super::all()
            .into_iter()
            .find(|s| s.group == "brand")
            .unwrap();
        let (w, h, px) = super::render::rgba(
            &s,
            super::brand::Accent::Iris,
            lucidra_kit::testing::ThemeId::Sapphire,
            lucidra_kit::testing::Direction::Ltr,
            1.0,
        );
        assert_eq!((w, h), (s.size.width as u32, s.size.height as u32));
        // something besides the window colour was drawn
        assert!(px.chunks(4).any(|p| p != &px[..4]));
    }
}
