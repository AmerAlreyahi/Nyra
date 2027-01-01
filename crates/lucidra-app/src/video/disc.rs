// SPDX-License-Identifier: GPL-3.0-or-later
//! A DVD or a Blu-ray in the Player (docs/specs/discs.md): its titles, its own menu, and why one does not play.
//! What the disc holds comes from the engine as it opens it.

use super::*;
use iced::Point;
use lucidra_player::disc::{self, Kind, Pick};

/// What the Player does with a disc.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Act {
    /// The disc's own menu, or back out of it (its button, G).
    Menu,
    /// This one of its titles, by its place in the list.
    Title(usize),
}

/// The disc that plays; empty for everything else.
#[derive(Debug, Clone, Default)]
pub struct Playing {
    pub disc: Option<disc::Disc>,
    /// What the card it was opened from calls it (a drive of Windows has no name of its own).
    pub called: String,
    pick: Pick,
    /// The engine here can show its own menu.
    pub menu: bool,
    /// The menu is on screen: the arrows, Enter and the mouse are the disc's.
    pub in_menu: bool,
    /// The title that plays, by its place in the disc's list.
    pub title: Option<usize>,
    /// Each title's row: its number and its length.
    pub rows: Vec<String>,
}

impl Playing {
    fn put_in(&mut self, mut disc: disc::Disc, pick: Pick, menu: bool) {
        if disc.name.is_empty() {
            disc.name = std::mem::take(&mut self.called);
        }
        self.title = disc.place(pick);
        self.rows = (disc.titles.iter().enumerate())
            .map(|(i, t)| {
                // (left to right in every language: a number and a clock)
                let time = lucidra_kit::scrubber::timecode(t.secs as f32, 3600.0);
                format!("\u{2066}{}\u{2003}{time}\u{2069}", i + 1)
            })
            .collect();
        self.in_menu = pick == Pick::Menu;
        (self.disc, self.pick, self.menu) = (Some(disc), pick, menu);
    }

    /// It is the disc's main film, by its longest title.
    pub fn is_film(&self, at: usize) -> bool {
        self.disc.as_ref().and_then(disc::Disc::film) == Some(at)
    }
}

impl Video {
    pub(super) fn pick(&self) -> Pick {
        self.disc.pick
    }

    /// What the engine says of a disc. (It tells of an ordinary file's editions too: not ours.)
    pub(super) fn disc_event(&mut self, e: VideoEvent) {
        match e {
            VideoEvent::Disc { disc, pick, menu } => {
                self.disc.put_in(disc, pick, menu);
                // (looked up before it was known to be one)
                self.marks.list.clear();
            }
            _ if self.disc.disc.is_none() => {}
            VideoEvent::DiscMenu(on) => {
                if std::mem::replace(&mut self.disc.in_menu, on) != on {
                    (self.stalled, self.waiting) = (None, None);
                    self.show_chrome();
                }
            }
            VideoEvent::DiscTitle(n) => {
                if let Some(at) = self.disc.disc.as_ref().and_then(|d| d.edition(n)) {
                    self.disc.title = Some(at);
                }
            }
            _ => {}
        }
    }

    pub(super) fn disc_act(&mut self, act: Act, settings: &Settings) -> Task<Msg> {
        self.menu = None;
        let Some(disc) = self.disc.disc.clone().filter(|_| self.playable()) else {
            return Task::none();
        };
        match act {
            Act::Menu if !self.disc.menu => Task::none(),
            Act::Menu if self.disc.in_menu => {
                self.disc_key(disc::Key::Back);
                Task::none()
            }
            // (a Blu-ray's menu is there only when the disc was started with it)
            Act::Menu if disc.kind == Kind::BluRay && self.disc.pick != Pick::Menu => {
                self.replay(Pick::Menu, settings)
            }
            Act::Menu => {
                self.disc_key(disc::Key::Menu);
                if let Some(e) = &self.engine {
                    e.set_paused(false);
                }
                Task::none()
            }
            Act::Title(at) if self.disc.title == Some(at) => Task::none(),
            Act::Title(at) => match disc.titles.get(at) {
                Some(t) => self.replay(Pick::Title(t.number), settings),
                None => Task::none(),
            },
        }
    }

    /// Another part of the same disc, from its start.
    fn replay(&mut self, pick: Pick, settings: &Settings) -> Task<Msg> {
        abloop::reset(&mut self.abloop, self.engine.as_ref());
        self.disc.pick = pick;
        self.ended = false;
        self.next_card = None;
        self.duration = None;
        self.chapters.clear();
        self.place(0.0);
        self.load(0.0, false, settings)
    }

    fn disc_key(&self, key: disc::Key) {
        if let Some(e) = &self.engine {
            e.disc_key(key);
        }
    }

    /// The disc's own menu is on screen and takes what is pressed.
    pub fn in_disc_menu(&self) -> bool {
        self.disc.in_menu && self.playable() && !self.mini
    }

    /// The arrows and Enter, while the disc's menu shows: `true` when one was its.
    pub(super) fn menu_key(&self, key: Key) -> bool {
        use disc::Key as D;
        let to = match key {
            _ if !self.in_disc_menu() || self.menu.is_some() => return false,
            Key::VolumeUp => D::Up,
            Key::VolumeDown => D::Down,
            Key::Seek {
                forward: true,
                fine: false,
            } => D::Right,
            Key::Seek {
                forward: false,
                fine: false,
            } => D::Left,
            Key::Enter => D::Select,
            _ => return false,
        };
        self.disc_key(to);
        true
    }

    /// The mouse over the disc's menu, or its press there; `false`: it was not the menu's.
    pub(super) fn menu_mouse(&self, at: Point, press: bool) -> bool {
        if !self.in_disc_menu() {
            return false;
        }
        let Some((x, y)) = self.in_picture(at) else {
            return false;
        };
        self.disc_key(match press {
            true => disc::Key::Press(x, y),
            false => disc::Key::Point(x, y),
        });
        true
    }

    pub(super) fn disc_back(&mut self) {
        self.disc_key(disc::Key::Back);
    }

    /// Why a film could not be opened: a disc has reasons of its own.
    pub(super) fn why_not(&self, message: String) -> Failure {
        let kind = self.disc.disc.as_ref().map(|d| (d.kind, d.locked));
        match kind {
            Some((kind, _)) if message == lucidra_player::video::NO_DISCS => {
                Failure::NoDiscs(kind, message)
            }
            Some((kind, true)) => Failure::Locked(kind, message),
            _ => Failure::Unplayable(message),
        }
    }
}

/// Something the Player opens: a film, or the image of a disc. (A folder that holds a disc is looked into on a
/// thread of its own: `State::look_for_disc`.)
pub fn opens(path: &Path) -> bool {
    lucidra_player::video::is_video(path) || disc::is_disc(path)
}

/// A disc's own drive ("D:\"): the next disc there is another one, so no place is remembered for it.
pub(super) fn is_drive(path: &Path) -> bool {
    path.parent().is_none()
}

#[cfg(test)]
#[path = "disc_tests.rs"]
mod tests;
