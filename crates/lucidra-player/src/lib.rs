// SPDX-License-Identifier: GPL-3.0-or-later
//! lucidra-player: playback (ADR 0010, ADR 0012). The [`PlaybackEngine`] contract (audio), the
//! [`VideoEngine`] contract (video), the libmpv engines ([`mpv::Mpv`], [`mpv::video::VideoMpv`],
//! one library loaded at run time), the play [`queue`] (a pure state machine) and track [`tags`]
//! (lofty). No toolkit here (PLAN.md §3 dependency rule).
pub mod engine;
pub mod mpv;
pub mod queue;
pub mod tags;
pub mod video;

pub use engine::{AudioOptions, Event, PlaybackEngine, ReplayGain};
pub use queue::{Advance, Queue, Repeat};
pub use video::{Frame, Frames, Track, TrackKind, VideoEngine, VideoEvent, VideoOptions};
