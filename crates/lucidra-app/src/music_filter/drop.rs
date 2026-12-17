// SPDX-License-Identifier: GPL-3.0-or-later
//! The drop of an opening checklist (AC-FD-5): it fades in and slides down a few px from its chip
//! (`motion::POPOVER_ENTER`, the kit's `Appear`; reduced motion and the CPU renderer: in place).
//! One clock per open list: a press on another chip starts the new list's drop, not the old
//! one's. No timer: the app asks for frames only while [`State::dropping`] says so.
use std::time::Instant;

use lucidra_kit::anim::Appear;
use lucidra_kit::motion::{self, Moving};

use super::{Field, State};

pub type Drop = Appear<Field>;

/// Nothing open, nothing moving.
pub fn hidden() -> Drop {
    Appear::new(motion::WIDGET, motion::POPOVER_ENTER, Instant::now())
}

impl State {
    /// After a change: a list that opened (or another one that took its place) starts its drop
    /// from closed; a list that closed is gone at once.
    // ponytail: closing is immediate (no leaving copy), like the checklist's host layer; add a
    // short fade with `Appear::hide` if the owner wants one.
    pub(super) fn sync_drop(&mut self, before: Option<Field>) {
        if self.open == before {
            return;
        }
        self.drop = hidden();
        if let Some(f) = self.open {
            self.drop.show(f, Instant::now());
        }
    }

    /// Starts the open list's drop at `now` (the frame clock's time, for a host that has one).
    pub fn restart_drop(&mut self, now: Instant) {
        self.drop = Appear::new(motion::WIDGET, motion::POPOVER_ENTER, now);
        if let Some(f) = self.open {
            self.drop.show(f, now);
        }
    }

    /// The drop is still moving at `now`: the frame clock is wanted.
    pub fn dropping(&self, now: Instant) -> bool {
        self.drop.moving(now)
    }

    /// The drop of the open list.
    pub fn drop(&self) -> &Drop {
        &self.drop
    }
}
