// SPDX-License-Identifier: GPL-3.0-or-later
//! The OS battery saver, told to us and never polled (ADR 0025, spec `saver-mode.md`
//! AC-SAVER-2). One question: is the OS saver on (Windows battery / Energy saver, Linux
//! power-profiles-daemon's `power-saver`, macOS Low Power Mode)?
//!
//! - [`watch`] reports the current value once and then every change, from the OS's own event:
//!   Windows a power-setting notification (a threadpool callback, no thread of ours), macOS a
//!   notification-centre observer, Linux one parked thread (`nyra-power`) blocked in the bus
//!   read. No timer, no sleep, no retry anywhere in this folder (a guard test scans for them).
//! - [`now`] is the same value as a cheap local call (Windows, macOS) for the first frame; where
//!   a read is not local (Linux) it is `None` and the first [`watch`] report corrects it.
//!
//! The rule that turns this and the user's choice into Saver mode is `lucidra-app`'s `saver.rs`.

use std::sync::Mutex;

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
mod none;
#[cfg(windows)]
mod windows;

#[cfg(target_os = "linux")]
use linux as os;
#[cfg(target_os = "macos")]
use macos as os;
#[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
use none as os;
#[cfg(windows)]
use windows as os;

/// Keeps the OS registration alive; dropping it unregisters (Windows, macOS). On Linux the one
/// parked thread ends with the process (ADR 0025).
pub struct Watcher(#[allow(dead_code)] os::Registration);

/// Reports the OS saver now and on every change: `on_change(true)` while it is on. The first
/// report may come from another thread, a moment after this returns. `None`: the OS gave no way
/// to be told (registration refused, no bus); the saver then counts as unknown and nothing
/// retries.
pub fn watch(on_change: impl Fn(bool) + Send + Sync + 'static) -> Option<Watcher> {
    os::register(Report::new(on_change)).map(Watcher)
}

/// The OS saver right now where that is a local call (Windows, macOS); `None` where it is not.
pub fn now() -> Option<bool> {
    os::now()
}

/// Whether this machine runs on a system battery (a laptop): `None` where it cannot be told.
pub fn has_battery() -> Option<bool> {
    os::has_battery()
}

/// Hands a value to the caller's callback only when it is new, so a burst of identical OS
/// notifications is one change (and an idle machine makes no calls at all).
pub(crate) struct Report {
    last: Mutex<Option<bool>>,
    on_change: Box<dyn Fn(bool) + Send + Sync>,
}

impl Report {
    pub(crate) fn new(on_change: impl Fn(bool) + Send + Sync + 'static) -> Report {
        Report {
            last: Mutex::new(None),
            on_change: Box::new(on_change),
        }
    }

    pub(crate) fn push(&self, saver: bool) {
        {
            let mut last = self.last.lock().unwrap_or_else(|e| e.into_inner());
            if *last == Some(saver) {
                return;
            }
            *last = Some(saver);
        }
        (self.on_change)(saver);
    }
}

#[cfg(test)]
#[path = "report_tests.rs"]
mod tests;
