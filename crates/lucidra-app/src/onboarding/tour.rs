// SPDX-License-Identifier: GPL-3.0-or-later
//! The 6-mark tour and the coach mark (AC-ONBOARD-9): which marks there are, which show, and where
//! a note sits next to its target. Pure; the notes are drawn by `view/onboarding/tour.rs`.
use iced::{Point, Rectangle, Size};
use lucidra_kit::icon::Icon;

use crate::i18n::Strings;
use crate::route::Route;

/// A thing the tour points at: one id each, found in the window by `anchor::find` (the views
/// set them: `anchor::anchor` for what has no id of its own, else the control's existing one).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Anchor {
    /// The status pill (Activity, PR #78).
    Pill,
    Search,
    Sidebar,
    Tile,
    Rail,
    Settings,
}

impl Anchor {
    /// The marks in tour order.
    pub const ALL: [Anchor; 6] = [
        Anchor::Pill,
        Anchor::Search,
        Anchor::Sidebar,
        Anchor::Tile,
        Anchor::Rail,
        Anchor::Settings,
    ];

    /// The widget id the target carries.
    pub fn id(self) -> &'static str {
        match self {
            Anchor::Pill => "onboard-pill",
            Anchor::Search => crate::app::SEARCH_ID,
            Anchor::Sidebar => Route::Timeline.focus_id(),
            Anchor::Tile => "onboard-tile",
            Anchor::Rail => "onboard-rail",
            Anchor::Settings => "nav-settings",
        }
    }

    /// Mark 5's glyph is missing on the board (D11): the app uses its Timeline glyph.
    pub fn icon(self) -> Icon {
        match self {
            Anchor::Pill => Icon::Waveform,
            Anchor::Search => Icon::Search,
            Anchor::Sidebar => Icon::PanelLeft,
            Anchor::Tile => Icon::Hand,
            Anchor::Rail => Route::Timeline.icon(),
            Anchor::Settings => Icon::Settings,
        }
    }

    pub fn title(self, s: &'static Strings) -> &'static str {
        match self {
            Anchor::Pill => s.tour_1_t,
            Anchor::Search => s.tour_2_t,
            Anchor::Sidebar => s.tour_3_t,
            Anchor::Tile => s.tour_4_t,
            Anchor::Rail => s.tour_5_t,
            Anchor::Settings => s.tour_6_t,
        }
    }

    /// The note's words; `people`: face grouping is on (D6: mark 3 names People only then).
    pub fn body(self, s: &'static Strings, people: bool) -> String {
        match self {
            Anchor::Pill => s.tour_1_d.into(),
            Anchor::Search => crate::i18n::fmt(s.tour_2_d, &[&shortcut("K")]),
            Anchor::Sidebar if people => s.tour_3_d.into(),
            Anchor::Sidebar => s.tour_3_d_nopeople.into(),
            Anchor::Tile => s.tour_4_d.into(),
            Anchor::Rail => s.tour_5_d.into(),
            Anchor::Settings => crate::i18n::fmt(s.tour_6_d, &[&shortcut(",")]),
        }
    }
}

/// "Ctrl K", on macOS "⌘K" (no shared shortcut formatter exists yet).
pub fn shortcut(key: &str) -> String {
    match cfg!(target_os = "macos") {
        true => format!("⌘{key}"),
        false => format!("Ctrl {key}"),
    }
}

/// The tour or the coach mark while it shows.
#[derive(Debug, Clone, PartialEq)]
pub struct Tour {
    /// Only mark 1, labelled "Tip" (after Start without the tour).
    pub coach: bool,
    /// The marks that have a target on screen, in order; empty until the targets are found.
    pub marks: Vec<Anchor>,
    pub at: usize,
    /// Where the targets were found (window px).
    pub rects: Vec<(Anchor, Rectangle)>,
}

impl Tour {
    pub fn new(coach: bool) -> Tour {
        Tour {
            coach,
            marks: Vec::new(),
            at: 0,
            rects: Vec::new(),
        }
    }

    pub fn current(&self) -> Option<Anchor> {
        self.marks.get(self.at).copied()
    }

    pub fn rect(&self, a: Anchor) -> Option<Rectangle> {
        self.rects.iter().find(|(x, _)| *x == a).map(|(_, r)| *r)
    }

    /// The targets were found: the marks that have one stay (D7: "n of m"). The coach mark is the
    /// pill alone.
    pub fn found(&mut self, rects: Vec<(Anchor, Rectangle)>) {
        self.marks = Anchor::ALL
            .into_iter()
            .filter(|a| !self.coach || *a == Anchor::Pill)
            .filter(|a| rects.iter().any(|(x, _)| x == a))
            .collect();
        self.rects = rects;
        self.at = self.at.min(self.marks.len().saturating_sub(1));
    }

    /// The note's own count: "n of m".
    pub fn count(&self) -> (usize, usize) {
        (self.at + 1, self.marks.len())
    }
}

/// Where the note's pointer is on the note.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    /// The pointer is on the note's top edge (the note hangs under its target).
    Top,
    /// On its left edge (the note is right of the target).
    Left,
    /// On its right edge.
    Right,
}

/// The title bar's height: a target above it gets the note under it.
const BAR: f32 = 64.0;
/// The gap between a target and its note (room for the pointer).
const GAP: f32 = 10.0;
/// What stays clear at the window's edges.
const MARGIN: f32 = 12.0;

/// The note's place: under a target in the bar, else beside it, toward the window's centre (so
/// Start and End mirror in RTL by themselves), kept inside the window. Returns its top-left
/// corner and which edge carries the pointer.
pub fn place(target: Rectangle, note: Size, window: Size) -> (Point, Side) {
    let clamp = |v: f32, size: f32, room: f32| v.clamp(MARGIN, (room - size - MARGIN).max(MARGIN));
    let c = target.center();
    if c.y < BAR {
        let x = clamp(c.x - note.width / 2.0, note.width, window.width);
        return (Point::new(x, target.y + target.height + GAP), Side::Top);
    }
    let y = clamp(c.y - note.height / 2.0, note.height, window.height);
    match c.x < window.width / 2.0 {
        true => (Point::new(target.x + target.width + GAP, y), Side::Left),
        false => (Point::new(target.x - GAP - note.width, y), Side::Right),
    }
}

#[cfg(test)]
#[path = "tour_tests.rs"]
mod tests;
