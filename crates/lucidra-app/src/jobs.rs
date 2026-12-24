// SPDX-License-Identifier: GPL-3.0-or-later
//! Blocking work off iced's executor and static-slot channel bridges: shared helpers for the
//! viewer, the video Player, the music player, the library, OS media and the menus (ADR 0019).
use std::sync::Mutex;

use iced::futures::channel::{mpsc, oneshot};
use iced::futures::{Stream, StreamExt};

/// Runs `f` on a thread of its own, named `name`, once awaited, and resolves to its result (the
/// folder listing, the engine's start-up, the file manager: blocking work stays off iced's
/// executor threads). `None` when the thread could not start or died before answering.
pub async fn blocking<T: Send + 'static>(
    name: &'static str,
    f: impl FnOnce() -> T + Send + 'static,
) -> Option<T> {
    at_once(name, f).await
}

/// [`blocking`], the thread started now and not when it is awaited: at the app's start nothing is
/// awaited before the window is up, ~250 ms in which this work can already run.
pub fn at_once<T: Send + 'static>(
    name: &'static str,
    f: impl FnOnce() -> T + Send + 'static,
) -> impl Future<Output = Option<T>> + Send + 'static {
    let (to, from) = oneshot::channel();
    let started = std::thread::Builder::new()
        .name(name.into())
        .spawn(move || {
            let _ = to.send(f());
        });
    async move {
        started.ok()?;
        from.await.ok()
    }
}

/// A static way from any thread into the app's messages: whoever has something to say sends it, the one
/// subscription hears it. What is sent before the app listens is dropped.
pub struct Bus<T>(Mutex<Option<mpsc::UnboundedSender<T>>>);

impl<T> Bus<T> {
    pub const fn new() -> Self {
        Self(Mutex::new(None))
    }

    pub fn send(&self, t: T) {
        if let Some(to) = self.0.lock().unwrap_or_else(|e| e.into_inner()).as_ref() {
            let _ = to.unbounded_send(t);
        }
    }

    pub fn stream(&self) -> mpsc::UnboundedReceiver<T> {
        let (to, from) = mpsc::unbounded();
        *self.0.lock().unwrap_or_else(|e| e.into_inner()) = Some(to);
        from
    }
}

/// Generation-keyed static slot bridging a background worker's `mpsc::UnboundedReceiver<T>` into
/// an iced `Subscription::run_with(generation, ...)`. Keying by generation ensures an older
/// subscription or teardown can never take or clear a newer session's receiver.
pub struct Slot<T>(Mutex<Option<(u64, mpsc::UnboundedReceiver<T>)>>);

impl<T> Slot<T> {
    pub const fn new() -> Self {
        Self(Mutex::new(None))
    }

    pub fn install(&self, generation: u64, rx: mpsc::UnboundedReceiver<T>) {
        *self.0.lock().unwrap_or_else(|e| e.into_inner()) = Some((generation, rx));
    }

    pub fn clear(&self, generation: u64) {
        let mut slot = self.0.lock().unwrap_or_else(|e| e.into_inner());
        if slot.as_ref().is_some_and(|(g, _)| *g == generation) {
            *slot = None;
        }
    }

    pub fn take(&self, generation: u64) -> Option<mpsc::UnboundedReceiver<T>> {
        let mut slot = self.0.lock().unwrap_or_else(|e| e.into_inner());
        match slot.take() {
            Some((g, rx)) if g == generation => Some(rx),
            other => {
                *slot = other;
                None
            }
        }
    }

    pub fn stream(&self, generation: u64) -> impl Stream<Item = T> + use<T> {
        iced::futures::stream::iter(self.take(generation)).flatten()
    }
}

impl<T> Default for Bus<T> {
    fn default() -> Self {
        Self::new()
    }
}

impl<T> Default for Slot<T> {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Owner, 2026-12-24 (faster than VLC): the film's engine starts beside the window, not after it.
    #[test]
    fn work_at_once_runs_before_anyone_waits_for_it() {
        let (to, from) = std::sync::mpsc::channel();
        let job = at_once("test", move || to.send(7).is_ok());
        let wait = std::time::Duration::from_secs(10);
        assert_eq!(from.recv_timeout(wait), Ok(7), "never awaited yet");
        assert_eq!(iced::futures::executor::block_on(job), Some(true));
    }

    #[test]
    fn review_mk_12_slot_install_take_clear_respects_generation() {
        let slot: Slot<u32> = Slot::new();
        let (tx1, rx1) = mpsc::unbounded();
        slot.install(1, rx1);
        // Wrong generation neither clears nor takes.
        slot.clear(99);
        assert!(slot.take(99).is_none());
        // Matching generation takes the receiver once.
        let mut taken = slot.take(1).expect("receiver for gen 1");
        tx1.unbounded_send(42).unwrap();
        assert_eq!(taken.try_recv().ok(), Some(42));
        assert!(slot.take(1).is_none());

        // Clear removes matching generation.
        let (_tx2, rx2) = mpsc::unbounded();
        slot.install(2, rx2);
        slot.clear(2);
        assert!(slot.take(2).is_none());
    }
}
