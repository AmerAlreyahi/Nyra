// SPDX-License-Identifier: GPL-3.0-or-later
//! AC-SAVER-8 `ac_saver_8_watch_smoke`: registering and dropping a watcher works on every CI
//! runner, with or without a battery or a bus: no panic, no deadlock, and on Windows and macOS
//! the registration leaves nothing behind (the drop returns).
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use lucidra_platform::power;

#[test]
fn ac_saver_8_watch_smoke() {
    let calls = Arc::new(AtomicUsize::new(0));
    let c = calls.clone();
    {
        let _watcher = power::watch(move |_| {
            c.fetch_add(1, Ordering::Relaxed);
        });
        // (the first report may come a moment later on another thread)
        std::thread::sleep(Duration::from_millis(300));
        let first = calls.load(Ordering::Relaxed);
        assert!(
            first <= 1,
            "one report at most while nothing changes: {first}"
        );
    } // (the watcher is dropped here: the registration goes, nothing hangs)
    let _ = power::now();
}
