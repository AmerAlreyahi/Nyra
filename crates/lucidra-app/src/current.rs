// SPDX-License-Identifier: GPL-3.0-or-later
//! The current media (docs/specs/floating-player.md; design rev 4 "Decided: B" with the owner's
//! change of 2026-12-07: the expanded player takes the whole window like the photo Viewer).
//!
//! One item at a time: a film (`video.rs`, while `Video::shown`) or the music queue (`player.rs`,
//! unless × stopped it). It shows in one of two places:
//! - **collapsed:** the floating player (`kit::float_player`) at a bottom corner of the content
//!   card while the library is browsed: a pill for a song, a picture card for a film;
//! - **expanded:** over the whole window like the Viewer: the film's Player (`view/video.rs`), or
//!   the song's stage (`view/current.rs`), each with the floating controls card and the floating
//!   Up next / Info panel. Full screen is the OS's full screen of the same view.
//!
//! This module holds what is the app's alone: which song view is open, the panel's tab, the drag
//! between the two bottom corners, the 4 s Resume toast and the song stage's chrome clock. Pure
//! state and rules: the app (`app.rs`) acts on the players.
use std::path::PathBuf;
use std::time::{Duration, Instant};

use iced::Point;
use lucidra_core::settings::Corner;
use lucidra_kit::float_player::{Press, Size};

/// The Resume toast stays this long after × (§3.1 rule 3).
pub const TOAST_FOR: Duration = Duration::from_secs(4);
/// The song stage's chrome hides after this long without the pointer moving (the Viewer's).
pub const IDLE: Duration = crate::viewer::IDLE;
/// A press that moves less than this (px) is a click (expand), not a drag.
pub const DRAG_SLOP: f32 = 6.0;
/// The Up next / Info panel's width (design: 340, 16 px from the edges).
pub const PANEL_W: f32 = 340.0;

/// What is current.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Item {
    Song,
    Video,
}

impl Item {
    /// The floating player's look for the item.
    pub fn size(self) -> Size {
        match self {
            Item::Song => Size::Pill,
            Item::Video => Size::Card,
        }
    }
}

/// The panel's tab.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Tab {
    #[default]
    UpNext,
    Info,
}

/// What × stopped (the toast's Resume brings it back).
#[derive(Debug, Clone, PartialEq)]
pub enum Stopped {
    Song,
    /// The film and the place it was left at.
    Video(PathBuf, f64),
}

/// The Resume toast.
#[derive(Debug, Clone, PartialEq)]
pub struct Toast {
    /// `Stopped "Glass Harbour" at 1:52`.
    pub label: String,
    pub what: Stopped,
    pub since: Instant,
}

/// A drag of the floating player, from the press on its free space to the release.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Drag {
    /// The pointer's x at the first move (content card coordinates), and where it is now.
    pub from: Option<f32>,
    pub at: f32,
}

impl Drag {
    /// How far the widget has followed the pointer (px, + to the right).
    pub fn dx(&self) -> f32 {
        self.from.map_or(0.0, |f| self.at - f)
    }

    /// It moved far enough to be a drag (else the release is a click).
    pub fn moved(&self) -> bool {
        self.dx().abs() >= DRAG_SLOP
    }
}

/// The corner a widget dropped with the pointer at `x` in a content card `width` wide snaps to:
/// the nearer bottom corner, in reading order (the left one is the end in RTL; AC-FP-5).
pub fn snap(x: f32, width: f32, rtl: bool) -> Corner {
    let left = x < width / 2.0;
    match left == rtl {
        true => Corner::End,
        false => Corner::Start,
    }
}

#[derive(Debug, Clone)]
pub enum Msg {
    /// A press on the floating player.
    Press(Press),
    /// The pointer moved during a drag (content card coordinates) / was let go.
    Dragged(Point),
    Dropped,
    /// Ctrl+Shift+P: expand or collapse.
    Toggle,
    /// Back, ⌄ on the song stage.
    Collapse,
    /// The Up next button, the panel's ×.
    Panel,
    Tab(Tab),
    /// The toast's Resume.
    Resume,
    /// The beat while the toast counts down or the song chrome may hide.
    Beat(Instant),
    /// The pointer moved over the song stage / came to or left its chrome.
    Moved(Point),
    Over(bool),
}

/// The app's part of the current media.
#[derive(Debug, Clone)]
pub struct Current {
    /// The song's expanded stage is open (a film's is `!Video::mini`).
    pub expanded: bool,
    pub tab: Tab,
    pub drag: Option<Drag>,
    pub toast: Option<Toast>,
    /// The song stage's chrome is shown (it hides like the Viewer's).
    pub chrome: bool,
    pub over: bool,
    last_move: Instant,
    last_at: Option<Point>,
}

impl Default for Current {
    fn default() -> Self {
        Current {
            expanded: false,
            tab: Tab::UpNext,
            drag: None,
            toast: None,
            chrome: true,
            over: false,
            last_move: Instant::now(),
            last_at: None,
        }
    }
}

impl Current {
    /// Opens the song stage, its chrome shown.
    pub fn expand(&mut self, now: Instant) {
        self.expanded = true;
        self.show_chrome(now);
    }

    pub fn show_chrome(&mut self, now: Instant) {
        self.chrome = true;
        self.last_move = now;
    }

    /// The song stage's chrome may hide by itself (the Viewer's rule: not over the chrome, the
    /// panel closed, no dialog, no error on the stage).
    pub fn may_hide(&self, panel: bool, dialog: bool, failed: bool) -> bool {
        self.expanded && self.chrome && !self.over && !panel && !dialog && !failed
    }

    /// The pointer moved over the stage: the chrome shows (a real move, not the same point
    /// again, as the Viewer's).
    pub fn moved(&mut self, at: Point, now: Instant) {
        if self.last_at != Some(at) {
            self.last_at = Some(at);
            self.show_chrome(now);
        }
    }

    /// A beat: the toast goes after `TOAST_FOR`, the chrome hides after `IDLE`.
    pub fn beat(&mut self, now: Instant, may_hide: bool) {
        if self
            .toast
            .as_ref()
            .is_some_and(|t| now.saturating_duration_since(t.since) >= TOAST_FOR)
        {
            self.toast = None;
        }
        if may_hide && now.saturating_duration_since(self.last_move) >= IDLE {
            self.chrome = false;
        }
    }

    /// A beat is needed (only then: no timer while idle).
    pub fn needs_beat(&self, may_hide: bool) -> bool {
        self.toast.is_some() || may_hide
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// AC-FP-5: a drop snaps to the nearer bottom corner, in reading order.
    #[test]
    fn ac_fp_5_a_drop_snaps_to_the_nearer_corner_in_reading_order() {
        assert_eq!(snap(100.0, 1000.0, false), Corner::Start);
        assert_eq!(snap(900.0, 1000.0, false), Corner::End);
        // RTL: the left corner is the end
        assert_eq!(snap(100.0, 1000.0, true), Corner::End);
        assert_eq!(snap(900.0, 1000.0, true), Corner::Start);
    }

    /// AC-FP-5: a press that barely moves is a click (it expands), not a drag.
    #[test]
    fn ac_fp_5_a_small_move_is_a_click() {
        let d = Drag {
            from: Some(500.0),
            at: 503.0,
        };
        assert!(!d.moved());
        let d = Drag {
            from: Some(500.0),
            at: 420.0,
        };
        assert!(d.moved());
        assert_eq!(d.dx(), -80.0);
    }

    /// AC-FP-4: the toast goes after 4 s; nothing beats once it has.
    #[test]
    fn ac_fp_4_the_resume_toast_goes_after_four_seconds() {
        let mut c = Current::default();
        let t0 = Instant::now();
        c.toast = Some(Toast {
            label: String::new(),
            what: Stopped::Song,
            since: t0,
        });
        assert!(c.needs_beat(false));
        c.beat(t0 + Duration::from_millis(3900), false);
        assert!(c.toast.is_some());
        c.beat(t0 + TOAST_FOR, false);
        assert!(c.toast.is_none());
        assert!(!c.needs_beat(false), "idle: no timer");
    }

    /// AC-FP-8: the song stage's chrome hides like the Viewer's, never with the panel open.
    #[test]
    fn ac_fp_8_the_song_chrome_hides_like_the_viewers() {
        let mut c = Current::default();
        let t0 = Instant::now();
        c.expand(t0);
        assert!(!c.may_hide(true, false, false), "the panel keeps it");
        assert!(c.may_hide(false, false, false));
        c.beat(t0 + IDLE, true);
        assert!(!c.chrome);
        c.moved(Point::new(3.0, 4.0), t0 + IDLE);
        assert!(c.chrome);
    }
}
