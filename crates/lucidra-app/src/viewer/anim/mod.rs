// SPDX-License-Identifier: GPL-3.0-or-later
//! Animated image playback in the Viewer (`docs/specs/animated.md`).
pub mod state;
pub mod update;

pub use state::{AnimNote, AnimState, FrameEntry, MAX_RING_BYTES, MAX_RING_FRAMES};
pub use update::{AllocKind, AnimDone, Msg};
