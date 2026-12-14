// SPDX-License-Identifier: GPL-3.0-or-later
//! Viewer animation update and decode-ahead wiring (`docs/specs/animated.md`, AC-AN-1..5).
//!
//! All frame decoding runs on the Viewer's existing decode pool (`Viewer::pool()`), streaming
//! into the bounded ring (`AnimState`) and uploading through `iced_runtime::image::allocate`.
//! Nothing decodes or blocks on the UI thread.
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use iced::Task;
use iced::widget::image::Handle;
use iced_runtime::image::allocate;
use lucidra_media::image::anim::{AnimDecoder, AnimInfo, FrameStep, screen_frame_size};
use lucidra_media::image::decode::SharedSource;
use lucidra_media::image::{self as media, Rgba};

use super::state::{AnimNote, FrameEntry};
use crate::viewer::{Done, Msg as ViewerMsg, Viewer};

/// Messages handled by the Viewer's animation controller.
#[derive(Debug, Clone)]
pub enum Msg {
    TogglePause,
    /// Step one frame backward (`-1`, `,`) or forward (`+1`, `.`) while paused (AC-AN-2).
    StepFrame(isize),
    /// One-shot frame deadline fired from `motion::once(key, wait)` (review item 5).
    Timer(u64, Instant),
    /// A decoded animation frame finished GPU upload.
    Allocated {
        path: PathBuf,
        generation: u64,
        frame: FrameEntry,
        seek: bool,
    },
}

/// Pool results for animated playback (sent over the Viewer's existing `Done` channel).
#[derive(Debug, Clone)]
pub enum AnimDone {
    Frame {
        path: PathBuf,
        generation: u64,
        frame: FrameEntry,
    },
    /// A whole decode-ahead batch in one message (replaces N `Frame` + 1 `BatchDone` messages,
    /// round-2 review item 5).
    Frames {
        path: PathBuf,
        generation: u64,
        frames: Vec<FrameEntry>,
    },
    SeekFrame {
        path: PathBuf,
        generation: u64,
        frame: FrameEntry,
    },
    PassDone {
        path: PathBuf,
        generation: u64,
        total: usize,
    },
    Truncated {
        path: PathBuf,
        generation: u64,
    },
    FrameError {
        path: PathBuf,
        generation: u64,
    },
    BatchDone {
        path: PathBuf,
        generation: u64,
    },
}

fn frame_entry(index: usize, mut px: Rgba, delay: Duration, flip: bool) -> FrameEntry {
    if flip {
        media::orient::mirror(&mut px.pixels, px.width);
    }
    // ponytail: iced 0.14's `Handle::from_rgba` assigns a fresh handle id per frame and does not
    // expose in-place GPU texture updates without a custom wgpu shader; dropping replaced
    // `FrameEntry`s frees their `Allocation` immediately so at most `max_frames()` textures live
    // on the GPU. Upgrade to a reusable wgpu texture when iced exposes mutable image handles.
    FrameEntry {
        index,
        handle: Handle::from_rgba(px.width, px.height, px.pixels),
        width: px.width,
        height: px.height,
        delay,
        flipped: flip,
        alloc: None,
    }
}

impl Viewer {
    /// Updates window visibility (minimised/restored, review item 6): hidden stops wake-ups,
    /// restoring resumes playback and decode-ahead.
    pub fn set_hidden(&mut self, hidden: bool) {
        let now = self.now();
        self.anim.set_hidden(hidden, now);
        if !hidden && self.anim.is_playing() {
            self.anim_decode_ahead();
        }
    }

    /// True only while an animation is actively playing on screen (AC-AN-3).
    pub fn animating(&self) -> bool {
        self.shown && !self.slideshow.active && self.anim.is_playing()
    }

    /// Exact one-shot timer `(key, wait)` for `motion::once` while an animation plays on screen
    /// (review item 5: 1 wake-up per frame instead of 62.5 Hz polling).
    pub fn anim_timer(&self) -> Option<(u64, Duration)> {
        self.animating().then(|| self.anim.timer()).flatten()
    }

    /// Starts animated playback of `path` from frame 0 if it is the current photo and no slideshow
    /// is active (AC-AN-1, AC-AN-5). Reuses `source` bytes + budget reservation when available.
    pub(crate) fn anim_start(
        &mut self,
        path: PathBuf,
        info: AnimInfo,
        source: Option<SharedSource>,
    ) {
        if !self.shown || self.slideshow.active || self.current() != Some(&path) {
            return;
        }
        let room = self.room();
        let frame_size = screen_frame_size(info.width, info.height, room);
        let frame_bytes = (frame_size.0 as usize)
            .saturating_mul(frame_size.1 as usize)
            .saturating_mul(4);
        // Review item 3 & round-2 item 4: at least 2 screen-sized frames must fit in 64 MiB
        // (current + 1 ahead); otherwise leave the first frame shown as a still instead of
        // freezing on frame 0 or exceeding budget.
        if frame_bytes == 0 || super::MAX_RING_BYTES / frame_bytes < 2 {
            return;
        }
        self.next_generation += 1;
        let generation = self.next_generation;
        let now = self.now();
        self.anim.start(path, generation, info, now);
        self.anim.frame_size = frame_size;
        self.anim.source = source;
        self.anim_decode_ahead();
    }

    /// Synchronises animation state after changing the current photo (`go`, `open`, `close`, etc.):
    /// stops the old photo's animation immediately (cancelling its decode ticket), and if the new
    /// current photo is a known animated image, restarts it from frame 0 (AC-AN-2).
    pub(crate) fn anim_sync_current(&mut self) {
        self.anim.stop();
        if !self.shown || self.slideshow.active {
            return;
        }
        let Some(path) = self.current().cloned() else {
            return;
        };
        let info = self.images.peek(&path).and_then(|s| s.anim_info);
        if let Some(info) = info {
            self.anim_start(path, info, None);
        }
    }

    /// Advances animation timing on the shared frame clock (`Msg::Frame(now)`).
    pub(crate) fn anim_tick(&mut self, now: Instant) {
        if !self.animating() {
            return;
        }
        let _ = self.anim.tick(now);
        self.anim_decode_ahead();
    }

    /// Handles `Msg::Anim(..)`.
    pub(crate) fn anim_msg(&mut self, msg: Msg) -> Task<ViewerMsg> {
        match msg {
            Msg::TogglePause => {
                if self.anim.active {
                    let now = self.now();
                    self.anim.toggle_pause(now);
                    if self.anim.is_playing() {
                        self.anim_decode_ahead();
                    }
                }
            }
            Msg::StepFrame(delta) => {
                if !self.anim.active || !self.anim.paused {
                    return Task::none();
                }
                if delta > 0 {
                    if self.anim.step_forward_cached() {
                        self.anim_decode_ahead();
                    } else {
                        let next_idx = self.anim.current.as_ref().map_or(0, |f| f.index + 1);
                        let target = match self.anim.known_total {
                            Some(t) if t > 0 => next_idx % t,
                            _ => next_idx,
                        };
                        self.anim_seek_frame(target);
                    }
                } else if delta < 0 {
                    if self.anim.step_backward_cached() {
                        return Task::none();
                    }
                    let cur_idx = self.anim.current.as_ref().map_or(0, |f| f.index);
                    let target = match cur_idx.checked_sub(1) {
                        Some(prev) => prev,
                        None => self
                            .anim
                            .known_total
                            .and_then(|t| t.checked_sub(1))
                            .unwrap_or(0),
                    };
                    // ponytail: stepping back past the 3-frame recent history rewinds to frame 0
                    // and decodes forward on the decode pool (measured ~379 ms for 10k tiny frames
                    // in debug, cancellable via `Ticket` off the UI thread); add periodic decoder
                    // state snapshots / keyframes (every Nth frame within the 64 MiB budget) if
                    // deep backward scrubbing on multi-thousand-frame HD animations is needed.
                    self.anim_seek_frame(target);
                }
            }
            Msg::Timer(key, now) => {
                if key == self.anim.timer_gen {
                    self.anim_tick(now);
                }
            }
            Msg::Allocated {
                path,
                generation,
                frame,
                seek,
            } => {
                if !self.anim.active
                    || self.anim.path.as_ref() != Some(&path)
                    || self.anim.generation != generation
                {
                    return Task::none();
                }
                if !seek {
                    self.anim.in_flight_alloc = self.anim.in_flight_alloc.saturating_sub(1);
                }
                let want_flip = self.turns.get(&path).is_some_and(|t| t.flip);
                if frame.flipped != want_flip {
                    self.anim_decode_ahead();
                    return Task::none();
                }
                let now = self.now();
                if seek {
                    self.anim.set_current(frame);
                } else {
                    self.anim.push_frame(frame, now);
                }
                self.anim_decode_ahead();
            }
        }
        Task::none()
    }

    /// Handles pool results for the active animation.
    pub(crate) fn anim_done(&mut self, done: AnimDone) -> Task<ViewerMsg> {
        let is_live = |s: &Self, p: &PathBuf, g: u64| {
            s.anim.active && s.anim.path.as_ref() == Some(p) && s.anim.generation == g
        };
        match done {
            AnimDone::Frame {
                path,
                generation,
                frame,
            } => {
                if !is_live(self, &path, generation) {
                    return Task::none();
                }
                self.anim.in_flight_decode = self.anim.in_flight_decode.saturating_sub(1);
                self.anim.in_flight_alloc = self.anim.in_flight_alloc.saturating_add(1);
                return Self::upload_anim_frame(path, generation, frame, false);
            }
            AnimDone::Frames {
                path,
                generation,
                frames,
            } => {
                if !is_live(self, &path, generation) {
                    return Task::none();
                }
                self.anim.in_flight_decode = 0;
                self.anim.decoding = false;
                self.anim.in_flight_alloc = self.anim.in_flight_alloc.saturating_add(frames.len());
                let tasks: Vec<Task<ViewerMsg>> = frames
                    .into_iter()
                    .map(|f| Self::upload_anim_frame(path.clone(), generation, f, false))
                    .collect();
                return Task::batch(tasks);
            }
            AnimDone::SeekFrame {
                path,
                generation,
                frame,
            } => {
                if !is_live(self, &path, generation) {
                    return Task::none();
                }
                return Self::upload_anim_frame(path, generation, frame, true);
            }
            AnimDone::PassDone {
                path,
                generation,
                total,
            } => {
                if is_live(self, &path, generation) {
                    self.anim.set_total(total);
                }
            }
            AnimDone::Truncated { path, generation } => {
                if is_live(self, &path, generation) {
                    self.anim.in_flight_decode = 0;
                    self.anim.mark_truncated();
                }
            }
            AnimDone::FrameError { path, generation } => {
                if is_live(self, &path, generation) {
                    self.anim.in_flight_decode = 0;
                    self.anim.mark_frame_error();
                }
            }
            AnimDone::BatchDone { path, generation } => {
                if is_live(self, &path, generation) {
                    self.anim.in_flight_decode = 0;
                    self.anim.decoding = false;
                    if self.anim.is_playing() && self.anim.ring_room() > 0 {
                        self.anim_decode_ahead();
                    }
                }
            }
        }
        Task::none()
    }

    /// Updates `frame_size` and shrinks the ring/history when the stage viewport or DPI scale
    /// changes so total buffered bytes stay within `MAX_RING_BYTES` (round-2 review item 3).
    pub(crate) fn anim_on_room_changed(&mut self) {
        if !self.anim.active {
            return;
        }
        let Some(info) = self.anim.info else {
            return;
        };
        let new_size = screen_frame_size(info.width, info.height, self.room());
        if new_size == self.anim.frame_size {
            return;
        }
        self.anim.frame_size = new_size;
        let cap = self.anim.max_frames();
        if cap < 2 {
            // Fewer than 2 screen-sized frames fit in 64 MiB: fall back to showing the first frame.
            self.anim.stop();
            return;
        }
        while self.anim.in_memory_frames() > cap
            || self.anim.in_memory_bytes() > super::MAX_RING_BYTES
        {
            if self.anim.history.pop_front().is_some() {
                continue;
            }
            if self.anim.ring.pop_back().is_some() {
                continue;
            }
            break;
        }
        // Cancel any in-flight batch decoded for the old room size so new frames match the budget.
        if self.anim.decoding || self.anim.in_flight_decode > 0 || self.anim.in_flight_alloc > 0 {
            if let Some(t) = self.anim.ticket.take() {
                t.cancel();
            }
            self.next_generation += 1;
            self.anim.generation = self.next_generation;
            self.anim.decoding = false;
            self.anim.in_flight_decode = 0;
            self.anim.in_flight_alloc = 0;
        }
        self.anim_decode_ahead();
    }

    /// Moves `anim.path` across a rename and, if a decode/upload batch was in flight under the
    /// old path, cancels it, bumps generation, resets in-flight counters, and re-requests so
    /// playback never stalls (round-2 review item 2).
    pub(crate) fn anim_on_rename(&mut self, from: &Path, to: PathBuf) {
        if self.anim.path.as_deref() != Some(from) {
            return;
        }
        self.anim.path = Some(to);
        if self.anim.decoding || self.anim.in_flight_decode > 0 || self.anim.in_flight_alloc > 0 {
            if let Some(t) = self.anim.ticket.take() {
                t.cancel();
            }
            self.next_generation += 1;
            self.anim.generation = self.next_generation;
            self.anim.decoding = false;
            self.anim.in_flight_decode = 0;
            self.anim.in_flight_alloc = 0;
            self.anim_decode_ahead();
        }
    }

    /// Re-mirrors the current animation frame, cancels stale in-flight batches, bumps generation,
    /// and rewinds the decoder to `current.index + 1` at screen room size — holding `decoding=true`
    /// until the rewind finishes (`BatchDone`) so decode-ahead never races the rewind and flipping
    /// mid-play (even twice rapidly) skips no frames (AC-AN-2, round-2 item 7).
    pub(crate) fn anim_on_flip(&mut self, path: &Path) {
        if !self.anim.active || self.anim.path.as_deref() != Some(path) {
            return;
        }
        let want_flip = self.turns.get(path).is_some_and(|t| t.flip);
        if let Some(t) = self.anim.ticket.take() {
            t.cancel();
        }
        self.next_generation += 1;
        self.anim.generation = self.next_generation;
        self.anim.history.clear();
        self.anim.ring.clear();
        self.anim.in_flight_decode = 0;
        self.anim.in_flight_alloc = 0;
        // Hold `decoding = true` until this rewind job sends `BatchDone` so `anim_decode_ahead`
        // cannot race on `decoder_cell` before the rewind lands.
        self.anim.decoding = true;

        let generation = self.anim.generation;
        let cur = self.anim.current.clone();
        let cur_idx = cur.as_ref().map(|f| f.index);
        let path_buf = path.to_path_buf();
        let room = self.room();
        let decoder_cell = self.anim.decoder.clone();
        let (pool, to) = self.pool();
        let ticket = pool.submit(
            0,
            move |ticket| {
                // Rewind the streaming decoder to `cur.index + 1` at `room` size on EVERY flip
                // that cleared the ring (even if `cur.flipped == want_flip` after a double flip).
                if let Some(idx) = cur_idx {
                    let mut guard = decoder_cell.0.lock().unwrap_or_else(|e| e.into_inner());
                    if let Some(dec) = guard.as_mut()
                        && dec.rewind().is_ok()
                    {
                        for _ in 0..=idx {
                            if ticket.cancelled() {
                                return;
                            }
                            if !matches!(
                                dec.next_frame_for(Some(room), ticket),
                                FrameStep::Frame(_)
                            ) {
                                break;
                            }
                        }
                    }
                }
                if ticket.cancelled() {
                    return;
                }
                if let Some(cur) = cur
                    && cur.flipped != want_flip
                    && let Handle::Rgba {
                        width,
                        height,
                        pixels,
                        ..
                    } = &cur.handle
                {
                    let mut px = pixels.to_vec();
                    media::orient::mirror(&mut px, *width);
                    let mirrored = FrameEntry {
                        index: cur.index,
                        handle: Handle::from_rgba(*width, *height, px),
                        width: *width,
                        height: *height,
                        delay: cur.delay,
                        flipped: want_flip,
                        alloc: None,
                    };
                    let _ = to.unbounded_send(Done::Anim(AnimDone::SeekFrame {
                        path: path_buf.clone(),
                        generation,
                        frame: mirrored,
                    }));
                }
                let _ = to.unbounded_send(Done::Anim(AnimDone::BatchDone {
                    path: path_buf,
                    generation,
                }));
            },
            || {},
        );
        self.anim.ticket = Some(ticket);
    }

    fn upload_anim_frame(
        path: PathBuf,
        generation: u64,
        frame: FrameEntry,
        seek: bool,
    ) -> Task<ViewerMsg> {
        allocate(frame.handle.clone()).map(move |res| {
            let mut frame = frame.clone();
            if let Ok(a) = res {
                frame.alloc = Some(a);
            }
            ViewerMsg::Anim(Msg::Allocated {
                path: path.clone(),
                generation,
                frame,
                seek,
            })
        })
    }

    /// Submits a bounded decode-ahead batch to the existing decode pool when the ring is empty
    /// or at/below half full (round-2 review item 5: batch refills cut wake-ups per frame).
    pub(crate) fn anim_decode_ahead(&mut self) {
        let want = self.anim.ring_room();
        if want == 0 || self.anim.decoding || !self.anim.active {
            return;
        }
        // Only refill when we still need the first frame or the ring has drained to <= half full.
        let half = self.anim.max_frames().saturating_sub(1) / 2;
        if self.anim.current.is_some() && self.anim.ring.len() > half {
            return;
        }
        let Some(path) = self.anim.path.clone() else {
            return;
        };
        let generation = self.anim.generation;
        let flip = self.turns.get(&path).is_some_and(|t| t.flip);
        let room = self.room();
        let decoder_cell = self.anim.decoder.clone();
        let shared_source = self.anim.source.clone();
        let priority = if self.anim.current.is_none() { 0 } else { 1 };
        self.anim.decoding = true;
        self.anim.in_flight_decode = self.anim.in_flight_decode.saturating_add(want);

        let (pool, to) = self.pool();
        let failed_to = to.clone();
        let failed_path = path.clone();
        let ticket = pool.submit(
            priority,
            move |ticket| {
                let mut guard = decoder_cell.0.lock().unwrap_or_else(|e| e.into_inner());
                if guard.is_none() {
                    let opened = match shared_source {
                        Some(src) => AnimDecoder::from_shared(src),
                        None => AnimDecoder::open(&path),
                    };
                    match opened {
                        Ok(Some(dec)) => *guard = Some(dec),
                        Ok(None) => {
                            let _ = to.unbounded_send(Done::Anim(AnimDone::Truncated {
                                path,
                                generation,
                            }));
                            return;
                        }
                        Err(_) => {
                            let _ = to.unbounded_send(Done::Anim(AnimDone::FrameError {
                                path,
                                generation,
                            }));
                            return;
                        }
                    }
                }
                let Some(dec) = guard.as_mut() else {
                    return;
                };
                let mut batch = Vec::with_capacity(want);
                let mut terminal: Option<AnimDone> = None;
                while batch.len() < want {
                    if ticket.cancelled() {
                        return;
                    }
                    match dec.next_frame_for(Some(room), ticket) {
                        FrameStep::Frame(f) => {
                            batch.push(frame_entry(f.index, f.rgba, f.delay, flip));
                        }
                        FrameStep::Done => {
                            let total = dec.next_index();
                            let _ = to.unbounded_send(Done::Anim(AnimDone::PassDone {
                                path: path.clone(),
                                generation,
                                total,
                            }));
                            if total == 0 || dec.rewind().is_err() {
                                terminal = Some(AnimDone::Truncated {
                                    path: path.clone(),
                                    generation,
                                });
                                break;
                            }
                        }
                        FrameStep::Truncated => {
                            terminal = Some(AnimDone::Truncated {
                                path: path.clone(),
                                generation,
                            });
                            break;
                        }
                        FrameStep::Error(_) => {
                            terminal = Some(AnimDone::FrameError {
                                path: path.clone(),
                                generation,
                            });
                            break;
                        }
                        FrameStep::Cancelled => return,
                    }
                }
                if !batch.is_empty() {
                    let _ = to.unbounded_send(Done::Anim(AnimDone::Frames {
                        path: path.clone(),
                        generation,
                        frames: batch,
                    }));
                } else if terminal.is_none() {
                    let _ = to.unbounded_send(Done::Anim(AnimDone::BatchDone {
                        path: path.clone(),
                        generation,
                    }));
                }
                if let Some(end) = terminal {
                    let _ = to.unbounded_send(Done::Anim(end));
                }
            },
            move || {
                let _ = failed_to.unbounded_send(Done::Anim(AnimDone::FrameError {
                    path: failed_path,
                    generation,
                }));
            },
        );
        self.anim.ticket = Some(ticket);
    }

    /// Decodes to a specific frame index `target` on the pool (used for `,` / `.` while paused).
    fn anim_seek_frame(&mut self, target: usize) {
        let Some(path) = self.anim.path.clone() else {
            return;
        };
        if let Some(t) = self.anim.ticket.take() {
            t.cancel();
        }
        // Review item 7: bump generation so any in-flight frames from the cancelled batch are
        // dropped instead of landing in the ring after the seek.
        self.next_generation += 1;
        self.anim.generation = self.next_generation;
        self.anim.history.clear();
        self.anim.ring.clear();
        self.anim.in_flight_decode = 0;
        self.anim.in_flight_alloc = 0;
        self.anim.decoding = true;
        let generation = self.anim.generation;
        let flip = self.turns.get(&path).is_some_and(|t| t.flip);
        let room = self.room();
        let decoder_cell = self.anim.decoder.clone();
        let shared_source = self.anim.source.clone();
        let (pool, to) = self.pool();
        let failed_to = to.clone();
        let failed_path = path.clone();
        let ticket = pool.submit(
            0,
            move |ticket| {
                let mut guard = decoder_cell.0.lock().unwrap_or_else(|e| e.into_inner());
                if guard.is_none() {
                    let opened = match shared_source {
                        Some(src) => AnimDecoder::from_shared(src),
                        None => AnimDecoder::open(&path),
                    };
                    match opened {
                        Ok(Some(dec)) => *guard = Some(dec),
                        _ => {
                            let _ = to.unbounded_send(Done::Anim(AnimDone::BatchDone {
                                path,
                                generation,
                            }));
                            return;
                        }
                    }
                }
                let Some(dec) = guard.as_mut() else {
                    return;
                };
                if dec.rewind().is_err() {
                    let _ = to.unbounded_send(Done::Anim(AnimDone::BatchDone { path, generation }));
                    return;
                }
                let mut last = None;
                loop {
                    if ticket.cancelled() {
                        return;
                    }
                    match dec.next_frame_for(Some(room), ticket) {
                        FrameStep::Frame(f) => {
                            let idx = f.index;
                            last = Some(f);
                            if idx >= target {
                                break;
                            }
                        }
                        FrameStep::Done => {
                            let total = dec.next_index();
                            let _ = to.unbounded_send(Done::Anim(AnimDone::PassDone {
                                path: path.clone(),
                                generation,
                                total,
                            }));
                            break;
                        }
                        FrameStep::Truncated | FrameStep::Error(_) | FrameStep::Cancelled => break,
                    }
                }
                if let Some(f) = last {
                    let entry = frame_entry(f.index, f.rgba, f.delay, flip);
                    let _ = to.unbounded_send(Done::Anim(AnimDone::SeekFrame {
                        path: path.clone(),
                        generation,
                        frame: entry,
                    }));
                }
                let _ = to.unbounded_send(Done::Anim(AnimDone::BatchDone { path, generation }));
            },
            move || {
                let _ = failed_to.unbounded_send(Done::Anim(AnimDone::FrameError {
                    path: failed_path,
                    generation,
                }));
            },
        );
        self.anim.ticket = Some(ticket);
    }

    /// Test / golden helper: puts the Viewer on an animated photo at `frame_index` of `total`,
    /// optionally paused, with no disk I/O or background threads.
    #[doc(hidden)]
    pub fn show_animated_frame(
        &mut self,
        info: AnimInfo,
        frame_index: usize,
        pixels: (u32, u32, Vec<u8>),
        delay: Duration,
        paused: bool,
        note: Option<AnimNote>,
    ) {
        let Some(path) = self.current().cloned() else {
            return;
        };
        let now = self.now();
        self.next_generation += 1;
        let generation = self.next_generation;
        if let Some(slot) = self.images.get_mut(&path) {
            slot.anim_info = Some(info);
        }
        self.anim.start(path, generation, info, now);
        self.anim.paused = paused;
        self.anim.note = note;
        let (w, h, px) = pixels;
        let entry = FrameEntry {
            index: frame_index,
            handle: Handle::from_rgba(w, h, px),
            width: w,
            height: h,
            delay,
            flipped: false,
            alloc: None,
        };
        self.anim.push_frame(entry, now);
        if paused {
            self.anim.next_due = None;
        }
    }
}

#[cfg(test)]
#[path = "update_tests.rs"]
mod tests;
