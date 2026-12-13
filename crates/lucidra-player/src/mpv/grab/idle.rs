// SPDX-License-Identifier: GPL-3.0-or-later
//! The idle handles: a grab takes one (or makes one) and gives it back; a janitor thread, started
//! only when a handle is given back and ended once it freed them, frees them all after
//! [`IDLE_FOR`] without a grab (docs/specs/video-thumbnails.md AC-VT-5: no timer while nothing
//! was ever grabbed, and none once the handles are freed).
use std::sync::{Condvar, Mutex};
use std::time::{Duration, Instant};

use super::session::Session;

/// Handles unused for this long are freed.
pub(super) const IDLE_FOR: Duration = Duration::from_secs(30);

struct Store {
    handles: Vec<Session>,
    /// When a handle was last given back, and how long it may then wait.
    last: Instant,
    idle_for: Duration,
    janitor: bool,
}

static STORE: Mutex<Option<Store>> = Mutex::new(None);
static TICK: Condvar = Condvar::new();

fn lock() -> std::sync::MutexGuard<'static, Option<Store>> {
    STORE.lock().unwrap_or_else(|e| e.into_inner())
}

/// An idle handle, if there is one.
pub(super) fn take() -> Option<Session> {
    lock().as_mut().and_then(|s| s.handles.pop())
}

/// Handles waiting to be reused.
pub(super) fn count() -> usize {
    lock().as_ref().map_or(0, |s| s.handles.len())
}

/// Gives a clean handle back for the next grab; starts the janitor if none runs (it waits
/// `idle_for`).
pub(super) fn give_for(session: Session, idle_for: Duration) {
    let mut g = lock();
    let store = g.get_or_insert_with(|| Store {
        handles: Vec::new(),
        last: Instant::now(),
        idle_for,
        janitor: false,
    });
    store.handles.push(session);
    store.last = Instant::now();
    store.idle_for = idle_for;
    // (a janitor asleep on an older, longer wait looks again)
    TICK.notify_all();
    if store.janitor {
        return;
    }
    store.janitor = true;
    drop(g);
    let spawned = std::thread::Builder::new()
        .name("lucidra-mpv-janitor".into())
        .spawn(janitor);
    if spawned.is_err()
        && let Some(s) = lock().as_mut()
    {
        // no thread to free them later: keep them, and try again at the next give
        s.janitor = false;
    }
}

fn janitor() {
    let mut g = lock();
    loop {
        let Some(store) = g.as_mut() else { return };
        let left = store.idle_for.saturating_sub(store.last.elapsed());
        if left.is_zero() {
            let freed = std::mem::take(&mut store.handles);
            store.janitor = false;
            drop(g);
            // (each on its own reaper: one stuck handle never holds the others)
            freed.into_iter().for_each(Session::discard);
            return;
        }
        g = TICK
            .wait_timeout(g, left)
            .unwrap_or_else(|e| e.into_inner())
            .0;
    }
}
