// SPDX-License-Identifier: GPL-3.0-or-later
//! Shared pause/saver gate for background library work (`docs/specs/tagging.md` Guard 6).
//! Workers call [`Gate::wait`] between items; there is no second pause flag.
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Condvar, Mutex};

/// Saver mode's hold bit.
pub const SAVER: u8 = 1;

#[derive(Default)]
struct State {
    bits: u8,
    closed: bool,
}

/// Holds background work while any reason bit is set.
#[derive(Default)]
pub struct Gate {
    state: Mutex<State>,
    changed: Condvar,
}

impl Gate {
    /// Replaces the hold bits (`0`: nothing holds; every waiter proceeds).
    pub fn set(&self, bits: u8) {
        self.lock().bits = bits;
        self.changed.notify_all();
    }

    /// Whether any hold bit is currently set.
    pub fn held(&self) -> bool {
        let s = self.lock();
        s.bits != 0 && !s.closed
    }

    /// Returns `false` immediately if unheld; otherwise blocks until released, closed, or `cancel`
    /// is set with [`Gate::wake`].
    pub fn wait(&self, cancel: &AtomicBool) -> bool {
        let mut s = self.lock();
        let mut waited = false;
        while s.bits != 0 && !s.closed && !cancel.load(Ordering::Relaxed) {
            waited = true;
            s = self.changed.wait(s).unwrap_or_else(|e| e.into_inner());
        }
        waited
    }

    /// Wakes waiters after setting `cancel`.
    pub fn wake(&self) {
        drop(self.lock());
        self.changed.notify_all();
    }

    /// Unblocks all waiters permanently when the library shuts down.
    pub fn close(&self) {
        self.lock().closed = true;
        self.changed.notify_all();
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }
}
