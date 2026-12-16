// SPDX-License-Identifier: GPL-3.0-or-later
//! OS media keys and now-playing glue (`docs/specs/media-keys.md`, AC-MK-1..6).
//!
//! Feeds `lucidra_platform::os_media` from the app's single current-media state (`State::current_item`)
//! and routes OS media-key events back to the existing player/video messages via a non-polling
//! channel subscription.

mod state;
mod update;

use iced::futures::channel::mpsc;
use iced::futures::{Stream, StreamExt};
use lucidra_platform::os_media::Event;

use crate::jobs::Slot;

pub use self::state::Controller;
pub use self::update::{media_key, to_app_message};

/// Messages belonging to the OS media integration.
#[derive(Debug, Clone)]
pub enum Msg {
    /// An OS media key or now-playing panel event arrived.
    Event(Event),
    /// Embedded cover bytes finished reading off the UI thread.
    Cover(String, Option<std::sync::Arc<[u8]>>),
}

/// Event receiver for the active `OsMedia` session (shared `jobs::Slot`, zero polling).
static EVENTS: Slot<Event> = Slot::new();

pub(super) fn install_receiver(generation: u64, rx: mpsc::UnboundedReceiver<Event>) {
    EVENTS.install(generation, rx);
}

pub(super) fn clear_receiver(generation: u64) {
    EVENTS.clear(generation);
}

pub(super) fn events(generation: &u64) -> impl Stream<Item = Msg> + use<> {
    EVENTS.stream(*generation).map(Msg::Event)
}
