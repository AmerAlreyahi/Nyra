// SPDX-License-Identifier: GPL-3.0-or-later
//! The decoders' memory budget (review should-fix 1, breaker 4): every decode job reserves what
//! it will hold (the file's bytes, then the decode's buffers, estimated from the header) before
//! it allocates, and waits while the jobs already running hold too much. One job larger than the
//! whole budget runs alone. Nothing polls: a waiting job sleeps on a condvar until a reservation
//! ends.
//!
//! No hold-and-wait: a reservation that cannot grow at once gives back what it holds and then
//! waits for the larger amount, so two growing jobs never wait on each other.
use std::sync::{Condvar, Mutex};

/// The bytes all running decodes may hold at once (the window's five neighbours and a full
/// level of ordinary photos fit; two 200 MP bombs do not).
pub const DECODE_BUDGET: usize = 1536 << 20;

/// What the decode pool shares.
pub static MEMORY: Budget = Budget::new(DECODE_BUDGET);

/// A byte budget shared by threads.
#[derive(Debug)]
pub struct Budget {
    total: usize,
    used: Mutex<usize>,
    freed: Condvar,
}

impl Budget {
    pub const fn new(total: usize) -> Budget {
        Budget {
            total,
            used: Mutex::new(0),
            freed: Condvar::new(),
        }
    }

    /// The bytes reserved now.
    pub fn used(&self) -> usize {
        *self.lock()
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, usize> {
        // (only plain arithmetic runs under the lock: a poisoned lock is still consistent)
        self.used.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Waits until `bytes` (at most the whole budget) are free and takes them.
    pub fn reserve(&'static self, bytes: u64) -> Reservation {
        let want = self.clamp(bytes);
        let mut used = self.lock();
        while *used + want > self.total {
            used = self.freed.wait(used).unwrap_or_else(|e| e.into_inner());
        }
        *used += want;
        Reservation {
            budget: self,
            bytes: want,
        }
    }

    /// Like [`Self::reserve`], but wakes periodically to check `cancelled` so a cancelled job
    /// returns `None` promptly instead of blocking until another decode frees budget (round-3
    /// item 8).
    pub fn reserve_cancellable(
        &'static self,
        bytes: u64,
        cancelled: impl Fn() -> bool,
    ) -> Option<Reservation> {
        const SLICE: std::time::Duration = std::time::Duration::from_millis(25);
        let want = self.clamp(bytes);
        let mut used = self.lock();
        while *used + want > self.total {
            if cancelled() {
                return None;
            }
            let (guard, _) = self
                .freed
                .wait_timeout(used, SLICE)
                .unwrap_or_else(|e| e.into_inner());
            used = guard;
        }
        *used += want;
        Some(Reservation {
            budget: self,
            bytes: want,
        })
    }

    fn clamp(&self, bytes: u64) -> usize {
        usize::try_from(bytes).unwrap_or(usize::MAX).min(self.total)
    }

    fn give_back(&self, bytes: usize) {
        if bytes == 0 {
            return;
        }
        let mut used = self.lock();
        *used = used.saturating_sub(bytes);
        drop(used);
        self.freed.notify_all();
    }
}

/// Bytes held from a [`Budget`] until dropped (a panicking job unwinds and gives them back).
#[derive(Debug)]
pub struct Reservation {
    budget: &'static Budget,
    bytes: usize,
}

impl Reservation {
    /// The bytes held.
    pub fn bytes(&self) -> usize {
        self.bytes
    }

    /// Holds at least `bytes` (at most the whole budget): grows at once when there is room,
    /// else gives back what it holds and waits for the whole amount.
    pub fn grow_to(&mut self, bytes: u64) {
        let b = self.budget;
        let want = b.clamp(bytes);
        if want <= self.bytes {
            return;
        }
        {
            let mut used = b.lock();
            if *used - self.bytes + want <= b.total {
                *used += want - self.bytes;
                self.bytes = want;
                return;
            }
        }
        b.give_back(std::mem::take(&mut self.bytes));
        let fresh = b.reserve(want as u64);
        self.bytes = fresh.bytes;
        std::mem::forget(fresh);
    }

    /// Shrinks the held reservation down to `bytes`, returning the excess to the budget at once
    /// (round-2 review item 1: drop temporary decode working-set bytes once only the file stays).
    pub fn shrink_to(&mut self, bytes: u64) {
        let want = self.budget.clamp(bytes);
        if want < self.bytes {
            let excess = self.bytes - want;
            self.bytes = want;
            self.budget.give_back(excess);
        }
    }
}

impl Drop for Reservation {
    fn drop(&mut self) {
        self.budget.give_back(self.bytes);
    }
}

#[cfg(test)]
#[path = "budget_tests.rs"]
mod tests;
