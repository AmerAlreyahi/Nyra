// SPDX-License-Identifier: GPL-3.0-or-later
//! Saver mode's one flag (ADR 0025, docs/specs/saver-mode.md): [`active`] is what every
//! subsystem reads; nothing else looks at the setting or at the OS.
//!
//! - [`decide`] is the rule: On / Off are the user's word, Auto follows the OS saver.
//! - [`State::refresh_saver`] publishes the decision and, when it changed, tells what it turns
//!   off: glass and looping animations through `State::apply`, indexing through the library's
//!   hold ([`lucidra_library::Cmd::Hold`]).
//! - [`os_events`] is the OS saver as a stream of messages: a channel the OS's own notification
//!   feeds (`lucidra_platform::power`), so nothing polls.
//!
//! A process-wide atomic, not a field of `State`: worker threads read it without a message round
//! trip.
// ponytail: Relaxed ordering; a worker may act on a value one change old, which only delays a
// pause by one item.
use iced::futures::channel::mpsc;
use iced::futures::{Stream, StreamExt};
use lucidra_core::settings::SaverMode;
use lucidra_library::{Cmd, gate};

use crate::app::State;

#[cfg(not(test))]
mod flag {
    use std::sync::atomic::{AtomicBool, Ordering};

    static ACTIVE: AtomicBool = AtomicBool::new(false);

    pub fn get() -> bool {
        ACTIVE.load(Ordering::Relaxed)
    }

    /// Publishes `now`; whether it differs from before.
    pub fn set(now: bool) -> bool {
        ACTIVE.swap(now, Ordering::Relaxed) != now
    }
}

// (the app's own unit tests run in parallel and each builds states: a flag per test thread keeps
// them apart, as the kit does for reduced motion; the integration tests use the real one)
#[cfg(test)]
mod flag {
    thread_local! {
        static ACTIVE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    }

    pub fn get() -> bool {
        ACTIVE.get()
    }

    pub fn set(now: bool) -> bool {
        ACTIVE.replace(now) != now
    }
}

/// Saver mode is on now: glass is flat, loops are still, indexing is held.
pub fn active() -> bool {
    flag::get()
}

/// The rule (AC-SAVER-1): On is on, Off is off, Auto is on only while the OS saver is known on.
pub fn decide(mode: SaverMode, os: Option<bool>) -> bool {
    match mode {
        SaverMode::On => true,
        SaverMode::Off => false,
        SaverMode::Auto => os == Some(true),
    }
}

/// The library hold that goes with the flag now (the library starts with it, so a scan it begins
/// by itself waits at once when Saver is already on).
pub fn hold_bits() -> u8 {
    if active() { gate::SAVER } else { 0 }
}

type Callback = Box<dyn Fn(bool) + Send + Sync>;

/// The OS saver, as it changes: the first value, then every change. The registration lives as
/// long as the stream. No way to be told: the stream ends and the OS saver stays unknown.
pub fn os_events() -> impl Stream<Item = bool> {
    events_with(lucidra_platform::power::watch)
}

/// [`os_events`] over any `watch` (the seam the tests use).
fn events_with<W: Send + 'static>(
    watch: impl FnOnce(Callback) -> Option<W>,
) -> impl Stream<Item = bool> {
    let (to, from) = mpsc::unbounded();
    let watcher = watch(Box::new(move |on| {
        let _ = to.unbounded_send(on);
    }));
    // (the closure owns the registration: it is dropped with the stream)
    from.map(move |on| {
        let _ = &watcher;
        on
    })
}

impl State {
    /// The OS saver told us its value (`power::now` at start, then `Message::OsSaver`).
    pub(crate) fn os_saver(&mut self, on: bool) {
        self.os_saver = Some(on);
        self.refresh_saver();
    }

    /// Settings › General › Saver mode: the user's word (Auto, On, Off); the flag follows at once.
    pub(crate) fn set_saver_mode(&mut self, mode: SaverMode) {
        self.settings.general.saver = mode;
        self.refresh_saver();
    }

    /// The mode the Settings row shows.
    pub(crate) fn saver_mode(&self) -> SaverMode {
        self.settings.general.saver
    }

    /// Decides again from the setting and the OS, and when `active()` changed puts it to work:
    /// `apply` (glass, loops) and the library's hold. Called at start, on an OS change, and by the
    /// control that changes `general.saver` (SET2's Battery row).
    pub fn refresh_saver(&mut self) {
        let now = decide(self.settings.general.saver, self.os_saver);
        if flag::set(now) {
            // (the Activity card and the pill say "Paused to save battery" for a running scan)
            self.activity.set_saver(now);
            self.apply();
            self.library.send(Cmd::Hold(hold_bits()));
        }
    }
}

#[cfg(test)]
#[path = "saver_tests.rs"]
mod tests;
