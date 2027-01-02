// SPDX-License-Identifier: GPL-3.0-or-later
//! The short notes that come and go over the media (AC-ML-5 `Appear`): the Viewer's "Back to the
//! first photo", the "Copied" pill and the Player's volume indicator. Each rises into place and
//! fades out as a kept copy (`Appear`), following what the state asks for after every update.
use std::time::Instant;

use iced::widget::image::Handle;
use lucidra_kit::anim::{Appear, Crossfade};
use lucidra_kit::motion::{self, Moving};

use crate::viewer::Wrap;

/// What the Player's one note says: what a key just did, else the volume (muted or zero, or the
/// percent).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Volume {
    pub silent: bool,
    pub percent: u8,
    pub said: Option<String>,
}

impl Volume {
    pub fn of(state: &crate::app::State) -> Volume {
        let (percent, muted) = state.video.volume(&state.settings.player);
        Volume {
            silent: muted || percent == 0,
            percent,
            said: state.video.said.clone(),
        }
    }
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
    /// The Viewer's "Moved to trash · Undo" (or a failure) over the toolbar.
    pub files: Option<crate::viewer::files::Line>,
    /// What the TV that plays the film has to say.
    pub tv: Option<crate::video::cast::Note>,
    /// The picture behind "Playing on", while there is a TV.
    pub cast: Option<Option<Handle>>,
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
    /// The Viewer's Undo toast (`Appear`, the toast's rise).
    pub files: Appear<crate::viewer::files::Line>,
    pub tv: Appear<crate::video::cast::Note>,
    pub cast: Crossfade<Option<Handle>>,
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
            files: Appear::new(motion::TOAST_PACE, motion::TOAST_ENTER, now),
            tv: Appear::new(motion::TOAST_PACE, motion::TOAST_ENTER, now),
            cast: Crossfade::new(None, now),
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
        follow(&mut self.files, asked.files, now);
        follow(&mut self.tv, asked.tv, now);
        // (it stays as it was while the stage leaves)
        if let Some(picture) = asked.cast {
            self.cast.show(picture, now);
        }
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
        self.files.prune(now);
        self.tv.prune(now);
        self.cast.prune(now);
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
            || self.files.moving(now)
            || self.tv.moving(now)
            || self.cast.moving(now)
    }
}

#[cfg(test)]
#[path = "notes_tests.rs"]
mod tests;
