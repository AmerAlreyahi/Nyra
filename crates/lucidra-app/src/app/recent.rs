// SPDX-License-Identifier: GPL-3.0-or-later
//! The Music page's "Recently played" is frozen while the page is shown (owner, 2026-12-15): a
//! song that starts playing does not move its row under the pointer. It is read again when the
//! user comes back to Music or the library refreshes.

use super::*;
use lucidra_core::settings::Played;

impl State {
    /// The songs Recently played shows: the list as the page found it, else the live one.
    pub fn recent_shown(&self) -> &[Played] {
        self.recent_view
            .as_deref()
            .unwrap_or(&self.settings.player.recent)
    }

    /// Before a message: on Music, keep the list as it is now (once per visit).
    pub(super) fn freeze_recent(&mut self) {
        if self.recent_view.is_none() && self.route() == Route::Music {
            self.recent_view = Some(self.settings.player.recent.clone());
        }
    }

    /// Another page, or a new catalog: let the list follow the live one again.
    pub(super) fn thaw_recent(&mut self) {
        self.recent_view = None;
    }

    /// After a message: a library refresh (a new catalog generation) thaws the list.
    pub(super) fn follow_recent(&mut self) {
        if self.recent_gen != self.library.generation {
            self.recent_gen = self.library.generation;
            self.thaw_recent();
        }
    }
}
