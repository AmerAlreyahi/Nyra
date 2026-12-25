// SPDX-License-Identifier: GPL-3.0-or-later
//! Closing the window while music plays (docs/specs/background-music.md, AC-BG-1..8): the window
//! hides (never destroyed: Windows SMTC and macOS need its handle), a tray icon keeps Lucidra
//! reachable, and the music plays on. Linux has no tray here: the window minimises.

#[cfg(not(test))]
use std::sync::Arc;

#[cfg(not(test))]
use iced::futures::channel::mpsc;
use iced::{Subscription, Task, window};
use lucidra_kit::float_player::Press;
#[cfg(not(test))]
use lucidra_platform::tray::Art;
use lucidra_platform::tray::{self, Labels, Tray};

use super::*;
use crate::jobs::Slot;

/// What a close request does (AC-BG-8).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OnClose {
    Quit,
    /// Hide the window; the tray brings it back.
    Hide,
    /// Minimise it (no tray on this platform, or it could not be made).
    Minimise,
}

/// The one decision: `keep` is Settings › Player's switch, `item` what is current, `tray` whether
/// a tray can be had here. Only a song keeps the app alive; a film or nothing quits.
/// `work`: the tagging run is going and the user wants it to carry on
/// (Settings › Library › Smart categories › Keep working in the background, AC-TAG-11).
pub fn on_close(keep: bool, item: Option<Item>, tray: bool, work: bool) -> OnClose {
    match (keep && item == Some(Item::Song) || work, tray) {
        (true, true) => OnClose::Hide,
        (true, false) => OnClose::Minimise,
        _ => OnClose::Quit,
    }
}

/// "Title — Artist", the title alone without an artist, "Nyra" with neither.
pub fn tooltip(title: &str, artist: Option<&str>) -> String {
    match (
        title.trim(),
        artist.map(str::trim).filter(|a| !a.is_empty()),
    ) {
        ("", Some(a)) => a.to_string(),
        ("", None) => "Nyra".to_string(),
        (t, Some(a)) => format!("{t} — {a}"),
        (t, None) => t.to_string(),
    }
}

/// The tray and whether the window is hidden behind it.
#[derive(Default)]
pub struct Background {
    /// Made on the first hide, kept (hidden) after the window is back.
    tray: Option<Tray>,
    pub hidden: bool,
    /// The tooltip last handed to the tray.
    tip: String,
    generation: u64,
    /// Tests: act as if a tray had been made (the real one needs a desktop).
    #[cfg(test)]
    pub pretend: bool,
}

impl Background {
    fn available(&self) -> bool {
        #[cfg(test)]
        if self.pretend {
            return true;
        }
        tray::AVAILABLE
    }

    /// The channel of what the user does on the tray: only while a tray exists (no timer).
    pub fn subscription(&self) -> Option<Subscription<tray::Event>> {
        self.tray
            .is_some()
            .then(|| Subscription::run_with(self.generation, events))
    }

    /// The tray goes with the window: its icon is removed (no ghost in the notification area).
    pub fn drop_tray(&mut self) {
        self.tray = None;
    }
}

/// Where the tray's handler sends what the user did; keyed by generation like the OS media's.
static EVENTS: Slot<tray::Event> = Slot::new();

fn events(generation: &u64) -> impl iced::futures::Stream<Item = tray::Event> + use<> {
    EVENTS.stream(*generation)
}

fn labels() -> Labels {
    let s = i18n::s();
    Labels {
        show: s.tray_show,
        play_pause: s.tray_play_pause,
        next: s.m_next,
        previous: s.m_previous,
        quit: s.tray_quit,
    }
}

impl State {
    /// A close request: the ✕, Alt+F4, the taskbar's Close window.
    pub(super) fn close_requested(&mut self, id: window::Id) -> Task<Message> {
        let act = on_close(
            self.settings.general.close() == lucidra_core::settings_v02::Close::Tray,
            self.current_item(),
            self.bg.available(),
            self.library.smart.keeps_alive(),
        );
        match act {
            OnClose::Quit => self.close(id),
            OnClose::Minimise => window::minimize(id, true),
            OnClose::Hide => self.hide(id),
        }
    }

    /// `--tray` (the log-in entry): the window that just opened goes to the tray, or minimises
    /// where there is none.
    pub(super) fn start_hidden(&mut self, id: window::Id) -> Task<Message> {
        self.hide(id)
    }

    /// Hides the window and shows the tray; without a tray the window only minimises, so it is
    /// never hidden with no way back (AC-BG-7).
    fn hide(&mut self, id: window::Id) -> Task<Message> {
        if !self.ensure_tray() {
            return window::minimize(id, true);
        }
        self.bg.tip = self.tray_tip();
        if let Some(tray) = &self.bg.tray {
            tray.set_labels(&labels());
            tray.set_tooltip(&self.bg.tip);
            tray.set_visible(true);
        }
        self.bg.hidden = true;
        // (what is saved now survives a crash while it plays on)
        self.remember();
        window::set_mode(id, window::Mode::Hidden)
    }

    #[cfg(not(test))]
    fn ensure_tray(&mut self) -> bool {
        if self.bg.tray.is_none() {
            self.bg.tray = self.make_tray();
        }
        self.bg.tray.is_some()
    }

    #[cfg(test)]
    fn ensure_tray(&mut self) -> bool {
        self.bg.pretend
    }

    #[cfg(not(test))]
    fn make_tray(&mut self) -> Option<Tray> {
        let (width, height, rgba) = super::boot::icon_rgba()?;
        self.bg.generation += 1;
        let generation = self.bg.generation;
        let (tx, rx) = mpsc::unbounded();
        EVENTS.install(generation, rx);
        let sink: tray::Sink = Arc::new(move |e| {
            let _ = tx.unbounded_send(e);
        });
        let art = Art {
            rgba,
            width,
            height,
        };
        let made = Tray::new(&art, &labels(), &self.tray_tip(), sink);
        if made.is_none() {
            EVENTS.clear(generation);
        }
        made
    }

    fn tray_tip(&self) -> String {
        match self.player.current() {
            Some(t) => tooltip(&t.title, t.artist()),
            None => tooltip("", None),
        }
    }

    /// The tooltip follows the song while the window is hidden (only then, only when it changes).
    pub(super) fn sync_tray(&mut self) {
        if !self.bg.hidden {
            return;
        }
        let tip = self.tray_tip();
        if tip != self.bg.tip {
            if let Some(tray) = &self.bg.tray {
                tray.set_tooltip(&tip);
            }
            self.bg.tip = tip;
        }
    }

    /// The window comes back, focused (the tray's Show or click, a second launch).
    pub(super) fn reveal(&mut self) -> Task<Message> {
        let Some(id) = self.window else {
            return Task::none();
        };
        let mut tasks = Vec::new();
        if self.bg.hidden {
            self.bg.hidden = false;
            if let Some(tray) = &self.bg.tray {
                tray.set_visible(false);
            }
            tasks.push(window::set_mode(id, window::Mode::Windowed));
        }
        tasks.push(window::minimize(id, false));
        tasks.push(window::gain_focus(id));
        Task::batch(tasks)
    }

    pub(super) fn tray_event(&mut self, ev: tray::Event) -> Task<Message> {
        match ev {
            tray::Event::Show => self.reveal(),
            // (a tray exists only after the window opened: the id is always known)
            tray::Event::Quit => self.close(self.window.unwrap_or_else(window::Id::unique)),
            tray::Event::PlayPause => self.step_msg(Press::PlayPause),
            tray::Event::Next => self.step_msg(Press::Next),
            tray::Event::Previous => self.step_msg(Press::Previous),
        }
    }

    fn step_msg(&mut self, p: Press) -> Task<Message> {
        self.step(Message::Current(current::Msg::Press(p)))
    }
}

#[cfg(test)]
#[path = "background_tests.rs"]
mod tests;
