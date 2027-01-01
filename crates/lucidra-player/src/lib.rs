// SPDX-License-Identifier: GPL-3.0-or-later
//! lucidra-player: playback (ADR 0010, ADR 0012). The [`PlaybackEngine`] contract (audio), the
//! [`VideoEngine`] contract (video), the libmpv engines ([`mpv::Mpv`], [`mpv::video::VideoMpv`],
//! one library loaded at run time), the play [`queue`] (a pure state machine) and track [`tags`]
//! (lofty). No toolkit here (PLAN.md §3 dependency rule).
pub mod disc;
pub mod engine;
pub mod mpv;
pub mod queue;
pub mod tags;
pub mod video;
pub mod video_view;

pub use engine::{AudioOptions, Event, PlaybackEngine, ReplayGain};
pub use queue::{Advance, Queue, Repeat};
pub use video::{
    FindFile, Frame, Frames, Pieces, Track, TrackKind, VideoEngine, VideoEvent, VideoOptions,
};
pub use video_view::{VideoSize, View};

/// Gives the memory the allocator keeps after a video engine is freed back to the system
/// (glibc keeps freed pages of the many threads' arenas mpv and FFmpeg used; docs/perf.md
/// "Memory after close"). A no-op elsewhere.
// ponytail: glibc only; on Windows and macOS the freed heap stays. Film thumbnails no longer need it
// (their libmpv lives in a helper process that exits when idle, ADR 0018); the video Player still
// does. Upgrade: `HeapCompact` / `malloc_zone_pressure_relief` if the Player's idle memory shows it.
pub fn trim_heap() {
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    // SAFETY: malloc_trim has no preconditions; it only returns free memory.
    unsafe {
        libc::malloc_trim(0);
    }
}

/// glibc's malloc arenas for the whole process (call once from `main`, before any thread):
/// glibc makes up to 8 per core, one per thread that allocates at once, and mpv's and FFmpeg's
/// many threads each leave one holding freed pages after a video closes. Four keep that
/// retention flat (docs/perf.md "Memory after close": 50 open / close cycles, 273 → 80 MB) with
/// no measured cost (4K HEVC decode CPU and a 24 MP photo decode unchanged). A no-op elsewhere.
pub fn limit_heap_arenas() {
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    // SAFETY: called from `main` before other threads exist; mallopt only sets a tunable.
    unsafe {
        libc::mallopt(libc::M_ARENA_MAX, 4);
    }
}
