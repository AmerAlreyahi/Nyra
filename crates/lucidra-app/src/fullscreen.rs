// SPDX-License-Identifier: GPL-3.0-or-later
//! The one place the window goes to or leaves full screen (the Player's and the Viewer's).
use iced::{Task, window};

/// Full screen on or off for `window` (the oldest one while its id is not known yet).
pub fn set<M: Send + 'static>(window: Option<window::Id>, on: bool) -> Task<M> {
    let mode = match on {
        true => window::Mode::Fullscreen,
        false => window::Mode::Windowed,
    };
    match window {
        Some(id) => window::set_mode(id, mode),
        None => window::oldest().and_then(move |id| window::set_mode(id, mode)),
    }
}
