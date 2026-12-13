// SPDX-License-Identifier: GPL-3.0-or-later
//! The engine's event channel.

use super::*;

/// The engine's events for the subscription of `generation` (the receiver the engine's
/// callback sends into; an empty stream when it was taken already).
pub(super) fn events(generation: &u64) -> impl Stream<Item = Event> + use<> {
    let mut slot = EVENTS.lock().unwrap_or_else(|e| e.into_inner());
    let rx = match slot.take() {
        Some((g, rx)) if g == *generation => Some(rx),
        other => {
            *slot = other;
            None
        }
    };
    iced::futures::stream::iter(rx).flatten()
}
