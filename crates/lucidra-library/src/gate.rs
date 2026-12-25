// SPDX-License-Identifier: GPL-3.0-or-later
//! The one hold on the library's background work (ADR 0025 §3, spec `saver-mode.md` AC-SAVER-5):
//! reasons are bits, the work asks [`Gate::wait`] between files, and it blocks in a condvar (no
//! sleep, no timer) while any bit is set. Saver mode sets [`SAVER`]; the user's Pause (IDX-UI)
//! and the tagging helper's hold take their own bits of this same gate: there is no second pause
//! path (`ac_saver_8_one_gate` fails if one appears).
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Condvar, Mutex};

/// Saver mode's bit.
pub const SAVER: u8 = 1;
/// The user's Pause (Activity card): its own bit, so Saver mode lifting its hold never lifts it.
pub const USER: u8 = 2;

#[derive(Default)]
struct State {
    bits: u8,
    /// The library is going away: nothing waits any more.
    closed: bool,
}

/// Holds work while any reason bit is set.
#[derive(Default)]
pub struct Gate {
    state: Mutex<State>,
    changed: Condvar,
}

impl Gate {
    /// A gate with these reasons set from the start (a scan started now waits at once).
    pub fn new(bits: u8) -> Gate {
        Gate {
            state: Mutex::new(State {
                bits,
                closed: false,
            }),
            changed: Condvar::new(),
        }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Replaces the reasons (`0`: nothing holds; every waiter goes on).
    pub fn set(&self, bits: u8) {
        self.lock().bits = bits;
        self.changed.notify_all();
    }

    /// Replaces Saver mode's reasons (every bit but [`USER`]); the user's Pause stays as it is.
    pub fn set_reasons(&self, bits: u8) {
        let mut s = self.lock();
        s.bits = (s.bits & USER) | (bits & !USER);
        drop(s);
        self.changed.notify_all();
    }

    /// Sets one reason.
    pub fn raise(&self, bit: u8) {
        self.lock().bits |= bit;
        self.changed.notify_all();
    }

    /// Clears one reason.
    pub fn lower(&self, bit: u8) {
        self.lock().bits &= !bit;
        self.changed.notify_all();
    }

    /// Some reason holds the work now.
    pub fn held(&self) -> bool {
        let s = self.lock();
        s.bits != 0 && !s.closed
    }

    /// Returns at once when nothing holds (`false`); else blocks until the hold is lifted, the
    /// library closes, or `cancel` is set and [`Gate::wake`] was called (`true`: it had to wait).
    pub fn wait(&self, cancel: &AtomicBool) -> bool {
        let mut s = self.lock();
        let mut waited = false;
        while s.bits != 0 && !s.closed && !cancel.load(Ordering::Relaxed) {
            waited = true;
            s = self.changed.wait(s).unwrap_or_else(|e| e.into_inner());
        }
        waited
    }

    /// Cancel was requested: gets the waiters to look at their flag. (Takes the lock first so a
    /// waiter between its check and its sleep cannot miss it.)
    pub fn wake(&self) {
        drop(self.lock());
        self.changed.notify_all();
    }

    /// The library is dropped: every waiter goes on, for good.
    pub fn close(&self) {
        self.lock().closed = true;
        self.changed.notify_all();
    }
}

#[cfg(test)]
#[path = "gate_tests.rs"]
mod tests;
