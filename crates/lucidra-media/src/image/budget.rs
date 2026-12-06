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
}

impl Drop for Reservation {
    fn drop(&mut self) {
        self.budget.give_back(self.bytes);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;
    use std::time::Duration;

    fn budget(total: usize) -> &'static Budget {
        Box::leak(Box::new(Budget::new(total)))
    }

    #[test]
    fn s1_a_decode_waits_while_others_hold_the_budget() {
        let b = budget(100);
        let first = b.reserve(70);
        let (to, from) = mpsc::channel();
        let waiter = std::thread::spawn(move || {
            let r = b.reserve(50);
            to.send(r.bytes()).unwrap();
        });
        assert!(
            from.recv_timeout(Duration::from_millis(200)).is_err(),
            "70 + 50 > 100: the second waits"
        );
        drop(first);
        assert_eq!(from.recv_timeout(Duration::from_secs(10)).unwrap(), 50);
        waiter.join().unwrap();
        assert_eq!(b.used(), 0, "every reservation gave its bytes back");
    }

    #[test]
    fn s1_one_job_larger_than_the_budget_runs_alone() {
        let b = budget(100);
        let r = b.reserve(5_000);
        assert_eq!(r.bytes(), 100);
        drop(r);
        assert_eq!(b.used(), 0);
    }

    #[test]
    fn s1_growing_never_holds_and_waits() {
        // two jobs hold 40 each and both grow to 90: without giving back first, each would wait
        // for the other forever
        let b = budget(100);
        let (to, from) = mpsc::channel();
        let mut handles = Vec::new();
        for _ in 0..2 {
            let to = to.clone();
            let mut r = b.reserve(40);
            handles.push(std::thread::spawn(move || {
                r.grow_to(90);
                std::thread::sleep(Duration::from_millis(20));
                to.send(r.bytes()).unwrap();
            }));
        }
        for _ in 0..2 {
            assert_eq!(from.recv_timeout(Duration::from_secs(10)).unwrap(), 90);
        }
        for h in handles {
            h.join().unwrap();
        }
        assert_eq!(b.used(), 0);
    }
}
