// SPDX-License-Identifier: GPL-3.0-or-later
//! The scrubber's seek previews (docs/specs/seek-previews.md): which slots to make while the
//! pointer is on the scrubber, one grab at a time through the shared helper process (ADR 0018),
//! the pictures the card shows (a small LRU of decoded textures), and what is never retried.
//!
//! Nothing happens until the first hover (AC-SP-2); the grab, the disk and the decode run on a
//! thread of their own (`jobs::blocking`), the UI thread only takes the finished texture.
use std::collections::{HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use iced::Task;
use iced::widget::image::Handle;
use lucidra_library::ident::Id;
use lucidra_library::{seek, thumbs};
use lucidra_player::mpv::grab::{self, Fail};

use super::{Msg, Video};

/// Decoded previews kept (160 px: about 57 KB each).
pub const KEPT: usize = 64;
/// This many grabs in a row that give nothing: the film gets no more tries this session.
const STRIKES: u8 = 3;

/// The seek-preview frame source: the helper process in the app, a stand-in in the tests.
pub type FrameFn = fn(&Path, &Path, f64, &dyn Fn() -> bool) -> Result<Vec<u8>, Fail>;

/// What a finished job reports.
#[derive(Debug, Clone)]
pub struct Made {
    /// The film's token ([`SeekThumbs::token`]): a result of an earlier film is dropped.
    token: u64,
    slot: u32,
    id: Option<Id>,
    outcome: Outcome,
}

#[derive(Debug, Clone)]
enum Outcome {
    /// The preview and its aspect (width / height).
    Ready(Handle, f32),
    /// Stopped by a cancel or a busy helper: not final, asked again if it is still wanted.
    Later,
    /// No picture from this film at this slot.
    Failed,
    /// The slot is too far past a keyframe to decode in time: not asked again, and the card keeps
    /// the nearest picture made.
    TooSlow,
    /// No libmpv or no helper: nothing more is tried this film.
    NoLibrary,
}

impl Made {
    /// A preview came out of the job.
    pub fn is_ready(&self) -> bool {
        matches!(self.outcome, Outcome::Ready(..))
    }
}

pub struct SeekThumbs {
    /// Where the cache is (`None`: the app's, looked up once at the first hover).
    pub cache: Option<PathBuf>,
    /// Where the frames come from.
    pub source: FrameFn,
    /// This film's token, given at its first job (0 before).
    token: u64,
    id: Option<Id>,
    /// Slots still to make, nearest the pointer first.
    queue: VecDeque<u32>,
    /// The slot being made and the flag that stops it.
    flying: Option<(u32, Arc<AtomicBool>)>,
    /// The slot under the pointer, and whether the one being made was only made ahead of it.
    pointer: u32,
    ahead: bool,
    ready: Vec<Ready>,
    clock: u64,
    failed: HashSet<u32>,
    strikes: u8,
    dead: bool,
    /// The pointer is on the scrubber.
    hovering: bool,
    /// The moments whose pictures a page shows (docs/specs/bookmarks.md).
    page: Vec<f32>,
    /// Quarter turns clockwise the previews are shown with, as the film's picture.
    turns: u8,
}

struct Ready {
    slot: u32,
    handle: Handle,
    aspect: f32,
    used: u64,
}

impl Default for SeekThumbs {
    fn default() -> Self {
        SeekThumbs {
            cache: None,
            source: grab::child::frame_at,
            token: 0,
            id: None,
            queue: VecDeque::new(),
            flying: None,
            pointer: 0,
            ahead: false,
            ready: Vec::new(),
            clock: 0,
            failed: HashSet::new(),
            strikes: 0,
            dead: false,
            hovering: false,
            page: Vec::new(),
            turns: 0,
        }
    }
}

impl Drop for SeekThumbs {
    /// A closed or replaced film stops its grab.
    fn drop(&mut self) {
        self.stop();
    }
}

impl SeekThumbs {
    fn stop(&mut self) {
        self.queue.clear();
        if let Some((_, flag)) = &self.flying {
            flag.store(true, Ordering::Relaxed);
        }
    }

    /// The preview to show at `slot`: its own picture, else the nearest one made (AC-SP-3).
    pub fn nearest(&self, slot: u32) -> Option<(Handle, f32)> {
        let best = self.ready.iter().min_by_key(|r| r.slot.abs_diff(slot))?;
        Some((best.handle.clone(), best.aspect))
    }

    /// The film's picture was turned `by` quarters clockwise: the previews with it.
    pub fn turn(&mut self, by: u8) {
        self.turns = (self.turns + by) % 4;
        for r in &mut self.ready {
            (r.handle, r.aspect) = turned(r.handle.clone(), r.aspect, by);
        }
    }

    /// How many previews are held.
    pub fn held(&self) -> usize {
        self.ready.len()
    }

    /// Whether anything is being made or waiting.
    pub fn busy(&self) -> bool {
        self.flying.is_some() || !self.queue.is_empty()
    }

    /// Puts a made preview in (the oldest-used leave past [`KEPT`]).
    pub fn keep(&mut self, slot: u32, handle: Handle, aspect: f32) {
        self.clock += 1;
        self.ready.retain(|r| r.slot != slot);
        if self.ready.len() >= KEPT
            && let Some(old) = (0..self.ready.len()).min_by_key(|i| self.ready[*i].used)
        {
            self.ready.swap_remove(old);
        }
        let used = self.clock;
        self.ready.push(Ready {
            slot,
            handle,
            aspect,
            used,
        });
    }
}

/// A preview `by` quarters clockwise.
fn turned(picture: Handle, aspect: f32, by: u8) -> (Handle, f32) {
    let Handle::Rgba {
        width,
        height,
        pixels,
        ..
    } = &picture
    else {
        return (picture, aspect);
    };
    let (w, h) = (*width as usize, *height as usize);
    if by.is_multiple_of(4) || pixels.len() != w * h * 4 {
        return (picture, aspect);
    }
    let (out_w, out_h) = if by % 2 == 1 { (h, w) } else { (w, h) };
    let mut out = Vec::with_capacity(pixels.len());
    for y in 0..out_h {
        for x in 0..out_w {
            let (sx, sy) = match by % 4 {
                1 => (y, h - 1 - x),
                2 => (w - 1 - x, h - 1 - y),
                _ => (w - 1 - y, x),
            };
            let at = (sy * w + sx) * 4;
            out.extend_from_slice(&pixels[at..at + 4]);
        }
    }
    let aspect = out_w as f32 / out_h.max(1) as f32;
    let handle = lucidra_kit::upload::handle(out_w as u32, out_h as u32, out);
    (handle, aspect)
}

static NEXT_TOKEN: AtomicU64 = AtomicU64::new(1);

impl Video {
    /// The pointer is over the scrubber at `at` s, or left it (`None`).
    pub(super) fn seek_hover(&mut self, at: Option<f32>) -> Task<Msg> {
        let (Some(duration), Some(_)) = (self.duration.filter(|d| *d > 0.0), &self.path) else {
            return Task::none();
        };
        // (previews would open the link again, many times; a drive reads one place at a time)
        if self.online() || self.disc.disc.is_some() {
            return Task::none();
        }
        let s = &mut self.seek;
        let Some(at) = at else {
            s.hovering = false;
            s.stop();
            return self.seek_page_next();
        };
        s.hovering = true;
        // (looked up once, at the first hover; no cache dir: no previews)
        if s.cache.is_none() {
            s.cache = lucidra_core::paths::cache_dir();
            s.dead |= s.cache.is_none();
        }
        if s.dead || self.failure.is_some() {
            return Task::none();
        }
        let slot = seek::slot_at(f64::from(at), duration);
        // what the hover keeps in the card stays in the cache
        if let Some(i) = s.ready.iter().position(|r| r.slot == slot) {
            s.clock += 1;
            s.ready[i].used = s.clock;
        }
        let wanted: Vec<u32> = seek::wanted(slot, seek::count(duration))
            .into_iter()
            .filter(|n| !s.failed.contains(n) && !s.ready.iter().any(|r| r.slot == *n))
            .collect();
        s.pointer = slot;
        // a grab that is no longer near the pointer stops, and so does one made ahead when the
        // pointer asks for a picture not made yet (an exact grab can take a while: the hover
        // goes first); one asked by the pointer finishes, so a moving pointer still gets
        // pictures. The rest of the queue is replaced
        let asked = wanted.first() == Some(&slot);
        if let Some((n, flag)) = &s.flying
            && (!wanted.contains(n) || (s.ahead && asked && *n != slot))
        {
            flag.store(true, Ordering::Relaxed);
        }
        s.queue = wanted
            .into_iter()
            .filter(|n| s.flying.as_ref().is_none_or(|f| f.0 != *n))
            .collect();
        self.seek_next()
    }

    /// A page shows the pictures at these places (none: it closed): they are made one by one.
    pub(super) fn seek_page(&mut self, at: Vec<f32>) -> Task<Msg> {
        if self.seek.page == at {
            return Task::none();
        }
        self.seek.page = at;
        if self.seek.hovering {
            return Task::none(); // (the pointer's place first: these when it leaves)
        }
        self.seek.stop();
        self.seek_page_next()
    }

    fn seek_page_next(&mut self) -> Task<Msg> {
        let Some(duration) = self.duration.filter(|d| *d > 0.0) else {
            return Task::none();
        };
        let s = &mut self.seek;
        if s.page.is_empty() {
            return Task::none();
        }
        if s.cache.is_none() {
            s.cache = lucidra_core::paths::cache_dir();
            s.dead |= s.cache.is_none();
        }
        let mut slots: Vec<u32> = (s.page.iter())
            .map(|at| seek::slot_at(f64::from(*at), duration))
            .collect();
        slots.dedup();
        // (no more than are kept: a longer page would make the same ones over and over)
        slots.truncate(KEPT);
        slots.retain(|n| !s.failed.contains(n) && !s.ready.iter().any(|r| r.slot == *n));
        s.queue = slots.into();
        if s.dead || self.failure.is_some() || self.online() {
            return Task::none();
        }
        self.seek_next()
    }

    /// Starts the next slot if nothing is being made.
    fn seek_next(&mut self) -> Task<Msg> {
        let (Some(path), Some(duration)) = (self.path.clone(), self.duration) else {
            return Task::none();
        };
        let s = &mut self.seek;
        if s.flying.is_some() || s.dead {
            return Task::none();
        }
        let Some(slot) = s.queue.pop_front() else {
            return Task::none();
        };
        let Some(cache) = s.cache.clone() else {
            return Task::none();
        };
        if s.token == 0 {
            s.token = NEXT_TOKEN.fetch_add(1, Ordering::Relaxed);
        }
        let flag = Arc::new(AtomicBool::new(false));
        s.flying = Some((slot, flag.clone()));
        s.ahead = slot != s.pointer;
        let (token, id, source) = (s.token, s.id, s.source);
        let secs = seek::time_of(slot, duration);
        Task::future(async move {
            // (a thread that could not start, or died: a failure, never a grab in flight for ever)
            let made = crate::jobs::blocking("lucidra-seek-thumb", move || {
                make(&cache, &path, token, id, slot, secs, source, &flag)
            })
            .await;
            Msg::SeekThumb(or_failed(made, token, slot, id))
        })
    }

    /// A job finished.
    pub(super) fn seek_made(&mut self, made: Made) -> Task<Msg> {
        let s = &mut self.seek;
        if made.token != s.token {
            return Task::none(); // an earlier film's
        }
        s.flying = None;
        s.id = s.id.or(made.id);
        let later = matches!(made.outcome, Outcome::Later);
        match made.outcome {
            Outcome::Ready(handle, aspect) => {
                s.strikes = 0;
                let (handle, aspect) = turned(handle, aspect, s.turns);
                s.keep(made.slot, handle, aspect);
            }
            Outcome::Later => {}
            // (strikes only while the film has given nothing: a long gap between keyframes
            // must not end the previews of the places near one)
            Outcome::TooSlow if !s.ready.is_empty() => {
                s.failed.insert(made.slot);
            }
            Outcome::Failed | Outcome::TooSlow => {
                s.failed.insert(made.slot);
                s.strikes += 1;
                if s.strikes >= STRIKES {
                    s.dead = true;
                }
            }
            Outcome::NoLibrary => s.dead = true,
        }
        match (s.hovering, s.page.is_empty()) {
            (false, true) => Task::none(),
            // (one that has to wait is asked for after the others, not again at once)
            (false, false) if !later => self.seek_page_next(),
            _ => self.seek_next(),
        }
    }

    /// The picture of the place `at` s itself, when it is made.
    pub fn seek_picture(&self, at: f32) -> Option<Handle> {
        let d = self.duration.filter(|d| *d > 0.0)?;
        let slot = seek::slot_at(f64::from(at), d);
        (self.seek.ready.iter().find(|r| r.slot == slot)).map(|r| r.handle.clone())
    }

    /// The preview for the card at `at` s: that slot's, else the nearest made, else none.
    pub fn seek_thumb(&self, at: f32) -> Option<(Handle, f32)> {
        let d = self.duration.filter(|d| *d > 0.0)?;
        self.seek.nearest(seek::slot_at(f64::from(at), d))
    }
}

/// The job's answer, or a failure when its thread never gave one.
fn or_failed(made: Option<Made>, token: u64, slot: u32, id: Option<Id>) -> Made {
    made.unwrap_or(Made {
        token,
        slot,
        id,
        outcome: Outcome::Failed,
    })
}

/// The job: the cached preview, else a frame from the helper, shrunk, cached and decoded.
#[allow(clippy::too_many_arguments)]
pub fn make(
    cache: &Path,
    film: &Path,
    token: u64,
    id: Option<Id>,
    slot: u32,
    secs: f64,
    source: FrameFn,
    stop: &AtomicBool,
) -> Made {
    let done = |id, outcome| Made {
        token,
        slot,
        id,
        outcome,
    };
    let id = match id.map(Ok).unwrap_or_else(|| seek::film_id(film)) {
        Ok(id) => id,
        Err(_) => return done(None, Outcome::Failed),
    };
    let ready = |rgba: lucidra_media::image::Rgba| {
        let aspect = rgba.width as f32 / rgba.height.max(1) as f32;
        Outcome::Ready(
            lucidra_kit::upload::handle(rgba.width, rgba.height, rgba.pixels),
            aspect,
        )
    };
    if let Some(rgba) = seek::read(cache, &id, secs) {
        return done(Some(id), ready(rgba));
    }
    let cancelled = || stop.load(Ordering::Relaxed);
    let jpeg = match source(film, &thumbs::scratch(cache), secs, &cancelled) {
        Ok(jpeg) => jpeg,
        Err(Fail::Cancelled | Fail::Stuck) => return done(Some(id), Outcome::Later),
        Err(Fail::NoLibrary) => return done(Some(id), Outcome::NoLibrary),
        Err(Fail::Timeout) => return done(Some(id), Outcome::TooSlow),
        Err(_) => return done(Some(id), Outcome::Failed),
    };
    let Some((rgba, bytes)) = seek::make(jpeg) else {
        return done(Some(id), Outcome::Failed);
    };
    // (not kept on a full disk: the preview is still shown)
    let _ = seek::store(cache, &id, secs, &bytes);
    done(Some(id), ready(rgba))
}

#[cfg(test)]
#[path = "seek_tests.rs"]
mod tests;
