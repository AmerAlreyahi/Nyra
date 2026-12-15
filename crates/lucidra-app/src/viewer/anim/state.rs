// SPDX-License-Identifier: GPL-3.0-or-later
//! Pure animation playback state machine (`docs/specs/animated.md`, AC-AN-1..4).
//!
//! No I/O, no threads, no `Instant::now()` inside transitions: callers pass synthetic or wall
//! `Instant`s so every timing and loop criterion is tested deterministically without sleeps.
use std::collections::VecDeque;
use std::fmt;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use iced::widget::image::Handle;
use iced_runtime::image::Allocation;
use lucidra_media::image::Ticket;
use lucidra_media::image::anim::{AnimDecoder, AnimInfo, LoopCount};
use lucidra_media::image::decode::SharedSource;

/// Worker-owned streaming decoder handle. The UI thread never locks it; it only clones the `Arc`
/// to hand to pool jobs and drops it on `stop()`.
#[derive(Clone, Default)]
pub struct DecoderCell(pub Arc<Mutex<Option<AnimDecoder>>>);

impl fmt::Debug for DecoderCell {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("DecoderCell(..)")
    }
}

/// Maximum decoded frames held in memory at once (current + decoded-ahead ring, AC-AN-3).
pub const MAX_RING_FRAMES: usize = 8;
/// Maximum decoded pixel bytes held in memory at once (64 MiB, AC-AN-3).
pub const MAX_RING_BYTES: usize = 64 << 20;

/// Quiet status note shown when an animation fails mid-way (AC-AN-4).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AnimNote {
    /// A frame failed to decode mid-way; holding the last good frame.
    FrameError,
}

/// One decoded animation frame ready for display (pre-uploaded on the GPU via `alloc`).
#[derive(Debug, Clone)]
pub struct FrameEntry {
    pub index: usize,
    pub handle: Handle,
    pub width: u32,
    pub height: u32,
    pub delay: Duration,
    pub flipped: bool,
    pub alloc: Option<Allocation>,
}

impl FrameEntry {
    pub fn bytes(&self) -> usize {
        self.width as usize * self.height as usize * 4
    }
}

/// Playback state for the Viewer's current animated image.
/// Inactive (`active == false`) for still images: zero animation machinery runs.
#[derive(Debug, Default)]
pub struct AnimState {
    pub active: bool,
    pub path: Option<PathBuf>,
    pub generation: u64,
    pub info: Option<AnimInfo>,
    /// Screen-scaled frame dimensions stored in the ring (review item 3).
    pub frame_size: (u32, u32),
    pub current: Option<FrameEntry>,
    /// Recently shown frames kept behind `current` for instant `,` back-step within the same
    /// 64 MiB / 8-frame budget (review item 9).
    pub history: VecDeque<FrameEntry>,
    pub ring: VecDeque<FrameEntry>,
    pub paused: bool,
    /// Window is minimised / hidden: no wake-ups until restored (review item 6).
    pub hidden: bool,
    /// Reached loop limit, truncated end, or mid-way error (holding last good frame).
    pub finished: bool,
    pub note: Option<AnimNote>,
    pub next_due: Option<Instant>,
    /// Monotonic key for `motion::once(key, wait)` — one wake-up per frame (review item 5).
    pub timer_gen: u64,
    /// Duration passed to `motion::once` for the currently armed deadline.
    pub armed_wait: Option<Duration>,
    pub known_total: Option<usize>,
    pub loops_done: u32,
    /// Stream reached terminal end (finite loop exhausted, truncated, or mid-way error).
    pub stream_ended: bool,
    pub ticket: Option<Ticket>,
    /// True while a decode-ahead batch is in flight on the pool.
    pub decoding: bool,
    /// Slots reserved for frames currently being decoded by the active pool batch (review item 2).
    pub in_flight_decode: usize,
    /// Slots reserved for decoded frames currently uploading via `image::allocate` (round-5 item 2).
    pub in_flight_alloc: usize,
    /// Target frame index of an in-flight paused `,`/`.` seek (accumulated on repeated presses
    /// and preserved across viewport resize, round-4 item 6).
    pub pending_seek: Option<usize>,
    /// Desired horizontal flip state for frames popped from `ring` (round-6 item 4: never flash
    /// an un-mirrored frame while `AllocKind::Mirror` is in flight).
    pub want_flip: bool,
    /// Shared streaming decoder held for decode-ahead jobs on the pool (never locked on UI thread).
    pub decoder: DecoderCell,
    /// Shared bytes + decode-budget reservation reused from `open_with` (review item 15).
    pub source: Option<SharedSource>,
    /// High-water mark of pixel bytes held in `current` + `ring` (measured in perf tests).
    pub peak_bytes: usize,
}

impl AnimState {
    /// Starts tracking an animated image from frame 0.
    pub fn start(&mut self, path: PathBuf, generation: u64, info: AnimInfo, _now: Instant) {
        self.stop();
        self.active = true;
        self.path = Some(path);
        self.generation = generation;
        self.info = Some(info);
        self.frame_size = (info.width, info.height);
        self.known_total = info.frame_count;
        self.decoder = DecoderCell::default();
    }

    /// Stops playback, cancels any in-flight decode ticket, and releases all buffered frames.
    pub fn stop(&mut self) {
        if let Some(t) = self.ticket.take() {
            t.cancel();
        }
        self.active = false;
        self.path = None;
        self.generation = 0;
        self.info = None;
        self.frame_size = (0, 0);
        self.current = None;
        self.history.clear();
        self.ring.clear();
        self.paused = false;
        self.finished = false;
        self.note = None;
        self.next_due = None;
        self.armed_wait = None;
        self.known_total = None;
        self.loops_done = 0;
        self.stream_ended = false;
        self.decoding = false;
        self.in_flight_decode = 0;
        self.in_flight_alloc = 0;
        self.pending_seek = None;
        self.want_flip = false;
        self.decoder = DecoderCell::default();
        self.source = None;
        self.peak_bytes = 0;
    }

    /// Exact one-shot timer `(key, wait)` for `motion::once` while playing (review item 5).
    /// `None` when paused, finished, inactive, or waiting for the first frame.
    pub fn timer(&self) -> Option<(u64, Duration)> {
        if !self.is_playing() || self.timer_gen == 0 {
            return None;
        }
        self.armed_wait.map(|w| (self.timer_gen, w))
    }

    fn arm(&mut self, now: Instant, due: Instant) {
        self.next_due = Some(due);
        self.armed_wait = Some(due.saturating_duration_since(now));
        self.timer_gen = self.timer_gen.wrapping_add(1).max(1);
    }

    fn disarm(&mut self) {
        self.next_due = None;
        self.armed_wait = None;
    }

    /// True only when an animation is actively advancing frames on a visible window.
    pub fn is_playing(&self) -> bool {
        self.active && !self.paused && !self.finished && !self.hidden
    }

    /// True while Space should toggle pause/resume rather than stepping to the next photo
    /// (review item 8: finished animations behave like stills on Space).
    pub fn can_toggle_pause(&self) -> bool {
        self.active && !self.finished
    }

    /// Updates window visibility (review item 6): hiding stops wake-ups; restoring resumes.
    pub fn set_hidden(&mut self, hidden: bool, now: Instant) {
        if self.hidden == hidden {
            return;
        }
        self.hidden = hidden;
        if hidden {
            self.disarm();
        } else if self.is_playing()
            && let Some(cur) = &self.current
        {
            let delay = cur.delay;
            self.arm(now, now + delay);
        }
    }

    /// Current frame's texture handle when active and matching `current` (review item 1).
    pub fn current_handle_for(&self, current: Option<&PathBuf>) -> Option<&Handle> {
        (self.active && self.path.as_ref() == current)
            .then(|| self.current.as_ref().map(|f| &f.handle))
            .flatten()
    }

    /// Current pixel bytes held across `history`, `current` and `ring`.
    pub fn in_memory_bytes(&self) -> usize {
        self.history.iter().map(FrameEntry::bytes).sum::<usize>()
            + self.current.as_ref().map_or(0, FrameEntry::bytes)
            + self.ring.iter().map(FrameEntry::bytes).sum::<usize>()
    }

    /// Number of frames currently held (`history` + `current` + `ring`).
    pub fn in_memory_frames(&self) -> usize {
        self.history.len() + usize::from(self.current.is_some()) + self.ring.len()
    }

    /// Maximum recent frames kept behind `current` for instant `,` back-step (at most 3 and never
    /// starving forward decode-ahead).
    pub(crate) fn max_history(&self) -> usize {
        let cap = self.max_frames();
        if cap <= 2 { 0 } else { (cap / 3).min(3) }
    }

    fn record_history(&mut self, prev: FrameEntry) {
        let cap = self.max_history();
        if cap == 0 {
            return;
        }
        while self.history.len() >= cap {
            self.history.pop_front();
        }
        self.history.push_back(prev);
    }

    /// Maximum total frames allowed in memory for this animation's screen-scaled frame size
    /// (AC-AN-3, review item 3). Returns `0` if even one frame exceeds `MAX_RING_BYTES`.
    pub fn max_frames(&self) -> usize {
        let (w, h) = self.frame_size;
        let frame_bytes = (w as usize).saturating_mul(h as usize).saturating_mul(4);
        if frame_bytes == 0 || frame_bytes > MAX_RING_BYTES {
            return 0;
        }
        (MAX_RING_BYTES / frame_bytes).min(MAX_RING_FRAMES)
    }

    /// How many additional frames can be decoded ahead into the ring right now, accounting for
    /// frames already in memory plus those in flight to decode or GPU upload (review item 2).
    pub fn ring_room(&self) -> usize {
        if !self.active || self.stream_ended {
            return 0;
        }
        let occupied = self
            .in_memory_frames()
            .saturating_add(self.in_flight_decode)
            .saturating_add(self.in_flight_alloc);
        self.max_frames().saturating_sub(occupied)
    }

    /// Trims `history` (oldest first) and then `ring` (from the back, preserving immediate next
    /// frames) until `in_memory_frames() <= max_frames()` and `in_memory_bytes() <= MAX_RING_BYTES`
    /// (round-4 item 3b).
    pub fn shrink_to_budget(&mut self) {
        let cap = self.max_frames();
        while (self.in_memory_frames() > cap || self.in_memory_bytes() > MAX_RING_BYTES)
            && self.history.pop_front().is_some()
        {}
        while (self.in_memory_frames() > cap || self.in_memory_bytes() > MAX_RING_BYTES)
            && self.ring.pop_back().is_some()
        {}
    }

    /// Pushes a newly decoded (and GPU-allocated) frame into `current` (if empty) or `ring`.
    /// Callers reserve slots via [`Self::ring_room`] before decoding so frames are never dropped.
    pub fn push_frame(&mut self, frame: FrameEntry, now: Instant) {
        if !self.active {
            return;
        }
        if self.current.is_none() {
            let delay = frame.delay;
            self.current = Some(frame);
            if self.is_playing() {
                self.arm(now, now + delay);
            }
        } else {
            self.ring.push_back(frame);
            if self.is_playing() && self.armed_wait.is_none() {
                let due = self.next_due.unwrap_or(now);
                self.arm(now, due);
            }
        }
        self.peak_bytes = self.peak_bytes.max(self.in_memory_bytes());
    }

    /// Replaces the displayed frame immediately (used for `,` / `.` seek while paused or flip).
    pub fn set_current(&mut self, frame: FrameEntry) {
        if !self.active {
            return;
        }
        self.current = Some(frame);
        self.peak_bytes = self.peak_bytes.max(self.in_memory_bytes());
    }

    /// Toggles pause / resume (Space, AC-AN-2).
    pub fn toggle_pause(&mut self, now: Instant) {
        if !self.active {
            return;
        }
        if self.paused {
            self.paused = false;
            if !self.finished
                && let Some(cur) = &self.current
            {
                let delay = cur.delay;
                self.arm(now, now + delay);
            }
        } else {
            self.paused = true;
            self.disarm();
        }
    }

    /// Advances playback at synthetic/wall timestamp `now`.
    /// Returns `true` if a new frame became current.
    pub fn tick(&mut self, now: Instant) -> bool {
        if !self.is_playing() {
            return false;
        }
        let Some(due) = self.next_due else {
            if let Some(cur) = &self.current {
                let delay = cur.delay;
                self.arm(now, now + delay);
            }
            return false;
        };
        if now < due {
            return false;
        }
        if self
            .ring
            .front()
            .is_some_and(|f| f.flipped != self.want_flip)
        {
            // Waiting on in-memory mirror swap (`AllocKind::Mirror`, round-6 item 4): never flash
            // an un-mirrored frame from the ring. Keep `next_due` intact so playback resumes
            // immediately once the mirrored frame lands.
            self.armed_wait = None;
            return false;
        }
        let Some(next) = self.ring.pop_front() else {
            if self.stream_ended {
                self.finished = true;
                self.disarm();
            } else {
                // Waiting on decode-ahead: stop waking until `push_frame` delivers a frame.
                self.armed_wait = None;
            }
            return false;
        };
        let wrapped = self.current.as_ref().is_some_and(|c| next.index <= c.index);
        if wrapped {
            self.loops_done = self.loops_done.saturating_add(1);
            if let Some(info) = self.info
                && let LoopCount::Finite(max) = info.loop_count
                && self.loops_done >= max
            {
                self.finished = true;
                self.stream_ended = true;
                self.disarm();
                self.ring.clear();
                return false;
            }
        }
        let delay = next.delay;
        if let Some(prev) = self.current.replace(next) {
            self.record_history(prev);
        }
        // Review item 4: schedule from planned `due + delay` to avoid cumulative drift on late
        // ticks; if a long stall pushed `due + delay` into the past, catch up without bursting.
        let planned = due + delay;
        self.arm(now, if planned > now { planned } else { now + delay });
        self.peak_bytes = self.peak_bytes.max(self.in_memory_bytes());
        true
    }

    /// Steps one frame forward while paused using the ring if available (`.`, AC-AN-2).
    /// Returns `true` if stepped from the ring, `false` if a decode seek is needed.
    pub fn step_forward_cached(&mut self) -> bool {
        if !self.active || !self.paused {
            return false;
        }
        if let Some(next) = self.ring.pop_front() {
            if let Some(prev) = self.current.replace(next) {
                self.record_history(prev);
            }
            self.peak_bytes = self.peak_bytes.max(self.in_memory_bytes());
            return true;
        }
        false
    }

    /// Steps one frame backward while paused using recent `history` if available (`,`, review item 9).
    /// Returns `true` if stepped without rewinding the decoder.
    pub fn step_backward_cached(&mut self) -> bool {
        if !self.active || !self.paused {
            return false;
        }
        if let Some(prev) = self.history.pop_back() {
            if let Some(cur) = self.current.replace(prev) {
                self.ring.push_front(cur);
            }
            self.peak_bytes = self.peak_bytes.max(self.in_memory_bytes());
            return true;
        }
        false
    }

    /// Records the discovered total frame count after completing a pass.
    pub fn set_total(&mut self, total: usize) {
        if total > 0 {
            self.known_total = Some(total);
        }
    }

    /// Marks the stream as cleanly ended (finite loop finished) or truncated (AC-AN-4).
    pub fn mark_truncated(&mut self) {
        self.stream_ended = true;
        self.decoding = false;
        if self.ring.is_empty() {
            self.finished = true;
            self.disarm();
        }
    }

    /// Marks a mid-way decode error: hold last good frame + quiet note (AC-AN-4).
    pub fn mark_frame_error(&mut self) {
        self.stream_ended = true;
        self.decoding = false;
        self.note = Some(AnimNote::FrameError);
        if self.ring.is_empty() {
            self.finished = true;
            self.disarm();
        }
    }

    /// Frame chip data when paused: 1-based current frame and optional total (`"12 / 48"`).
    pub fn frame_chip(&self) -> Option<(usize, Option<usize>)> {
        if !self.active || !self.paused {
            return None;
        }
        let cur = self.current.as_ref()?;
        Some((cur.index + 1, self.known_total))
    }

    /// Formatted frame chip label (`"12 / 48"` or `"12"` when total is not yet known).
    pub fn frame_chip_label(&self) -> Option<String> {
        let (cur, total) = self.frame_chip()?;
        Some(match total {
            Some(t) => format!("{cur} / {t}"),
            None => format!("{cur}"),
        })
    }
}

#[cfg(test)]
#[path = "state_tests.rs"]
mod tests;
