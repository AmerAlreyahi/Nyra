// SPDX-License-Identifier: GPL-3.0-or-later
//! The short notes that come and go over the media (AC-ML-5 `Appear`): the Viewer's "Back to the
//! first photo", the "Copied" pill and the Player's volume indicator. Each rises into place and
//! fades out as a kept copy (`Appear`), following what the state asks for after every update.
use std::time::Instant;

use lucidra_kit::anim::Appear;
use lucidra_kit::motion::{self, Moving};

use crate::viewer::Wrap;

/// What the volume indicator says: muted (or zero), else the percent.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Volume {
    pub silent: bool,
    pub percent: u8,
}

/// The card centred over the Player: the error, or the Resume offer (at this many seconds).
#[derive(Debug, Clone, PartialEq)]
pub enum Card {
    Failure(crate::video::Failure),
    Resume(f64),
}

impl Card {
    /// The card the Player shows now: the error, else the Resume offer.
    // ponytail: the error card clones its message each update while it shows (a rare, short
    // state); borrow it in `Asked` when an error card is ever up for long.
    pub fn of(v: &crate::video::Video) -> Option<Card> {
        match (v.covers(), &v.failure) {
            (false, _) => None,
            (true, Some(f)) => Some(Card::Failure(f.clone())),
            (true, None) => v
                .resume_shown()
                .then(|| Card::Resume(v.resume.map_or(0.0, |r| r.at))),
        }
    }
}

/// What the state asks to be shown now.
#[derive(Debug, Clone, Default)]
pub struct Asked {
    pub wrap: Option<Wrap>,
    pub copied: bool,
    pub volume: Option<Volume>,
    /// The Viewer's zoom menu is open.
    pub zoom_menu: bool,
    /// The Viewer's minimap is wanted (the photo is larger than the stage).
    pub minimap: bool,
    /// The Player's speed / subtitles / audio / more menu.
    pub video_menu: Option<crate::video::Menu>,
    /// The Player's error or Resume card.
    pub video_card: Option<Card>,
}

#[derive(Debug, Clone)]
pub struct Notes {
    pub wrap: Appear<Wrap>,
    pub copied: Appear<()>,
    pub volume: Appear<Volume>,
    /// The Viewer's zoom menu (`MENU`): grows in and leaves as a copy.
    pub zoom_menu: Appear<()>,
    /// The Viewer's minimap (`MENU`-like: grows in, fades out as a copy).
    pub minimap: Appear<()>,
    /// The Player's menus (`MENU`: grow in, leave as a copy), like the zoom menu.
    pub video_menu: Appear<crate::video::Menu>,
    /// The Player's error and Resume cards (`Appear`).
    pub video_card: Appear<Card>,
}

fn follow<T: PartialEq + Clone>(a: &mut Appear<T>, asked: Option<T>, now: Instant) {
    match (asked, a.on()) {
        (Some(v), false) => a.show(v, now),
        (Some(v), true) => a.refresh(v),
        (None, true) => a.hide(now),
        (None, false) => {}
    }
}

/// `a` as drawn at `now`: coming, in or leaving by its own motion; a state that asks for it but
/// was never updated (a golden or a test builds one by hand) draws it plain, in place.
pub fn drawn<'a, T: Clone, M: 'a>(
    a: &Appear<T>,
    asked: Option<T>,
    now: Instant,
    build: impl Fn(&T) -> iced::Element<'a, M>,
) -> iced::Element<'a, M> {
    a.view(now, None, &build)
        .or_else(|| asked.map(|v| build(&v)))
        .unwrap_or_else(|| iced::widget::Space::new().into())
}

impl Notes {
    /// All three hidden, nothing moving.
    pub fn new(now: Instant) -> Notes {
        Notes {
            wrap: Appear::new(motion::TOAST_PACE, motion::TOAST_ENTER, now),
            copied: Appear::new(motion::TOAST_PACE, motion::TOAST_ENTER, now),
            volume: Appear::new(motion::TOAST_PACE, motion::TOAST_ENTER, now),
            zoom_menu: Appear::new(motion::WIDGET, motion::MENU_ENTER, now),
            minimap: Appear::new(motion::WIDGET, motion::POPOVER_ENTER, now),
            video_menu: Appear::new(motion::WIDGET, motion::MENU_ENTER, now),
            video_card: Appear::new(motion::DIALOG, motion::DIALOG_ENTER, now),
        }
    }

    /// After an update: each note turns toward what is asked (it comes in, is refreshed in place
    /// while it stays, or hides as a copy).
    pub fn follow(&mut self, asked: Asked, now: Instant) {
        follow(&mut self.wrap, asked.wrap, now);
        follow(&mut self.copied, asked.copied.then_some(()), now);
        follow(&mut self.volume, asked.volume, now);
        follow(&mut self.zoom_menu, asked.zoom_menu.then_some(()), now);
        follow(&mut self.minimap, asked.minimap.then_some(()), now);
        follow(&mut self.video_menu, asked.video_menu, now);
        follow(&mut self.video_card, asked.video_card, now);
    }

    /// A frame: leaving copies that are gone are let go.
    pub fn prune(&mut self, now: Instant) {
        self.wrap.prune(now);
        self.copied.prune(now);
        self.volume.prune(now);
        self.zoom_menu.prune(now);
        self.minimap.prune(now);
        self.video_menu.prune(now);
        self.video_card.prune(now);
    }
}

impl Moving for Notes {
    fn moving(&self, now: Instant) -> bool {
        self.wrap.moving(now)
            || self.copied.moving(now)
            || self.volume.moving(now)
            || self.zoom_menu.moving(now)
            || self.minimap.moving(now)
            || self.video_menu.moving(now)
            || self.video_card.moving(now)
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    /// AC-ML-5 Appear: a note rises in when asked, stays drawn as a copy while it leaves, is let
    /// go after, and the clock is wanted only meanwhile; under reduced motion nothing moves.
    #[test]
    fn ac_ml_5_a_note_comes_in_leaves_as_a_copy_and_the_clock_stops() {
        lucidra_kit::fade::set_cpu(false);
        motion::set_reduced(false);
        let t0 = Instant::now();
        let mut n = Notes::new(t0);
        assert!(!n.moving(t0) && !n.wrap.visible(t0));
        n.follow(
            Asked {
                wrap: Some(Wrap::First),
                ..Asked::default()
            },
            t0,
        );
        assert!(n.moving(t0) && n.wrap.visible(t0) && n.wrap.alpha(t0) < 1.0);
        let in_ = t0 + Duration::from_secs(2);
        assert!(!n.moving(in_) && n.wrap.alpha(in_) == 1.0);
        n.follow(Asked::default(), in_);
        assert!(n.moving(in_), "it leaves softly");
        assert!(
            n.wrap.visible(in_) && n.wrap.value() == Some(&Wrap::First),
            "as a copy"
        );
        let gone = in_ + Duration::from_secs(2);
        n.prune(gone);
        assert!(!n.moving(gone) && !n.wrap.visible(gone) && n.wrap.value().is_none());
        // the volume indicator follows the wheel without restarting its entrance
        let v = |percent| Asked {
            volume: Some(Volume {
                silent: false,
                percent,
            }),
            ..Asked::default()
        };
        n.follow(
            Asked {
                zoom_menu: true,
                ..v(40)
            },
            gone,
        );
        assert!(
            n.zoom_menu.on() && n.zoom_menu.visible(gone),
            "the zoom menu comes in"
        );
        let part = gone + Duration::from_millis(40);
        let a = n.volume.alpha(part);
        n.follow(v(45), part);
        assert_eq!(n.volume.alpha(part), a, "refreshed in place");
        assert_eq!(n.volume.value().map(|v| v.percent), Some(45));
        motion::set_reduced(true);
        let mut n = Notes::new(gone);
        n.follow(
            Asked {
                copied: true,
                ..Asked::default()
            },
            gone,
        );
        assert!(!n.moving(gone) && n.copied.alpha(gone) == 1.0, "instant");
        motion::set_reduced(false);
    }

    /// AC-ML-5 MENU / Appear: the Player's speed, subtitle and audio menus grow in and leave as a
    /// copy (one menu turns into another in place), the resume and error cards likewise; the
    /// clock stops after; reduced motion is instant.
    #[test]
    fn ac_ml_5_the_player_menus_and_cards_come_in_and_leave_as_copies() {
        use crate::video::{Failure, Menu};
        lucidra_kit::fade::set_cpu(false);
        motion::set_reduced(false);
        let t0 = Instant::now();
        let mut n = Notes::new(t0);
        n.follow(
            Asked {
                video_menu: Some(Menu::Speed),
                video_card: Some(Card::Resume(2467.0)),
                ..Asked::default()
            },
            t0,
        );
        assert!(n.moving(t0) && n.video_menu.alpha(t0) < 1.0 && n.video_card.alpha(t0) < 1.0);
        let in_ = t0 + Duration::from_secs(2);
        assert!(!n.moving(in_));
        // the menu closes: it stays as a copy while it leaves
        n.follow(
            Asked {
                video_card: Some(Card::Failure(Failure::Unplayable("x".into()))),
                ..Asked::default()
            },
            in_,
        );
        assert!(n.moving(in_) && n.video_menu.visible(in_));
        assert_eq!(n.video_menu.value(), Some(&Menu::Speed), "as a copy");
        assert!(
            matches!(n.video_card.value(), Some(Card::Failure(_))),
            "the card turns into the error in place"
        );
        let gone = in_ + Duration::from_secs(2);
        n.prune(gone);
        assert!(!n.video_menu.visible(gone) && !n.moving(gone), "clock off");
        motion::set_reduced(true);
        let mut n = Notes::new(gone);
        n.follow(
            Asked {
                video_menu: Some(Menu::Audio),
                ..Asked::default()
            },
            gone,
        );
        assert!(
            !n.moving(gone) && n.video_menu.alpha(gone) == 1.0,
            "instant"
        );
        motion::set_reduced(false);
    }
}
