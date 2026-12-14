// SPDX-License-Identifier: GPL-3.0-or-later
//! OS media keys and now-playing glue (`docs/specs/media-keys.md`, AC-MK-1..6).
//!
//! Feeds `lucidra_platform::os_media` from the app's single current-media state (`State::current_item`)
//! and routes OS media-key events back to the existing player/video messages via a non-polling
//! channel subscription.

mod state;
mod update;

use std::sync::Mutex;

use iced::futures::channel::mpsc;
use iced::futures::{Stream, StreamExt};
use lucidra_platform::os_media::Event;

pub use self::state::Controller;
pub use self::update::to_app_message;

/// Messages belonging to the OS media integration.
#[derive(Debug, Clone)]
pub enum Msg {
    /// An OS media key or now-playing panel event arrived.
    Event(Event),
    /// Embedded cover bytes finished reading off the UI thread.
    Cover(String, Option<std::sync::Arc<[u8]>>),
}

/// Event receiver for the active `OsMedia` session (same channel-subscription pattern as `video`
/// and `player`: zero polling, wakes only when an OS media key arrives).
static EVENTS: Mutex<Option<(u64, mpsc::UnboundedReceiver<Event>)>> = Mutex::new(None);

pub(super) fn install_receiver(generation: u64, rx: mpsc::UnboundedReceiver<Event>) {
    *EVENTS.lock().unwrap_or_else(|e| e.into_inner()) = Some((generation, rx));
}

pub(super) fn clear_receiver(generation: u64) {
    let mut slot = EVENTS.lock().unwrap_or_else(|e| e.into_inner());
    if slot.as_ref().is_some_and(|(g, _)| *g == generation) {
        *slot = None;
    }
}

pub(super) fn events(generation: &u64) -> impl Stream<Item = Msg> + use<> {
    let mut slot = EVENTS.lock().unwrap_or_else(|e| e.into_inner());
    let rx = match slot.take() {
        Some((g, rx)) if g == *generation => Some(rx),
        other => {
            *slot = other;
            None
        }
    };
    iced::futures::stream::iter(rx).flatten().map(Msg::Event)
}
