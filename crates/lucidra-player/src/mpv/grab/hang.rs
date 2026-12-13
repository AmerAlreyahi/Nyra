// SPDX-License-Identifier: GPL-3.0-or-later
//! Work that may never come back (a handle closing on a dead drive, a `stat` on a hung share): a
//! [`Token`] marks it while it runs, and only work running longer than [`STUCK_AFTER`] counts as
//! stuck. A grab refuses to start a new handle while [`MAX_STUCK`] are stuck ([`super::Fail::Stuck`],
//! not final: the film is asked again later); ordinary closing handles never count.
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

/// Work running this long is stuck.
pub(super) const STUCK_AFTER: Duration = Duration::from_secs(3);
/// This many stuck pieces of work stop new handles.
pub(super) const MAX_STUCK: usize = 4;

static RUNNING: Mutex<Vec<(u64, Instant)>> = Mutex::new(Vec::new());
static NEXT: AtomicU64 = AtomicU64::new(0);

fn running() -> std::sync::MutexGuard<'static, Vec<(u64, Instant)>> {
    RUNNING.lock().unwrap_or_else(|e| e.into_inner())
}

/// Marks a piece of work as running until it is dropped.
pub(super) struct Token(u64);

pub(super) fn begin() -> Token {
    let id = NEXT.fetch_add(1, Ordering::Relaxed);
    running().push((id, Instant::now()));
    Token(id)
}

impl Drop for Token {
    fn drop(&mut self) {
        running().retain(|(id, _)| *id != self.0);
    }
}

/// Work running (stuck or not).
pub(super) fn count() -> usize {
    running().len()
}

/// Work that has been running longer than `after`.
pub(super) fn stuck_after(after: Duration) -> usize {
    running()
        .iter()
        .filter(|(_, t)| t.elapsed() >= after)
        .count()
}

pub(super) fn stuck() -> usize {
    stuck_after(STUCK_AFTER)
}
