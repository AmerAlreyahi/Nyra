// SPDX-License-Identifier: GPL-3.0-or-later
//! "Set as wallpaper" (docs/specs/wallpaper.md, AC-WP-3): the OS side. The app writes a copy of
//! the photo into its own data folder and hands the copy's path here; the user's photo is never
//! touched (AGENTS rule 6).
//!
//! One part per file (ADR 0019): `windows` (`IDesktopWallpaper`), `macos` (`NSWorkspace`), `linux`
//! (the desktop's own tool, run as a program, never through a shell) with `detect` choosing which
//! tool (a pure function of the environment: unit-tested with a fake one), `store` (the copies'
//! names and the clean-up), `fake` (the stand-in tests use: CI must never change a runner's real
//! wallpaper).
//!
//! The real calls sit behind [`Desktop`]; they block (COM, a launched tool), so the app calls
//! them from a worker thread, never the UI thread.
pub mod detect;
#[cfg(any(test, feature = "testing"))]
pub mod fake;
#[cfg(not(any(windows, target_os = "macos")))]
mod linux;
#[cfg(target_os = "linux")]
pub(crate) use linux::ask;
#[cfg(target_os = "macos")]
mod macos;
pub mod store;
#[cfg(windows)]
mod windows;

use std::path::{Path, PathBuf};

pub use crate::fileop::Failure;

/// Which screens the user picked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scope {
    /// The monitor the Lucidra window is on.
    ThisScreen,
    AllScreens,
}

/// Where the Lucidra window is: its centre in physical desktop px and the OS's scale there (a
/// macOS screen is measured in points).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Spot {
    pub x: f64,
    pub y: f64,
    pub scale: f64,
}

/// What the OS is asked to change: one screen (its id is the OS's own, opaque here) or all.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Target {
    Screen(String),
    All,
}

/// The target a [`Scope`] came to, and the pixel size its picture is capped at.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Resolved {
    pub target: Target,
    /// The screen's resolution (the largest, for all screens).
    pub room: (u32, u32),
}

/// A screen as the OS lists it: its id, its rectangle (left, top, right, bottom) in the same px as
/// [`Spot`], and its resolution.
#[derive(Debug, Clone, PartialEq)]
pub struct Screen {
    pub id: String,
    pub rect: (f64, f64, f64, f64),
    pub px: (u32, u32),
}

/// The target a `scope` comes to over `screens`, the window being at `at`: the screen whose
/// rectangle holds the point (else the first one: a window half off the desktop still has a
/// screen), or every screen at the largest resolution. One rule for every OS (the three adapters
/// only list their screens and call this).
pub fn pick(screens: &[Screen], at: Spot, scope: Scope) -> Result<Resolved, Failure> {
    match scope {
        Scope::AllScreens if !screens.is_empty() => Ok(Resolved {
            target: Target::All,
            room: screens
                .iter()
                .fold((0, 0), |m, s| (m.0.max(s.px.0), m.1.max(s.px.1))),
        }),
        Scope::AllScreens => Err(Failure::Missing),
        Scope::ThisScreen => {
            let (x, y) = (at.x, at.y);
            let here = screens
                .iter()
                .find(|s| x >= s.rect.0 && x < s.rect.2 && y >= s.rect.1 && y < s.rect.3)
                .or(screens.first())
                .ok_or(Failure::Missing)?;
            Ok(Resolved {
                target: Target::Screen(here.id.clone()),
                room: here.px,
            })
        }
    }
}

/// Cocoa measures y up from the primary screen's bottom edge; [`Spot`] measures it down from the
/// desktop's top. The top edge, in the second sense, of a screen whose bottom-left corner is at
/// `origin_y` and that is `height` tall, when the primary screen is `primary_height` tall.
pub fn cocoa_top(primary_height: f64, origin_y: f64, height: f64) -> f64 {
    primary_height - (origin_y + height)
}

/// What a wallpaper had before: each screen and its picture (so Undo can put each back).
// ponytail: the picture only, not how it fitted (Windows `GetPosition`, GNOME `picture-options`):
// Undo puts the old picture back in Fill, as the new one was set. Add a `fit` to this pair and
// restore it where the OS lets us read it when an owner test shows a Center or Tile wallpaper
// coming back stretched.
pub type Previous = Vec<(Target, PathBuf)>;

/// The room when the OS does not say what the screen is (a 4K screen).
// ponytail: a Linux desktop reports no resolution to the app; ask xrandr / wlr-randr when a
// 5K screen shows a soft wallpaper.
pub const DEFAULT_ROOM: (u32, u32) = (3840, 2160);

/// The OS's wallpaper, the only thing the app talks to (the fake in `fake` for tests).
pub trait Desktop: Send + Sync + std::fmt::Debug {
    /// The target for `scope` with the window at `at`, and its resolution.
    fn resolve(&self, scope: Scope, at: Spot) -> Result<Resolved, Failure>;

    /// What `target` shows now, per screen; `None`: the OS does not say (Undo is not offered).
    fn previous(&self, target: &Target) -> Option<Previous>;

    /// Shows `picture` on `target`, filling the screen.
    fn set(&self, target: &Target, picture: &Path) -> Result<(), Failure>;

    /// Every picture some screen shows now (the copies the clean-up must keep); `None`: the OS
    /// could not say, so nothing is deleted.
    fn in_use(&self) -> Option<Vec<PathBuf>>;
}

/// A desktop that does nothing: every call says "unsupported". The Viewer holds it until the app
/// installs [`system`], so no test, golden or tool ever changes a real wallpaper by accident
/// (AC-WP-5).
#[derive(Debug, Clone, Copy, Default)]
pub struct Unavailable;

impl Desktop for Unavailable {
    fn resolve(&self, _: Scope, _: Spot) -> Result<Resolved, Failure> {
        Err(Failure::Unsupported)
    }

    fn previous(&self, _: &Target) -> Option<Previous> {
        None
    }

    fn set(&self, _: &Target, _: &Path) -> Result<(), Failure> {
        Err(Failure::Unsupported)
    }

    fn in_use(&self) -> Option<Vec<PathBuf>> {
        None
    }
}

/// This OS's desktop.
pub fn system() -> Box<dyn Desktop> {
    #[cfg(windows)]
    return Box::new(windows::Windows);
    #[cfg(target_os = "macos")]
    return Box::new(macos::Mac);
    #[cfg(not(any(windows, target_os = "macos")))]
    return Box::new(linux::Linux::new());
}

#[cfg(test)]
#[path = "tests.rs"]
mod tests;
