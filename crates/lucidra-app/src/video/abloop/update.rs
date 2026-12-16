// SPDX-License-Identifier: GPL-3.0-or-later
//! Messages and engine updates for A-B loop and file loop (`docs/specs/ab-loop.md`).

use std::sync::Arc;

use lucidra_player::VideoEngine;

use super::AbLoop;

/// Actions handled by the A-B loop module.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    /// Key B or "A-B loop" menu row: set A → set B → clear.
    CycleAb,
    /// Click on the A-B chip: clear A and B.
    ClearAb,
    /// Toggle "Loop this video" (`loop-file`).
    ToggleLoop,
}

/// Applies `action` to `ab` and sends the corresponding mpv properties to `engine`.
///
/// While only A is set, mpv is not armed yet (setting `ab-loop-a` alone would make mpv loop EOF
/// back to A); mpv receives `ab-loop-a` + `ab-loop-b` once both points are set, and `None, None`
/// when an active loop is cleared.
///
/// Returns `Some(start)` when playback was on the end card (`ended`) and should replay from
/// `start` (e.g. `0.0` when loop-file turns on).
pub fn apply(
    ab: &mut AbLoop,
    action: Action,
    position: f64,
    duration: Option<f64>,
    playable: bool,
    ended: bool,
    engine: Option<&Arc<dyn VideoEngine>>,
) -> Option<f64> {
    match action {
        Action::CycleAb => {
            if !playable {
                return None;
            }
            let was_active = ab.active();
            if ab.press_ab(position, duration) {
                if let Some(e) = engine {
                    if ab.active() {
                        e.set_ab_loop(ab.a, ab.b);
                    } else if was_active {
                        e.set_ab_loop(None, None);
                    }
                }
                if !was_active && ab.active() && ended {
                    return ab.a;
                }
            }
            None
        }
        Action::ClearAb => {
            let was_active = ab.active();
            if ab.clear_ab()
                && was_active
                && let Some(e) = engine
            {
                e.set_ab_loop(None, None);
            }
            None
        }
        Action::ToggleLoop => {
            if !playable {
                return None;
            }
            let on = ab.toggle_loop();
            if let Some(e) = engine {
                e.set_loop_file(on);
            }
            (on && ended).then_some(0.0)
        }
    }
}

/// Clears A, B, and `loop-file` on state and (if anything was active) on `engine`.
pub fn reset(ab: &mut AbLoop, engine: Option<&Arc<dyn VideoEngine>>) {
    if ab.clear_all()
        && let Some(e) = engine
    {
        e.set_ab_loop(None, None);
        e.set_loop_file(false);
    }
}

#[cfg(test)]
#[path = "update_tests.rs"]
mod tests;
