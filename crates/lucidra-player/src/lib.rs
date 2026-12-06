// SPDX-License-Identifier: GPL-3.0-or-later
//! lucidra-player: playback (ADR 0010). The [`PlaybackEngine`] contract, the libmpv engine
//! ([`mpv::Mpv`], loaded at run time), the play [`queue`] (a pure state machine) and track
//! [`tags`] (lofty). No toolkit here (PLAN.md §3 dependency rule).
pub mod engine;
pub mod mpv;
pub mod queue;
pub mod tags;

pub use engine::{AudioOptions, Event, PlaybackEngine, ReplayGain};
pub use queue::{Advance, Queue, Repeat};
