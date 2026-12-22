// SPDX-License-Identifier: GPL-3.0-or-later
//! The engine's event channel.

use super::*;

/// The engine's events for the subscription of `generation` (the receiver the engine's
/// callback sends into; an empty stream when it was taken already).
pub(super) fn events(generation: &u64) -> impl Stream<Item = Event> + use<> {
    EVENTS.stream(*generation)
}
