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
}

impl Look<'_> {
    /// Everything but the progress is what `g` keeps.
    fn same(&self, g: &Gone) -> bool {
        self.size == g.size
            && self.art == g.art.as_ref()
            && self.title == g.title
            && self.byline == g.byline
            && self.playing == g.playing
            && self.siblings == g.siblings
            && self.width == g.width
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
    /// The floating player rising in (PANEL: 200 ms `Soft`, 4 px) and the panel coming in from
    /// the end edge (the same), and the clock they are drawn at (the last frame's time).
    pub rise: Option<Shown>,
    pub slide: Option<Shown>,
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
            slide: None,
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
                motion::TOAST_PACE,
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

    /// The widget appeared (`rise`) or the panel opened (`slide`) at `now`: their entrance
    /// starts, a fade and a spring move (reduced motion: none). The panel also fades out
    /// (`fades::Fades::panel`); the widget leaves as a copy (`exit`).
    pub fn enter(&mut self, widget: bool, panel: bool, now: Instant, reduced: bool) {
        if reduced {
            return;
        }
        self.now = now;
        if widget {
            self.rise = Some(Shown::opening(motion::TOAST_PACE, now));
        }
        if panel {
            self.slide = Some(Shown::opening(motion::PANEL, now));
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
                let h = g.size.height_at(g.width);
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
        if done(&self.slide) {
            self.slide = None;
        }
    }

    /// Something is moving: frames are needed (only then).
    pub fn moving(&self) -> bool {
        self.rise.is_some() || self.slide.is_some()
    }

    /// The widget's opacity while it rises in (1 at rest).
    pub fn rise_alpha(&self) -> f32 {
        self.rise.map_or(1.0, |s| s.alpha(self.now))
    }

    /// How far (px) the widget still sits below its place / the panel toward the end edge.
    pub fn offsets(&self) -> (f32, f32) {
        // (the widget rises as a toast does; the panel comes in from its end edge)
        let at = |s: &Option<Shown>, enter| s.map_or((1.0, 0.0, 0.0), |s| s.pose(self.now, enter));
        (
            at(&self.rise, motion::TOAST_ENTER).2,
            at(&self.slide, motion::PANEL_ENTER).1,
        )
    }

    /// A beat is needed (only then: no timer while idle).
    pub fn needs_beat(&self, may_hide: bool) -> bool {
        self.toast.is_some() || may_hide
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// AC-ML-5 DOCK: a widget let go off its new corner settles into it by a spring, from where
    /// it was let go, and the clock stops after; reduced motion puts it there at once.
    #[test]
    fn ac_ml_5_a_dropped_widget_settles_into_its_corner() {
        lucidra_kit::fade::set_cpu(false);
        motion::set_reduced(false);
        let t0 = Instant::now();
        let mut c = Current::default();
        c.dock_from(-300.0, t0);
        assert_eq!(c.dock.get(0, t0), -300.0, "starts where it was let go");
        let mid = c.dock.get(0, t0 + std::time::Duration::from_millis(100));
        assert!(mid < 0.0 && mid > -300.0, "{mid}");
        let end = t0 + std::time::Duration::from_secs(2);
        assert!(!motion::Moving::moving(&c.dock, end));
        assert!(c.dock.get(0, end).abs() < 0.5);
        motion::set_reduced(true);
        c.dock_from(-300.0, t0);
        motion::set_reduced(false);
        assert_eq!(c.dock.get(0, t0), 0.0, "reduced: already there");
    }

    fn gone(size: Size) -> Gone {
        Gone {
            size,
            art: None,
            title: "Glass Harbour".into(),
            byline: "Artist".into(),
            playing: true,
            siblings: (false, true),
            progress: 0.4,
            width: 420.0,
        }
    }

    /// AC-ML-5 Appear exit: a widget that goes (×, a stage over it) leaves as a copy of how it
    /// was, which fades out and is let go; the clock stops after; reduced motion is instant.
    #[test]
    fn ac_ml_5_the_floating_player_leaves_as_a_fading_copy() {
        use lucidra_kit::motion::Moving;
        lucidra_kit::fade::set_cpu(false);
        motion::set_reduced(false);
        let t0 = Instant::now();
        let ms = |n| t0 + Duration::from_millis(n);
        let mut c = Current::default();
        c.follow_float(Some(gone(Size::Pill)), t0);
        assert!(c.exit.on() && c.exit.value().is_some());
        c.follow_float(Some(gone(Size::Pill)), ms(2000));
        assert!(!c.exit.moving(ms(2000)), "it stays while shown");
        c.follow_float(None, ms(2000));
        assert!(!c.exit.on() && c.exit.visible(ms(2050)), "a copy leaves");
        assert!(c.exit.alpha(ms(2050)) < 1.0 && c.exit.moving(ms(2050)));
        assert_eq!(
            c.exit.value().map(|g| g.title.as_str()),
            Some("Glass Harbour"),
            "as it was"
        );
        c.exit.prune(ms(5000));
        assert!(
            !c.exit.visible(ms(5000)) && !c.exit.moving(ms(5000)),
            "gone"
        );
        motion::set_reduced(true);
        let mut c = Current::default();
        c.follow_float(Some(gone(Size::Pill)), t0);
        c.follow_float(None, t0);
        motion::set_reduced(false);
        assert!(!c.exit.visible(t0) && !c.exit.moving(t0), "instant");
    }

    fn look(g: &Gone) -> Look<'_> {
        Look {
            size: g.size,
            art: g.art.as_ref(),
            title: &g.title,
            byline: &g.byline,
            playing: g.playing,
            siblings: g.siblings,
            progress: g.progress,
            width: g.width,
        }
    }

    /// AC-ML-5 (review): a card that is resized with the window (or the sidebar) follows the
    /// width at once; only a pill turning card, or back, glides in height.
    #[test]
    fn ac_ml_5_a_resized_card_follows_the_width_and_does_not_glide() {
        use lucidra_kit::motion::Moving;
        lucidra_kit::fade::set_cpu(false);
        motion::set_reduced(false);
        let t0 = Instant::now();
        let mut c = Current::default();
        c.follow_float(Some(gone(Size::Card)), t0);
        for (i, w) in [400.0, 380.0, 360.0, 340.0].into_iter().enumerate() {
            let now = t0 + Duration::from_millis(16 * (i as u64 + 1));
            let mut g = gone(Size::Card);
            g.width = w;
            c.follow_float(Some(g), now);
            assert!(!c.card_h.moving(now), "step {i}: no spring while resizing");
            assert_eq!(c.card_h.get(0, now), Size::Card.height_at(w), "step {i}");
        }
        // a pill turning card still glides
        let mut p = Current::default();
        p.follow_float(Some(gone(Size::Pill)), t0);
        p.follow_float(Some(gone(Size::Card)), t0 + Duration::from_millis(50));
        assert!(p.card_h.moving(t0 + Duration::from_millis(50)));
    }

    /// AC-ML-5 (review): the update borrows what the widget shows and only builds a new `Gone`
    /// (clones its strings) when something but the progress changed.
    #[test]
    fn ac_ml_5_the_float_is_rebuilt_only_when_its_inputs_change() {
        lucidra_kit::fade::set_cpu(false);
        motion::set_reduced(false);
        let t0 = Instant::now();
        let mut c = Current::default();
        c.follow_float(Some(gone(Size::Pill)), t0);
        let mut g = gone(Size::Pill);
        g.progress = 0.9;
        assert!(matches!(c.float_for(Some(look(&g))), Float::Progress(p) if p == 0.9));
        c.follow(c.float_for(Some(look(&g))), t0);
        assert_eq!(
            c.exit.value().map(|g| g.progress),
            Some(0.9),
            "progress moves in place"
        );
        g.title.push('!');
        assert!(
            matches!(c.float_for(Some(look(&g))), Float::Set(Some(_))),
            "a title"
        );
        let mut g = gone(Size::Pill);
        g.playing = false;
        assert!(
            matches!(c.float_for(Some(look(&g))), Float::Set(Some(_))),
            "playing"
        );
        assert!(matches!(c.float_for(None), Float::Set(None)));
    }

    /// AC-ML-5 HERO (pill to card): a pill that turns into a card grows in height by a spring
    /// and rests at the card's; a widget that appears starts at its height; the pick-up scale
    /// grows to `PICK_UP` on a drag and returns on the drop.
    #[test]
    fn ac_ml_5_a_pill_grows_into_a_card_and_a_drag_picks_it_up() {
        use lucidra_kit::motion::Moving;
        lucidra_kit::fade::set_cpu(false);
        motion::set_reduced(false);
        let t0 = Instant::now();
        let ms = |n| t0 + Duration::from_millis(n);
        let mut c = Current::default();
        c.follow_float(Some(gone(Size::Pill)), t0);
        assert_eq!(c.card_h.get(0, t0), Size::Pill.height_at(420.0));
        assert!(!c.card_h.moving(t0), "a new widget starts at rest");
        c.follow_float(Some(gone(Size::Card)), ms(100));
        assert!(c.card_h.moving(ms(100)));
        let mid = c.card_h.get(0, ms(180));
        let (a, b) = (Size::Pill.height_at(420.0), Size::Card.height_at(420.0));
        assert!(mid > a && mid < b + 8.0, "{mid}");
        assert!(!c.card_h.moving(ms(3000)) && (c.card_h.get(0, ms(3000)) - b).abs() < 0.5);
        // the pick-up
        assert_eq!(c.lift_at(t0), 1.0);
        c.lift_to(true, ms(3000));
        let m = c.lift_at(ms(3060));
        assert!(m > 1.0 && m < motion::PICK_UP + 0.02, "{m}");
        assert!((c.lift_at(ms(6000)) - motion::PICK_UP).abs() < 0.002);
        c.lift_to(false, ms(6000));
        assert!((c.lift_at(ms(9000)) - 1.0).abs() < 0.002, "put down");
        assert!(!c.lift.moving(ms(9000)));
    }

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

    /// AC-FP-11 (motion): the widget rises 12 px with a spring over 280 ms and the frames stop when it is there;
    /// reduced motion is instant.
    #[test]
    fn ac_fp_11_the_entrance_springs_twelve_px_and_stops() {
        let t0 = Instant::now();
        // (the motion clock reads the process-wide "reduce motion" switch: when this process
        // runs with it on — the OS's setting, read by another test — only the reduced half)
        let mut c = Current::default();
        c.enter(true, false, t0, false);
        assert!(c.moving());
        if !motion::reduced() {
            assert_eq!(c.offsets().0, motion::TOAST_ENTER.dy);
            c.frame(t0 + Duration::from_millis(100));
            assert!(c.offsets().0 > 0.0 && c.offsets().0 < motion::TOAST_ENTER.dy);
        }
        c.frame(t0 + motion::TOAST);
        assert!(!c.moving(), "no frames once it is there");
        assert_eq!(c.offsets(), (0.0, 0.0));
        let mut c = Current::default();
        c.enter(true, true, t0, true);
        assert!(!c.moving(), "reduced motion: instant");
    }

    /// AC-UXF-1: the song stage's chrome stays while paused, while a button is down (a scrub or
    /// slider drag), over any of its regions, or while something holds it; a hover or key
    /// restarts the clock.
    #[test]
    fn ac_uxf_1_the_song_chrome_stays_while_paused_pressed_or_over() {
        let mut c = Current::default();
        let t0 = Instant::now();
        c.expand(t0);
        assert!(c.may_hide(false, true));
        assert!(!c.may_hide(false, false), "paused: it stays");
        assert!(
            !c.may_hide(true, true),
            "held (context menu, focus, panel, dialog)"
        );
        c.pressed = true;
        assert!(!c.may_hide(false, true), "a drag keeps it");
        c.pressed = false;
        c.over.set(region::CONTROLS, true);
        c.over.set(region::TOP, true);
        c.over.set(region::TOP, false);
        assert!(!c.may_hide(false, true), "still over the controls");
        c.over.set(region::CONTROLS, false);
        assert!(c.may_hide(false, true));
        // a click or key restarts the clock
        c.touch(t0 + IDLE);
        c.beat(t0 + IDLE, true);
        assert!(c.chrome, "touched at t0 + IDLE: not idle yet");
    }

    /// AC-UXF-1 (review): the song stage opened again starts with no region held, whatever the
    /// pointer was on when it collapsed.
    #[test]
    fn ac_uxf_1_a_collapsed_song_stage_forgets_the_hover() {
        let mut c = Current::default();
        let t0 = Instant::now();
        c.expand(t0);
        c.over.set(region::TOP, true);
        c.expanded = false;
        c.expand(t0);
        assert!(c.may_hide(false, true));
    }

    /// AC-FP-8: the song stage's chrome hides like the Viewer's, never with the panel open.
    #[test]
    fn ac_fp_8_the_song_chrome_hides_like_the_viewers() {
        let mut c = Current::default();
        let t0 = Instant::now();
        c.expand(t0);
        assert!(!c.may_hide(true, true), "the panel keeps it");
        assert!(c.may_hide(false, true));
        c.beat(t0 + IDLE, true);
        assert!(!c.chrome);
        c.moved(Point::new(3.0, 4.0), t0 + IDLE);
        assert!(c.chrome);
    }
}
