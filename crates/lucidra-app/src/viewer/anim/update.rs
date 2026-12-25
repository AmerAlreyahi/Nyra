// SPDX-License-Identifier: GPL-3.0-or-later
//! Viewer animation update and decode-ahead wiring (`docs/specs/animated.md`, AC-AN-1..5).
//!
//! All frame decoding runs on the Viewer's existing decode pool (`Viewer::pool()`), streaming
//! batches into the bounded ring (`AnimState`) and pre-uploading each batch through
//! `iced_runtime::image::allocate` collected into one `Msg::Allocated` per batch so large GPU
//! texture uploads never land on the render thread during a draw (round-5 item 2).
//! Nothing decodes or blocks on the UI thread.
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use crate::viewer::upload::send as allocate;
use iced::Task;
use iced::widget::image::Handle;
use lucidra_media::image::anim::{AnimDecoder, AnimInfo, FrameStep, screen_frame_size};
use lucidra_media::image::decode::SharedSource;
use lucidra_media::image::{self as media, Rgba};

use super::state::{AnimNote, FrameEntry};
use crate::viewer::{Done, Msg as ViewerMsg, Viewer};

/// How a collected `Msg::Allocated` batch should be applied to `AnimState`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AllocKind {
    /// Append newly decoded frames to the forward ring.
    Batch,
    /// Replace `current` from a paused `,`/`.` seek.
    Seek,
    /// Swap in-memory mirrored frames into `current`/`ring`/`history` in place (round-5 item 4).
    Mirror,
}

/// Messages handled by the Viewer's animation controller.
#[derive(Debug, Clone)]
pub enum Msg {
    TogglePause,
    /// Step one frame backward (`-1`, `,`) or forward (`+1`, `.`) while paused (AC-AN-2).
    StepFrame(isize),
    /// One-shot frame deadline fired from `motion::once(key, wait)` (review item 5).
    Timer(u64, Instant),
    /// A decoded batch finished off-thread GPU pre-upload (`Task::batch(..).collect()`, round-5
    /// item 2).
    Allocated {
        path: PathBuf,
        generation: u64,
        frames: Vec<FrameEntry>,
        kind: AllocKind,
    },
}

/// Pool results for animated playback (sent over the Viewer's existing `Done` channel).
#[derive(Debug, Clone)]
pub enum AnimDone {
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
    /// In-memory mirrored replacements for `current` + `ring` frames on flip (round-5 item 4).
    Mirrored {
        path: PathBuf,
        generation: u64,
        frames: Vec<FrameEntry>,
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

/// Opens or reuses the worker-owned [`AnimDecoder`] (one shared helper, round-3 items 1 & 5).
fn open_or_reuse_decoder<'a>(
    guard: &'a mut Option<AnimDecoder>,
    shared: Option<SharedSource>,
    path: &Path,
) -> Result<Option<&'a mut AnimDecoder>, media::Error> {
    if guard.is_none() {
        let opened = match shared {
            Some(src) => AnimDecoder::from_shared(src)?,
            None => AnimDecoder::open(&crate::viewer::remote::moving(path)?)?,
        };
        *guard = opened;
    }
    Ok(guard.as_mut())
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
        handle: lucidra_kit::upload::handle(px.width, px.height, px.pixels),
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
        let flip = self.turns.get(&path).is_some_and(|t| t.flip);
        self.anim.start(path, generation, info, now);
        self.anim.frame_size = frame_size;
        self.anim.want_flip = flip;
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
                        self.anim.pending_seek = None;
                        self.anim_decode_ahead();
                    }
                }
            }
            Msg::StepFrame(delta) => {
                if !self.anim.active || !self.anim.paused {
                    return Task::none();
                }
                // Round-4 item 6a: if a seek is already in flight, accumulate from `pending_seek`
                // instead of losing extra `,`/`.` presses.
                if let Some(base) = self.anim.pending_seek {
                    let target = if delta > 0 {
                        let next = base.saturating_add(delta as usize);
                        match self.anim.known_total {
                            Some(t) if t > 0 => next % t,
                            _ => next,
                        }
                    } else if delta < 0 {
                        match base.checked_sub((-delta) as usize) {
                            Some(prev) => prev,
                            None => self
                                .anim
                                .known_total
                                .and_then(|t| t.checked_sub(1))
                                .unwrap_or(0),
                        }
                    } else {
                        return Task::none();
                    };
                    self.anim_seek_frame(target);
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
                generation,
                frames,
                kind,
                ..
            } => {
                // Match on `generation` (monotonic per Viewer) so a rename re-keys in-flight
                // allocations without dropping or rewinding them (round-4 item 3c).
                if !self.anim.active || self.anim.generation != generation {
                    return Task::none();
                }
                match kind {
                    AllocKind::Batch => {
                        self.anim.in_flight_alloc =
                            self.anim.in_flight_alloc.saturating_sub(frames.len());
                    }
                    AllocKind::Seek => {
                        self.anim.pending_seek = None;
                    }
                    AllocKind::Mirror => {}
                }
                let want_flip = self
                    .anim
                    .path
                    .as_ref()
                    .and_then(|p| self.turns.get(p))
                    .is_some_and(|t| t.flip);
                let now = self.now();
                for frame in frames {
                    if frame.flipped != want_flip {
                        continue;
                    }
                    match kind {
                        AllocKind::Seek => self.anim.set_current(frame),
                        AllocKind::Batch => self.anim.push_frame(frame, now),
                        AllocKind::Mirror => {
                            if let Some(cur) = &mut self.anim.current
                                && cur.index == frame.index
                            {
                                *cur = frame;
                            } else if let Some(slot) =
                                self.anim.ring.iter_mut().find(|f| f.index == frame.index)
                            {
                                *slot = frame;
                            } else if let Some(slot) = self
                                .anim
                                .history
                                .iter_mut()
                                .find(|f| f.index == frame.index)
                            {
                                *slot = frame;
                            }
                        }
                    }
                }
                if kind == AllocKind::Mirror
                    && self.anim.is_playing()
                    && self.anim.armed_wait.is_none()
                {
                    let _ = self.anim.tick(now);
                }
                self.anim_decode_ahead();
            }
        }
        Task::none()
    }

    /// Handles pool results for the active animation (1 `Frames` message per batch + 1 collected
    /// `Allocated` message per batch, round-5 item 2).
    pub(crate) fn anim_done(&mut self, done: AnimDone) -> Task<ViewerMsg> {
        // Match on `generation` (monotonic per Viewer) so a rename re-keys in-flight results
        // seamlessly with 0 extra frames decoded (round-4 item 3c).
        let is_live = |s: &Self, g: u64| s.anim.active && s.anim.generation == g;
        match done {
            AnimDone::Frames {
                path,
                generation,
                frames,
            } => {
                if !is_live(self, generation) {
                    return Task::none();
                }
                let live_path = self.anim.path.clone().unwrap_or(path);
                self.anim.in_flight_decode = 0;
                self.anim.decoding = false;
                self.anim.in_flight_alloc = self.anim.in_flight_alloc.saturating_add(frames.len());
                return Self::upload_anim_frames(live_path, generation, frames, AllocKind::Batch);
            }
            AnimDone::SeekFrame {
                path,
                generation,
                frame,
            } => {
                if !is_live(self, generation) {
                    return Task::none();
                }
                let live_path = self.anim.path.clone().unwrap_or(path);
                return Self::upload_anim_frames(
                    live_path,
                    generation,
                    vec![frame],
                    AllocKind::Seek,
                );
            }
            AnimDone::Mirrored {
                path,
                generation,
                frames,
            } => {
                if !is_live(self, generation) {
                    return Task::none();
                }
                let live_path = self.anim.path.clone().unwrap_or(path);
                return Self::upload_anim_frames(live_path, generation, frames, AllocKind::Mirror);
            }
            AnimDone::PassDone {
                generation, total, ..
            } => {
                if is_live(self, generation) {
                    self.anim.set_total(total);
                }
            }
            AnimDone::Truncated { generation, .. } => {
                if is_live(self, generation) {
                    self.anim.in_flight_decode = 0;
                    self.anim.pending_seek = None;
                    self.anim.mark_truncated();
                }
            }
            AnimDone::FrameError { generation, .. } => {
                if is_live(self, generation) {
                    self.anim.in_flight_decode = 0;
                    self.anim.pending_seek = None;
                    self.anim.mark_frame_error();
                }
            }
            AnimDone::BatchDone { generation, .. } => {
                if is_live(self, generation) {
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

    /// Cancels any in-flight animation job, bumps `anim.generation`, and resets in-flight
    /// counters (one shared helper, round-3 items 1 & 5).
    fn cancel_and_bump(&mut self) -> u64 {
        if let Some(t) = self.anim.ticket.take() {
            t.cancel();
        }
        self.next_generation += 1;
        self.anim.generation = self.next_generation;
        self.anim.in_flight_decode = 0;
        self.anim.in_flight_alloc = 0;
        self.anim.generation
    }

    /// One shared restart helper used by flip, resize and paused seek (round-3 item 1, round-4
    /// item 3): cancels the previous batch, bumps generation, holds `decoding = true` until
    /// `BatchDone`, and positions the streaming decoder at `room` size:
    /// - skips `dec.rewind()` whenever `dec.next_index()` is already at or before the target;
    /// - when `keep_ring` is `true` (resize), preserves already-decoded ring frames (trimmed to
    ///   budget) so playback continues without pausing while new-size frames decode ahead.
    fn restart_after_current(
        &mut self,
        room: (u32, u32),
        seek_to: Option<usize>,
        mirror_current: Option<bool>,
        keep_ring: bool,
    ) {
        let Some(path) = self.anim.path.clone() else {
            return;
        };
        let generation = self.cancel_and_bump();
        self.anim.pending_seek = seek_to;
        if keep_ring {
            self.anim.shrink_to_budget();
        } else {
            self.anim.history.clear();
            self.anim.ring.clear();
        }
        self.anim.decoding = true;

        let flip = self.turns.get(&path).is_some_and(|t| t.flip);
        let want_mirror = mirror_current.unwrap_or(flip);
        let cur = self.anim.current.clone();
        // Whenever any kept `current` or `ring` frame doesn't match `want_mirror` (e.g. a flip,
        // or a resize that cancelled an in-flight flip mirror), mirror it in memory on the worker
        // so playback never stalls waiting for a matching flip tag (round-5 item 4, round-6 item 4).
        let to_mirror: Vec<FrameEntry> = cur
            .iter()
            .chain(self.anim.ring.iter())
            .filter(|f| f.flipped != want_mirror)
            .cloned()
            .collect();
        let after_idx = if keep_ring {
            self.anim
                .ring
                .back()
                .or(self.anim.current.as_ref())
                .map(|f| f.index)
        } else {
            cur.as_ref().map(|f| f.index)
        };
        let want_next = after_idx.map(|i| {
            let next = i + 1;
            match self.anim.known_total {
                Some(t) if t > 0 && next >= t => next % t,
                _ => next,
            }
        });
        let decoder_cell = self.anim.decoder.clone();
        let shared_source = self.anim.source.clone();
        let (pool, to) = self.pool();
        let failed_to = to.clone();
        let failed_path = path.clone();
        let ticket = pool.submit(
            0,
            move |ticket| {
                let mut guard = decoder_cell.0.lock().unwrap_or_else(|e| e.into_inner());
                let dec = match open_or_reuse_decoder(&mut guard, shared_source, &path) {
                    Ok(Some(dec)) => dec,
                    _ => {
                        let _ =
                            to.unbounded_send(Done::Anim(AnimDone::BatchDone { path, generation }));
                        return;
                    }
                };
                if let Some(target) = seek_to {
                    // Paused `,` / `.` seek: only rewind if the decoder is already past `target`.
                    if dec.next_index() > target && dec.rewind().is_err() {
                        let _ =
                            to.unbounded_send(Done::Anim(AnimDone::BatchDone { path, generation }));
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
                            FrameStep::Truncated | FrameStep::Error(_) | FrameStep::Cancelled => {
                                break;
                            }
                        }
                    }
                    if ticket.cancelled() {
                        return;
                    }
                    if let Some(f) = last {
                        let entry = frame_entry(f.index, f.rgba, f.delay, flip);
                        let _ = to.unbounded_send(Done::Anim(AnimDone::SeekFrame {
                            path: path.clone(),
                            generation,
                            frame: entry,
                        }));
                    } else {
                        // Seek produced no frame (truncated tail or decode error): notify so
                        // `pending_seek` clears while the last good frame stays displayed
                        // (round-5 item 7, round-6 item 5).
                        let _ = to.unbounded_send(Done::Anim(AnimDone::Truncated {
                            path: path.clone(),
                            generation,
                        }));
                    }
                } else {
                    // Flip / resize: position decoder at `want_next`, skipping rewind whenever the
                    // decoder is already at `want_next` (round-4 item 3a).
                    let target_next = want_next.unwrap_or(0);
                    if dec.next_index() != target_next {
                        if dec.next_index() > target_next && dec.rewind().is_err() {
                            let _ = to.unbounded_send(Done::Anim(AnimDone::BatchDone {
                                path,
                                generation,
                            }));
                            return;
                        }
                        while dec.next_index() < target_next {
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
                    if ticket.cancelled() {
                        return;
                    }
                    if !to_mirror.is_empty() {
                        let mut mirrored = Vec::with_capacity(to_mirror.len());
                        for f in to_mirror {
                            if ticket.cancelled() {
                                return;
                            }
                            if let Handle::Rgba {
                                width,
                                height,
                                pixels,
                                ..
                            } = &f.handle
                            {
                                let mut px = pixels.to_vec();
                                media::orient::mirror(&mut px, *width);
                                mirrored.push(FrameEntry {
                                    index: f.index,
                                    handle: lucidra_kit::upload::handle(*width, *height, px),
                                    width: *width,
                                    height: *height,
                                    delay: f.delay,
                                    flipped: want_mirror,
                                    alloc: None,
                                });
                            }
                        }
                        if !mirrored.is_empty() {
                            let _ = to.unbounded_send(Done::Anim(AnimDone::Mirrored {
                                path: path.clone(),
                                generation,
                                frames: mirrored,
                            }));
                        }
                    }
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

    /// Updates `frame_size` and shrinks/restarts the ring when the stage viewport or DPI scale
    /// changes so total buffered bytes stay within `MAX_RING_BYTES` (round-2 item 3, round-3 items
    /// 1 & 4, round-4 item 3b). Keeps already-decoded ring frames so playback continues without
    /// pausing while new-size frames decode ahead.
    pub(crate) fn anim_on_room_changed(&mut self) {
        if !self.anim.active {
            if self.shown
                && !self.slideshow.active
                && let Some(path) = self.current().cloned()
                && let Some(info) = self.images.peek(&path).and_then(|s| s.anim_info)
            {
                self.anim_start(path, info, None);
            }
            return;
        }
        let Some(info) = self.anim.info else {
            return;
        };
        let room = self.room();
        let new_size = screen_frame_size(info.width, info.height, room);
        if new_size == self.anim.frame_size {
            return;
        }
        self.anim.frame_size = new_size;
        if self.anim.max_frames() < 2 {
            // Fewer than 2 screen-sized frames fit in 64 MiB: fall back to showing the first frame.
            self.anim.stop();
            return;
        }
        let pending = self.anim.pending_seek;
        self.restart_after_current(room, pending, None, pending.is_none());
    }

    /// Re-keys `anim.path` across a rename without cancelling or rewinding in-flight work
    /// (round-4 item 3c: pixels do not change when only the filename does). If the decoder has
    /// not yet opened from disk and has no in-memory `SharedSource`, cancels and re-requests
    /// under `to` so a queued open job doesn't fail on the old path (round-5 item 6).
    pub(crate) fn anim_on_rename(&mut self, from: &Path, to: PathBuf) {
        if self.anim.path.as_deref() != Some(from) {
            return;
        }
        self.anim.path = Some(to);
        if self.anim.current.is_none() && self.anim.source.is_none() {
            self.cancel_and_bump();
            self.anim.decoding = false;
            self.anim_decode_ahead();
        }
    }

    /// Mirrors the current and buffered ring frames in memory on the worker without clearing the
    /// ring or rewinding the decoder (AC-AN-2, round-5 item 4: zero flip pause).
    pub(crate) fn anim_on_flip(&mut self, path: &Path) {
        if !self.anim.active || self.anim.path.as_deref() != Some(path) {
            return;
        }
        let want_flip = self.turns.get(path).is_some_and(|t| t.flip);
        self.anim.want_flip = want_flip;
        let pending = self.anim.pending_seek;
        self.restart_after_current(self.room(), pending, Some(want_flip), pending.is_none());
    }

    /// Pre-uploads a decoded batch on iced's GPU uploader and collects the results into one
    /// `Msg::Allocated` message (round-5 item 2: never upload 8–33 MB textures during draw).
    fn upload_anim_frames(
        path: PathBuf,
        generation: u64,
        frames: Vec<FrameEntry>,
        kind: AllocKind,
    ) -> Task<ViewerMsg> {
        let tasks: Vec<Task<(usize, FrameEntry)>> = frames
            .into_iter()
            .enumerate()
            .map(|(pos, frame)| {
                allocate(frame.handle.clone()).map(move |res| {
                    let mut frame = frame.clone();
                    if let Ok(a) = res {
                        frame.alloc = Some(a);
                    }
                    (pos, frame)
                })
            })
            .collect();
        Task::batch(tasks).collect().map(move |mut uploaded| {
            uploaded.sort_by_key(|(pos, _)| *pos);
            let frames = uploaded.into_iter().map(|(_, f)| f).collect();
            ViewerMsg::Anim(Msg::Allocated {
                path: path.clone(),
                generation,
                frames,
                kind,
            })
        })
    }

    /// Submits a bounded decode-ahead batch to the existing decode pool when the ring is empty
    /// or at/below half of its usable forward capacity (round-5 item 3: smoothness beats message
    /// count).
    pub(crate) fn anim_decode_ahead(&mut self) {
        let want = self.anim.ring_room();
        if want == 0 || self.anim.decoding || !self.anim.active {
            return;
        }
        let forward_cap = self
            .anim
            .max_frames()
            .saturating_sub(1 + self.anim.max_history());
        let half = forward_cap / 2;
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
                let dec = match open_or_reuse_decoder(&mut guard, shared_source, &path) {
                    Ok(Some(dec)) => dec,
                    Ok(None) => {
                        let _ =
                            to.unbounded_send(Done::Anim(AnimDone::Truncated { path, generation }));
                        return;
                    }
                    Err(_) => {
                        let _ = to
                            .unbounded_send(Done::Anim(AnimDone::FrameError { path, generation }));
                        return;
                    }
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
        self.restart_after_current(self.room(), Some(target), None, false);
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
            handle: lucidra_kit::upload::handle(w, h, px),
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
