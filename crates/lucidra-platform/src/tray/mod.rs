// SPDX-License-Identifier: GPL-3.0-or-later
//! The tray icon (Windows notification area, macOS menu bar) that keeps Lucidra reachable while its
//! window is hidden and music plays (docs/specs/background-music.md, AC-BG-4).
//!
//! Event-driven: the OS delivers clicks to a handler that forwards them down a channel; there is
//! no timer and no polling. Made lazily by the app on the first hide, never at start-up. Linux has
//! no tray here (no libappindicator / StatusNotifierItem dependency): [`AVAILABLE`] is false and
//! the app minimises instead.

use std::sync::Arc;

#[cfg(any(target_os = "windows", target_os = "macos"))]
mod native;
#[cfg(any(target_os = "windows", target_os = "macos"))]
pub use native::Tray;

#[cfg(not(any(target_os = "windows", target_os = "macos")))]
mod none;
#[cfg(not(any(target_os = "windows", target_os = "macos")))]
pub use none::Tray;

/// This platform has a tray.
pub const AVAILABLE: bool = cfg!(any(target_os = "windows", target_os = "macos"));

/// What the user did on the tray.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Event {
    /// Left click, or the menu's "Show Lucidra".
    Show,
    PlayPause,
    Next,
    Previous,
    Quit,
}

/// The menu's words, in the app's language.
#[derive(Debug, Clone, Copy)]
pub struct Labels {
    pub show: &'static str,
    pub play_pause: &'static str,
    pub next: &'static str,
    pub previous: &'static str,
    pub quit: &'static str,
}

/// The icon: straight RGBA, `width * height * 4` bytes.
#[derive(Debug, Clone)]
pub struct Art {
    pub rgba: Vec<u8>,
    pub width: u32,
    pub height: u32,
}

/// Where the tray sends what the user did (called on the OS's event thread: keep it cheap).
pub type Sink = Arc<dyn Fn(Event) + Send + Sync>;

/// A tooltip the OS accepts: Windows holds at most 127 UTF-16 units (a longer one is cut here, on
/// a character boundary, rather than refused).
pub fn tooltip_fit(text: &str) -> String {
    const MAX: usize = 120;
    let mut units = 0;
    let mut out = String::new();
    for c in text.chars() {
        units += c.len_utf16();
        if units > MAX {
            out.push('…');
            break;
        }
        out.push(c);
    }
    out
}

#[cfg(test)]
#[path = "tests.rs"]
mod tests;
