// SPDX-License-Identifier: GPL-3.0-or-later
//! The shell's side of the updater (AC-ACT-4, AC-SET2-4): the updater's answers become the
//! activity model's update state, Settings' row and the notices; the buttons of the card, the toast
//! and Settings › Updates act here, once. Nothing here touches the network or the disk: that is
//! the updater's thread (`updates`).
use std::time::Instant;

use iced::{Task, window};
use lucidra_library::Cmd;

use super::*;
use crate::activity::Update;
use crate::activity::notices::Key;
use crate::activity::upd::Act;
use crate::prefs::UpdateRow;
use crate::updates::Restart;

impl State {
    /// Whether the toast on show is drawn now: the "ready" one waits while a film or a slideshow
    /// covers the window and shows when it ends (AC-ACT-4c); the others do not wait.
    pub(crate) fn toast_wanted(&self) -> bool {
        let n = &self.activity.notices;
        let covered = self.video.covers() || self.viewer.slideshow.active;
        n.toast.is_some() && !(covered && n.toast_notice().is_some_and(|t| t.what.stays()))
    }

    /// The updater said something (a job ended, a restart was tried).
    pub(super) fn updates_msg(&mut self, msg: crate::updates::Msg) -> Task<Message> {
        let restart = match &msg {
            crate::updates::Msg::Restarted(r) => Some(*r),
            _ => None,
        };
        self.updates.update(msg, self.now, &self.settings);
        self.follow_updates();
        match restart {
            Some(Restart::Swapped) => self.leave(true),
            Some(Restart::Handed) => self.leave(false),
            _ => Task::none(),
        }
    }

    /// Copies what the updater says into the model Settings and the cards read, and raises the
    /// notices it asked for (the one entry: `State::notify`).
    fn follow_updates(&mut self) {
        let phase = self.updates.phase.clone();
        if phase != Update::Failed {
            self.activity.notices.resolve(Key::Update);
        }
        for n in std::mem::take(&mut self.updates.raise) {
            self.notify(n);
        }
        self.prefs.update_row = UpdateRow::of(&phase);
        self.activity.update = phase;
    }

    /// The card's beat: a moving download's figures.
    pub(super) fn pull_download(&mut self, at: Instant) {
        if self.activity.update.moving() {
            self.updates.pull(at);
            self.follow_updates();
        }
    }

    /// A button of the updates section, the toast, or Settings › Updates.
    pub(crate) fn update_act(&mut self, act: Act) -> Task<Message> {
        let task = match act {
            Act::Pause => {
                self.updates.pause();
                Task::none()
            }
            Act::Resume | Act::Download => self.updates.download(&self.settings),
            // ("Retry" after a failed install runs the install again; else a check runs)
            Act::Check if self.updates.restartable() && self.activity.update == Update::Failed => {
                return self.restart_now();
            }
            Act::Check => self.updates.check_now(&self.settings),
            Act::Restart => return self.restart_now(),
            Act::Later => {
                // (hidden for the session; the pill stays "Update", the history keeps the entry)
                self.activity.notices.toast = None;
                Task::none()
            }
            Act::Notes => {
                let version = match &self.activity.update {
                    Update::Downloading { version, .. } | Update::Ready { version } => {
                        version.clone()
                    }
                    _ => env!("CARGO_PKG_VERSION").into(),
                };
                self.open_release(&version);
                Task::none()
            }
            // (the in-app card; its "Full changelog" link is the one way to the release page)
            Act::WhatsNew => {
                self.card = None;
                self.modal = Modal::None;
                return self.open_news(None);
            }
        };
        self.follow_updates();
        task
    }

    /// "Restart now" (AC-ACT-4d): indexing stops cleanly (it is resumable), the window's state is
    /// saved, the staged update is applied on a thread, and Nyra restarts on its answer. No
    /// confirm: nothing is lost.
    pub(crate) fn restart_now(&mut self) -> Task<Message> {
        self.card = None;
        self.activity.notices.toast = None;
        if self.indexing_now() {
            self.library.send(Cmd::Cancel);
            self.stop_syncs();
        }
        self.save_state();
        let task = self.updates.restart().unwrap_or_else(Task::none);
        self.follow_updates();
        task
    }

    /// The update is in place: Nyra goes, and the new version starts (`relaunch`: this copy starts
    /// it; an installer that was handed the job starts it itself).
    fn leave(&mut self, relaunch: bool) -> Task<Message> {
        self.wind_down();
        if relaunch {
            // ponytail: the same arguments again; the new copy finds the window state saved above
            // (same page, size and place). A start that fails leaves Nyra closed; the user opens it.
            let _ = std::process::Command::new(crate::updates::exe())
                .args(std::env::args_os().skip(1))
                .spawn();
        }
        match self.window {
            Some(id) => window::close(id).chain(iced::exit()),
            None => iced::exit(),
        }
    }
}
