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

use crate::hover::Hover;
use lucidra_core::settings::Corner;
use lucidra_kit::float_player::{Press, Size};
use lucidra_kit::motion::{self, Shown};

/// The Resume toast stays this long after × (§3.1 rule 3).
pub const TOAST_FOR: Duration = lucidra_kit::motion::TOAST_FOR;
/// The song stage's chrome hides after this long without the pointer moving (the Viewer's).
pub const IDLE: Duration = crate::viewer::IDLE;
/// A press that moves less than this (px) is a click (expand), not a drag.
pub const DRAG_SLOP: f32 = 4.0;
/// The song view shows its Up next / Info column beside the cover from this window width on
/// (owner, 2026-12-15; below it the column is the floating sheet).
pub const SONG_WIDE: f32 = 1000.0;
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

/// The floating player as it was last drawn, kept to be drawn leaving (`Appear` exit, AC-ML-5).
#[derive(Debug, Clone)]
pub struct Gone {
    pub size: Size,
    pub art: Option<iced::widget::image::Handle>,
    pub title: String,
    pub byline: String,
    pub playing: bool,
    pub siblings: (bool, bool),
    pub progress: f32,
    pub width: f32,
    /// A video card's picture height.
    pub picture_h: f32,
    /// A video card's picture.
    pub film: Option<Film>,
}

/// The picture of a film's card, kept while the card leaves: the player is closed by then.
#[derive(Clone)]
pub enum Film {
    /// The player's frames: the newest stays drawn.
    Live(std::sync::Arc<lucidra_player::Frames>),
    /// A still (renders and tests).
    Still(iced::widget::image::Handle),
}

impl PartialEq for Film {
    fn eq(&self, other: &Film) -> bool {
        match (self, other) {
            (Film::Live(a), Film::Live(b)) => std::sync::Arc::ptr_eq(a, b),
            (Film::Still(a), Film::Still(b)) => a == b,
            _ => false,
        }
    }
}

impl std::fmt::Debug for Film {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Film::Live(_) => "Live",
            Film::Still(_) => "Still",
        })
    }
}

impl Gone {
    /// The widget's height.
    pub fn height(&self) -> f32 {
        Look::height_of(self.size, self.width, self.picture_h)
    }
}

/// What the floating player shows, borrowed from the state: compared with the kept `Gone` each
/// update, and only cloned into a new one when something but the progress changed (no String
/// allocated per update).
pub struct Look<'a> {
    pub size: Size,
    pub art: Option<&'a iced::widget::image::Handle>,
    pub title: &'a str,
    pub byline: &'a str,
    pub playing: bool,
    pub siblings: (bool, bool),
    pub progress: f32,
    pub width: f32,
    pub picture_h: f32,
    pub film: Option<Film>,
}

impl Look<'_> {
    /// A widget's height: the pill's, or the card's with its picture.
    pub fn height_of(size: Size, width: f32, picture_h: f32) -> f32 {
        match size {
            Size::Pill => size.height_at(width),
            Size::Card => lucidra_kit::float_player::Card {
                width,
                picture: picture_h,
            }
            .height(),
        }
    }

    /// Everything but the progress is what `g` keeps.
    fn same(&self, g: &Gone) -> bool {
        self.size == g.size
            && self.art == g.art.as_ref()
            && self.title == g.title
            && self.byline == g.byline
            && self.playing == g.playing
            && self.siblings == g.siblings
            && self.width == g.width
            && self.picture_h == g.picture_h
            && self.film == g.film
    }

    pub fn own(&self) -> Gone {
        Gone {
            size: self.size,
            art: self.art.cloned(),
            title: self.title.to_string(),
            byline: self.byline.to_string(),
            playing: self.playing,
            siblings: self.siblings,
            progress: self.progress,
            width: self.width,
            picture_h: self.picture_h,
            film: self.film.clone(),
        }
    }
}

/// What the floating player's follow found: only its progress moved, or it is a new `Gone`
/// (`None`: nothing shows).
pub enum Float {
    Progress(f32),
    Set(Option<Gone>),
}

/// What × stopped (the toast's Resume brings it back).
#[derive(Debug, Clone, PartialEq)]
pub enum Stopped {
    Song,
    /// The film, the place it was left at, and whether it was in the card (Resume puts it back
    /// there).
    Video(PathBuf, f64, bool),
    /// Nothing stopped: a copy of a part of a film was written here (the toast's Show), or could not be.
    Wrote(PathBuf),
    Nothing,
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
    /// The song view's queue / info buttons: that tab (a narrow window opens its sheet on it).
    ShowTab(Tab),
    /// The song's Info tab: Show in folder / Copy path.
    Reveal,
    CopyPath,
    /// The toast's Resume.
    Resume,
    /// The beat while the toast counts down or the song chrome may hide.
    Beat(Instant),
    /// The pointer moved over the song stage / came to or left its chrome.
    Moved(Point),
    /// The pointer entered / left one of the stage's chrome regions (`region`).
    Over(u8, bool),
    /// A mouse button is down / up anywhere over the song stage (a scrub or slider drag).
    Held(bool),
    /// A frame of the widget's or the panel's entrance (only while one moves).
    Frame(Instant),
}

/// The song stage's chrome regions (`Msg::Over`; one bit each in `Current::over`).
pub mod region {
    pub const TOP: u8 = 0;
    pub const CONTROLS: u8 = 1;
    pub const FLOAT: u8 = 2;
    /// The hot corner that shows the video widget's ✕.
    pub const CLOSE: u8 = 3;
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
    pub over: Hover,
    /// A mouse button is down: a scrubber or slider drag may be going (the chrome stays).
    pub pressed: bool,
    last_move: Instant,
    last_at: Option<Point>,
    /// The floating player rising in, and the clock it is drawn at (the last frame's time).
    pub rise: Option<Shown>,
    pub now: Instant,
    /// The widget settling into its corner after a drop (`DOCK`): how far (screen px, + to the
    /// right) it still is from its place.
    pub dock: lucidra_kit::anim::Glide<1>,
    /// The widget picked up by a drag: its scale (`PICK_UP`), and its height while a pill turns
    /// into a card or back (`HERO`).
    pub lift: lucidra_kit::anim::Glide<1>,
    pub card_h: lucidra_kit::anim::Glide<1>,
    /// The widget leaving (× stopped it, a stage or the Viewer covered it): a copy fades out.
    pub exit: lucidra_kit::anim::Appear<Gone>,
}

impl Default for Current {
    fn default() -> Self {
        Current {
            expanded: false,
            tab: Tab::UpNext,
            drag: None,
            toast: None,
            chrome: true,
            over: Hover::default(),
            pressed: false,
            last_move: Instant::now(),
            last_at: None,
            rise: None,
            now: Instant::now(),
            dock: lucidra_kit::anim::Glide::with(
                [0.0],
                motion::Move::spring(motion::DOCK),
                Instant::now(),
            ),
            lift: lucidra_kit::anim::Glide::with(
                [1.0],
                motion::Move::spring(motion::DOCK),
                Instant::now(),
            ),
            card_h: lucidra_kit::anim::Glide::with(
                [0.0],
                motion::Move::spring(motion::HERO_OPEN),
                Instant::now(),
            ),
            exit: lucidra_kit::anim::Appear::new(
                motion::FLOAT,
                motion::TOAST_ENTER,
                Instant::now(),
            ),
        }
    }
}

impl Current {
    /// Opens the song stage, its chrome shown.
    pub fn expand(&mut self, now: Instant) {
        self.expanded = true;
        // (the pointer left with the last stage: no region stays "over")
        self.over.clear();
        lucidra_kit::focus::release();
        self.show_chrome(now);
    }

    pub fn show_chrome(&mut self, now: Instant) {
        self.chrome = true;
        self.last_move = now;
    }

    /// The song stage's chrome may hide by itself (the Viewer's rule, AC-UXF-1): not over the
    /// chrome, no button down, the song playing, and nothing `held` it (the panel, a dialog, an
    /// error, a context menu, keyboard focus on a control).
    pub fn may_hide(&self, held: bool, playing: bool) -> bool {
        self.expanded && self.chrome && !self.over.any() && !self.pressed && playing && !held
    }

    /// Any click, key or hover on the chrome restarts the idle clock.
    pub fn touch(&mut self, now: Instant) {
        self.last_move = now;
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

    /// The widget appeared at `now`: its entrance starts, a fade and a spring move (reduced
    /// motion: none); it leaves as a copy (`exit`). The panel comes and goes with
    /// `fades::Fades::panel` alone.
    pub fn enter(&mut self, widget: bool, now: Instant, reduced: bool) {
        if reduced {
            return;
        }
        self.now = now;
        if widget {
            self.rise = Some(Shown::opening(motion::TOAST_PACE, now));
        }
    }

    /// The widget was let go at `from` px off its new place: it glides there (`DOCK`).
    pub fn dock_from(&mut self, from: f32, now: Instant) {
        self.dock = lucidra_kit::anim::Glide::with([from], motion::Move::spring(motion::DOCK), now);
        self.dock.set([0.0], now);
    }

    /// After an update: what the floating player shows now (`None`: nothing). A widget that goes
    /// leaves as a copy of how it was last drawn; a pill that turns into a card (or back) grows
    /// (shrinks) in height; one that appears starts at rest at its height.
    // ponytail: pill to card is a height glide with the new content in place (a card to pill has
    // no card remnant); a `Morph` of one rect into the other with the old card kept as a copy
    // (`exit`) is the full version.
    pub fn float_for(&self, look: Option<Look<'_>>) -> Float {
        match look {
            // (nothing but the progress moved: no clone, no rebuild)
            Some(l) if self.exit.on() && self.exit.value().is_some_and(|g| l.same(g)) => {
                Float::Progress(l.progress)
            }
            l => Float::Set(l.map(|l| l.own())),
        }
    }

    /// Applies what `float_for` found.
    pub fn follow(&mut self, float: Float, now: Instant) {
        match float {
            Float::Progress(p) => {
                if let Some(g) = self.exit.value_mut() {
                    g.progress = p;
                }
            }
            Float::Set(g) => self.follow_float(g, now),
        }
    }

    pub fn follow_float(&mut self, shown: Option<Gone>, now: Instant) {
        match shown {
            Some(g) => {
                let h = g.height();
                match self.exit.on() {
                    false => {
                        self.card_h = lucidra_kit::anim::Glide::with(
                            [h],
                            motion::Move::spring(motion::HERO_OPEN),
                            now,
                        );
                        self.exit.show(g, now);
                    }
                    true => {
                        if (self.card_h.target()[0] - h).abs() > 0.5 {
                            // (only a pill turning card, or back, glides; the height of a card
                            // that is resized with the window follows the width, or the card
                            // would spring and clip at every step of a drag of the edge)
                            let turned = self.exit.value().is_some_and(|old| old.size != g.size);
                            match turned || lucidra_kit::motion::Moving::moving(&self.card_h, now) {
                                true => self.card_h.set([h], now),
                                false => {
                                    self.card_h = lucidra_kit::anim::Glide::with(
                                        [h],
                                        motion::Move::spring(motion::HERO_OPEN),
                                        now,
                                    )
                                }
                            }
                        }
                        self.exit.refresh(g);
                    }
                }
            }
            None if self.exit.on() => self.exit.hide(now),
            None => {}
        }
    }

    /// A drag picks the widget up (`PICK_UP`) and the drop puts it down.
    pub fn lift_to(&mut self, up: bool, now: Instant) {
        let to = if up { motion::PICK_UP } else { 1.0 };
        if self.lift.target()[0] != to {
            self.lift.set([to], now);
        }
    }

    /// The widget's drawing scale at `now` (1 at rest).
    pub fn lift_at(&self, now: Instant) -> f32 {
        self.lift.get(0, now)
    }

    /// A frame: the clock moves; finished motions are dropped.
    pub fn frame(&mut self, now: Instant) {
        self.now = now;
        let done = |s: &Option<Shown>| s.is_none_or(|s| !s.moving(now));
        if done(&self.rise) {
            self.rise = None;
        }
    }

    /// Something is moving: frames are needed (only then).
    pub fn moving(&self) -> bool {
        self.rise.is_some()
    }

    /// The widget's opacity while it rises in (1 at rest).
    pub fn rise_alpha(&self) -> f32 {
        self.rise.map_or(1.0, |s| s.alpha(self.now))
    }

    /// How far (px) the widget still sits below its place (it rises as a toast does).
    pub fn rise_px(&self) -> f32 {
        (self.rise).map_or(0.0, |s| s.pose(self.now, motion::TOAST_ENTER).2)
    }

    /// A beat is needed (only then: no timer while idle).
    pub fn needs_beat(&self, may_hide: bool) -> bool {
        self.toast.is_some() || may_hide
    }
}

#[cfg(test)]
#[path = "current_tests.rs"]
mod tests;
