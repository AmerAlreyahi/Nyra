// SPDX-License-Identifier: GPL-3.0-or-later
//! libmpv as the [`VideoEngine`] (ADR 0012): the one runtime-loaded libmpv (ADR 0010 §2), a video
//! instance of its own (`vo=libmpv`), mpv's software renderer on a render thread, the frames
//! handed to the app through [`Frames`].
//!
//! Threads (all made on the first video open, none before):
//! - the caller's (any): every call is an mpv *async* call that queues and returns;
//! - the event thread: owns `mpv_wait_event`, blocks while nothing plays (ADR 0010 §4);
//! - the render thread: owns the render context; sleeps on [`Frames`]' condvar until mpv's update
//!   callback or a new target size wakes it, renders `rgb0` into the back of two reused buffers
//!   and swaps it in (no allocation per frame), then wakes the app once.
//!
//! Shutdown (drop): a reaper thread stops and joins the render thread, frees the render context,
//! asks mpv to quit, joins the event thread and frees the handle; the UI thread never waits.
//!
//! Each file passes mpv's `on_load` hook on the event thread first ([`on_load`]): only a regular
//! file is opened (a pipe or a folder would block mpv or play as a playlist), and the subtitles
//! named like the film are found there (a bounded list, AC-VIDEO-7).
use std::ffi::{CStr, CString, OsStr, c_char, c_int, c_void};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use super::{Asked, Client, Error, c_path, cstring, ffi, library, path_c, to_next_second};
use crate::video::{
    Frame, Frames, SUBTITLE_EXTENSIONS, Track, TrackKind, VideoEngine, VideoEvent, VideoOptions,
    fit, hwdec_value,
};

/// The subtitle folder beside the film (AC-VIDEO-7), matched in any case.
const SUB_DIRS: &[&str] = &["Subs"];
/// At most this many subtitle files load with a film (a Blu-ray rip has a dozen or two).
// ponytail: the first 32 by name; rank by the UI language once Settings has subtitle languages.
pub const MAX_SUBTITLES: usize = 32;
/// A text subtitle larger than this is not auto-loaded (mpv parses all of it before the first
/// frame: ~40 ms per MB); picture subtitles (`.sup`, `.sub` / `.idx`) are larger by nature.
pub const MAX_TEXT_SUBTITLE: u64 = 16 << 20;
pub const MAX_PICTURE_SUBTITLE: u64 = 256 << 20;
/// Engines alive at once (the one playing and one still closing): a new one waits for an older
/// one's reaper (rapid open / Esc cycles never pile engines up).
pub const MAX_LIVE: usize = 2;
/// How long a new engine waits for that before it gives up (the error card's Retry).
const LIVE_WAIT: Duration = Duration::from_secs(10);
/// A frame not taken for this long: the window does not draw (minimised); renders shrink to
/// 2 × 2 (mpv still wants every frame rendered, or its output waits 200 ms per frame).
const UNSEEN_AFTER: Duration = Duration::from_millis(250);

/// What the event thread and the callers share.
struct Shared {
    want_position: bool,
    paused: bool,
    /// A file is loaded (between its `FILE_LOADED` and its `END_FILE`).
    loaded: bool,
    replies: u64,
    /// The latest load, until mpv reports it loaded or failed.
    load: Option<Asked>,
    /// What mpv plays now (entry id and path).
    current: Option<(i64, PathBuf)>,
    /// The entry of the last `START_FILE`.
    starting: Option<i64>,
}

struct Core {
    client: Client,
    shared: Mutex<Shared>,
    frames: Arc<Frames>,
}

impl std::ops::Deref for Core {
    type Target = Client;
    fn deref(&self) -> &Client {
        &self.client
    }
}

impl Core {
    fn shared(&self) -> std::sync::MutexGuard<'_, Shared> {
        self.shared.lock().unwrap_or_else(|e| e.into_inner())
    }
}

/// The render context, owned by the render thread while it runs, then freed by the owner.
#[derive(Clone, Copy)]
struct Ctx(*mut ffi::mpv_render_context);
// SAFETY: the render API may be used from any one thread at a time; the render thread is the
// only user until it is joined, then the owner frees it.
unsafe impl Send for Ctx {}

type OnEvent = Arc<dyn Fn(VideoEvent) + Send + Sync>;

/// Video engines alive (made, not yet freed by their reaper).
static LIVE: Mutex<usize> = Mutex::new(0);
static FREED: Condvar = Condvar::new();

/// One of the [`MAX_LIVE`] engine places, held until the engine is freed.
struct Live;

impl Live {
    /// Waits (on the engine's worker thread, never the UI's) until fewer than `max` engines
    /// are alive, for at most `wait`.
    fn take(max: usize, wait: Duration) -> Option<Live> {
        let live = LIVE.lock().unwrap_or_else(|e| e.into_inner());
        let (mut live, timeout) = FREED
            .wait_timeout_while(live, wait, |n| *n >= max)
            .unwrap_or_else(|e| e.into_inner());
        if timeout.timed_out() && *live >= max {
            return None;
        }
        *live += 1;
        Some(Live)
    }
}

impl Drop for Live {
    fn drop(&mut self) {
        let mut live = LIVE.lock().unwrap_or_else(|e| e.into_inner());
        *live = live.saturating_sub(1);
        FREED.notify_all();
    }
}

/// The mpv video engine.
pub struct VideoMpv {
    core: Arc<Core>,
    api: &'static ffi::VideoApi,
    ctx: Ctx,
    /// The `Arc<Frames>` handed to mpv's update callback (released after the context is freed).
    callback: *const Frames,
    events: Option<JoinHandle<()>>,
    render: Option<JoinHandle<()>>,
    /// This engine's place among the live ones (given back once it is freed).
    live: Option<Live>,
}

// SAFETY: `ctx` and `callback` are only touched at shutdown, after the threads that use them
// ended; the rest is `Send + Sync` already.
unsafe impl Send for VideoMpv {}
unsafe impl Sync for VideoMpv {}

/// mpv's update callback: wakes the render thread (it must not call mpv here).
unsafe extern "C" fn on_update(data: *mut c_void) {
    // SAFETY: `data` is the `Arc<Frames>` raw pointer kept alive until the context is freed.
    let frames = unsafe { &*(data as *const Frames) };
    frames.mpv_update();
}

impl VideoMpv {
    /// Starts mpv for video (blocking for its initialisation, ~20–60 ms: call it off the UI
    /// thread), its render context and its two threads; `on_event` gets every [`VideoEvent`].
    pub fn new(
        options: &VideoOptions,
        on_event: impl Fn(VideoEvent) + Send + Sync + 'static,
    ) -> Result<VideoMpv, Error> {
        let lib = library()?;
        let api = lib.video.as_ref().ok_or_else(|| {
            Error::TooOld(format!(
                "API {}.{} without the render API (mpv_render_context_*, mpv_hook_*)",
                lib.api.0, lib.api.1
            ))
        })?;
        let live = Live::take(MAX_LIVE, LIVE_WAIT)
            .ok_or_else(|| Error::Init("the previous video is still closing".into()))?;
        // SAFETY: mpv_create has no preconditions; NULL means it failed.
        let handle = unsafe { (lib.create)() };
        if handle.is_null() {
            return Err(Error::Init("mpv_create returned nothing".into()));
        }
        let frames = Frames::new();
        let core = Arc::new(Core {
            client: Client { lib, handle },
            shared: Mutex::new(Shared {
                want_position: false,
                paused: false,
                loaded: false,
                replies: 0,
                load: None,
                current: None,
                starting: None,
            }),
            frames: frames.clone(),
        });
        let yes_no = |on: bool| CString::from(if on { c"yes" } else { c"no" });
        let mut opts: Vec<(&CStr, CString)> = vec![
            // frames through the render API (ADR 0012 §4); no window of mpv's own
            (c"vo", c"libmpv".into()),
            (c"hwdec", cstring(hwdec_value(options.hwdec))),
            (c"ytdl", c"no".into()),
            // a playlist or EDL file named like a film is not followed: it could point at a URL
            // and turn a local file into a network request (AGENTS.md rule 4); it fails instead
            (c"access-references", c"no".into()),
            (c"config", c"no".into()),
            (c"load-scripts", c"no".into()),
            (c"input-default-bindings", c"no".into()),
            (c"input-vo-keyboard", c"no".into()),
            (c"terminal", c"no".into()),
            (c"idle", c"yes".into()),
            // the last frame stays at the end (Replay), `eof-reached` says it ended
            (c"keep-open", c"yes".into()),
            (c"osd-level", c"0".into()),
            (c"osd-bar", c"no".into()),
            (c"stop-screensaver", c"no".into()),
            (c"audio-client-name", c"Lucidra".into()),
            (c"volume-max", c"100".into()),
            (c"volume", cstring(&options.volume.min(100).to_string())),
            (c"mute", yes_no(options.muted)),
            // subtitles named like the film beside it or in Subs/ are found by `on_load`
            // (AC-VIDEO-7, a bounded list); nothing else looked up or loaded: no audio or cover
            // files, no stats / console, no profiles
            (c"sub-auto", c"no".into()),
            (c"audio-file-auto", c"no".into()),
            (c"cover-art-auto", c"no".into()),
            (c"load-stats-overlay", c"no".into()),
            (c"load-osd-console", c"no".into()),
            (c"load-auto-profiles", c"no".into()),
        ];
        if let Some(ao) = &options.audio_out {
            opts.push((c"ao", cstring(ao)));
        }
        for (name, value) in &opts {
            // SAFETY: valid C strings; before initialisation, as the API requires.
            unsafe { (lib.set_option_string)(handle, name.as_ptr(), value.as_ptr()) };
        }
        let fail = |why: String| {
            // SAFETY: the handle is ours and no other thread uses it yet.
            unsafe { (lib.terminate_destroy)(handle) };
            Err(Error::Init(why))
        };
        // SAFETY: called once on a created handle.
        let r = unsafe { (lib.initialize)(handle) };
        if r < 0 {
            return fail(core.error_text(r));
        }
        // every file passes `on_load` first (regular files only, the bounded subtitle list):
        // without the hook nothing would guard mpv's open, so no engine
        // SAFETY: a live, initialised handle; the hook's reply id is unused (0).
        let r = unsafe { (api.hook_add)(handle, 0, c"on_load".as_ptr(), 0) };
        if r < 0 {
            return fail(format!("on_load hook: {}", core.error_text(r)));
        }
        // the software render context (before any file loads)
        let mut ctx: *mut ffi::mpv_render_context = std::ptr::null_mut();
        let mut params = [
            ffi::mpv_render_param {
                kind: ffi::RENDER_PARAM_API_TYPE,
                data: c"sw".as_ptr() as *mut c_void,
            },
            ffi::mpv_render_param {
                kind: ffi::RENDER_PARAM_INVALID,
                data: std::ptr::null_mut(),
            },
        ];
        // SAFETY: `params` is INVALID-terminated; `ctx` receives the new context.
        let r = unsafe { (api.render_create)(&mut ctx, handle, params.as_mut_ptr()) };
        if r < 0 || ctx.is_null() {
            return fail(format!("render context: {}", core.error_text(r)));
        }
        let callback = Arc::into_raw(frames.clone());
        // SAFETY: a live context; `callback` stays valid until the context is freed (drop).
        unsafe { (api.render_set_update_callback)(ctx, Some(on_update), callback as *mut c_void) };
        // SAFETY: valid names; observation ids 1–7.
        unsafe {
            (lib.observe_property)(handle, 1, c"pause".as_ptr(), ffi::FORMAT_FLAG);
            (lib.observe_property)(handle, 2, c"duration".as_ptr(), ffi::FORMAT_DOUBLE);
            (lib.observe_property)(handle, 3, c"eof-reached".as_ptr(), ffi::FORMAT_FLAG);
            (lib.observe_property)(handle, 4, c"speed".as_ptr(), ffi::FORMAT_DOUBLE);
            (lib.observe_property)(handle, 5, c"track-list".as_ptr(), ffi::FORMAT_NODE);
            (lib.observe_property)(handle, 6, c"dwidth".as_ptr(), ffi::FORMAT_INT64);
            (lib.observe_property)(handle, 7, c"dheight".as_ptr(), ffi::FORMAT_INT64);
        }
        let on_event: OnEvent = Arc::new(on_event);
        let mut engine = VideoMpv {
            core,
            api,
            ctx: Ctx(ctx),
            callback,
            events: None,
            render: None,
            live: Some(live),
        };
        let render = {
            let (frames, on_event, ctx) = (frames.clone(), on_event.clone(), engine.ctx);
            std::thread::Builder::new()
                .name("lucidra-video-render".into())
                .spawn(move || render_loop(api, ctx, &frames, &*on_event))
        };
        match render {
            Ok(t) => engine.render = Some(t),
            Err(e) => {
                engine.free_render();
                return fail(e.to_string());
            }
        }
        let events = {
            let core = engine.core.clone();
            std::thread::Builder::new()
                .name("lucidra-video-events".into())
                .spawn(move || events(&core, api, &*on_event))
        };
        match events {
            Ok(t) => engine.events = Some(t),
            Err(e) => {
                engine.free_render();
                return fail(e.to_string());
            }
        }
        Ok(engine)
    }

    /// Stops the render thread and frees the render context (it must go before the handle).
    fn free_render(&mut self) {
        self.core.frames.stop();
        if let Some(t) = self.render.take() {
            let _ = t.join();
        }
        if !self.ctx.0.is_null() {
            let api = self.api;
            // SAFETY: the render thread has ended; the callback is cleared before the free, and
            // its `Arc` released after it.
            unsafe {
                (api.render_set_update_callback)(self.ctx.0, None, std::ptr::null_mut());
                (api.render_free)(self.ctx.0);
            }
            self.ctx = Ctx(std::ptr::null_mut());
        }
        if !self.callback.is_null() {
            // SAFETY: the pointer came from `Arc::into_raw` and mpv no longer holds it.
            drop(unsafe { Arc::from_raw(self.callback) });
            self.callback = std::ptr::null();
        }
    }

    /// Stops everything and frees mpv, blocking until it is done (tests, `--self-test-video`,
    /// app exit). Dropping a [`VideoMpv`] does the same on a reaper thread.
    pub fn shutdown(mut self) {
        let events = self.events.take();
        self.finish(events);
    }

    /// Frees the render context, quits mpv, waits for the event thread, frees the handle, then
    /// gives the memory glibc keeps back to the system and the engine's live place back.
    fn finish(&mut self, events: Option<JoinHandle<()>>) {
        self.free_render();
        self.core.command(&[c"quit"]);
        if let Some(t) = events {
            let _ = t.join();
        }
        // SAFETY: both threads have ended; nothing else uses the handle.
        unsafe { (self.core.lib.terminate_destroy)(self.core.handle) };
        crate::trim_heap();
        self.live = None;
    }
}

/// What a dropped engine still has to free: done on the reaper thread, or — when that thread
/// cannot be made — by this value's own drop, where the engine was dropped.
struct Reap {
    rest: VideoMpv,
    events: Option<JoinHandle<()>>,
}

impl Drop for Reap {
    fn drop(&mut self) {
        let events = self.events.take();
        self.rest.finish(events);
    }
}

impl Drop for VideoMpv {
    fn drop(&mut self) {
        let Some(events) = self.events.take() else {
            return; // shut down already (or the reaper's own copy)
        };
        // a load still opening (a big subtitle, a slow drive) is abandoned at once
        self.core.command(&[c"stop"]);
        let reap = Reap {
            rest: VideoMpv {
                core: self.core.clone(),
                api: self.api,
                ctx: self.ctx,
                callback: self.callback,
                events: None,
                render: self.render.take(),
                live: self.live.take(),
            },
            events: Some(events),
        };
        self.ctx = Ctx(std::ptr::null_mut());
        self.callback = std::ptr::null();
        // (if the thread cannot be made, the closure and `reap` with it drop here: freed inline)
        let _ = std::thread::Builder::new()
            .name("lucidra-video-reaper".into())
            .spawn(move || drop(reap));
    }
}

impl VideoEngine for VideoMpv {
    fn load(&self, path: &Path, start: f64, paused: bool) {
        let p = path_c(path);
        let reply = {
            let mut s = self.core.shared();
            s.replies += 1;
            s.load = Some(Asked {
                reply: s.replies,
                path: p.clone(),
                file: path.to_path_buf(),
                id: None,
                replied: false,
                start: if start.is_finite() {
                    start.max(0.0)
                } else {
                    0.0
                },
            });
            s.replies
        };
        self.core.frames.begin_load();
        self.core.set_flag(c"pause", paused);
        self.core
            .command_with(reply, &[c"loadfile", &p, c"replace"]);
    }

    fn set_paused(&self, paused: bool) {
        self.core.set_flag(c"pause", paused);
    }

    fn seek(&self, secs: f64, exact: bool) {
        if !secs.is_finite() {
            return;
        }
        let to = cstring(&format!("{:.3}", secs.max(0.0)));
        let how = match exact {
            true => c"absolute+exact",
            false => c"absolute+keyframes",
        };
        self.core.command(&[c"seek", &to, how]);
    }

    fn frame_step(&self, forward: bool) {
        self.core.command(&[match forward {
            true => c"frame-step",
            false => c"frame-back-step",
        }]);
    }

    fn set_speed(&self, speed: f64) {
        if speed.is_finite() {
            self.core.set_double(c"speed", speed.clamp(0.25, 4.0));
        }
    }

    fn set_volume(&self, percent: u8) {
        self.core.set_double(c"volume", f64::from(percent.min(100)));
    }

    fn set_muted(&self, muted: bool) {
        self.core.set_flag(c"mute", muted);
    }

    fn set_audio(&self, id: Option<i64>) {
        self.core.set_string(c"aid", &track_value(id));
    }

    fn set_subtitle(&self, id: Option<i64>) {
        self.core.set_string(c"sid", &track_value(id));
    }

    fn add_subtitle(&self, path: &Path) {
        self.core.command(&[c"sub-add", &path_c(path), c"select"]);
    }

    fn set_hwdec(&self, on: bool) {
        self.core.set_string(c"hwdec", &cstring(hwdec_value(on)));
    }

    fn set_subtitle_position(&self, percent: u32) {
        // (`sub-pos` applies at once; `sub-margin-y` is baked into a text track's style when it
        // loads, so changing it later moves nothing)
        self.core
            .set_string(c"sub-pos", &cstring(&percent.min(100).to_string()));
    }

    fn want_position(&self, wanted: bool) {
        let changed = {
            let mut s = self.core.shared();
            std::mem::replace(&mut s.want_position, wanted) != wanted
        };
        if changed {
            // SAFETY: a live handle.
            unsafe { (self.core.lib.wakeup)(self.core.handle) };
        }
    }

    fn stop(&self) {
        self.core.shared().load = None;
        self.core.command(&[c"stop"]);
    }

    fn frames(&self) -> Arc<Frames> {
        self.core.frames.clone()
    }
}

/// `aid` / `sid` for a track id (`no`: none).
fn track_value(id: Option<i64>) -> CString {
    match id {
        Some(i) => cstring(&i.to_string()),
        None => c"no".into(),
    }
}

/// The render thread (ADR 0012 §4): sleeps until mpv has a frame or the target size changed,
/// renders the video fitted into the target into the back buffer, swaps it in, wakes the app.
fn render_loop(api: &ffi::VideoApi, ctx: Ctx, frames: &Frames, on_event: &dyn Fn(VideoEvent)) {
    let mut back = Frame::default();
    // (the frame rendered while the window does not draw: 2 × 2, never published)
    let mut unseen = Frame::default();
    let mut woke: Option<Instant> = None;
    while let Some(resized) = frames.wait() {
        // SAFETY: a live context, used by this thread only.
        let flags = unsafe { (api.render_update)(ctx.0) };
        // a new frame; or the surface resized while a video shows (the frame again, at the new
        // size); never before the first frame (that would publish a black one)
        let has_video = frames.video().0 > 0;
        if flags & ffi::RENDER_UPDATE_FRAME == 0 && !(resized && has_video) {
            continue;
        }
        // nobody took the last frame for a while (minimised): mpv still needs this one
        // rendered, but at 2 × 2 the colour conversion costs nothing
        if frames.waiting() && woke.is_some_and(|t| t.elapsed() >= UNSEEN_AFTER) {
            unseen.reserve(2, 2);
            render(api, ctx, &mut unseen);
            // (the first take after this asks for the current frame again, full size)
            frames.mark_unseen();
            continue;
        }
        // the app asked for fewer frames (the floating player's card, a hidden window): this
        // one is rendered (mpv needs it taken) at 2 × 2 and not published
        if crate::video::throttled(woke, Instant::now(), frames.gap()) {
            unseen.reserve(2, 2);
            render(api, ctx, &mut unseen);
            continue;
        }
        // (mpv's first frame can come before its size reaches the event thread: render it at
        // the surface's size, letterboxed by mpv, rather than skip it — a skipped frame stalls
        // mpv's start by ~200 ms)
        let (w, h) = fit(frames.video(), frames.target()).unwrap_or(match frames.target() {
            (0, _) | (_, 0) => (1280, 720),
            t => t,
        });
        back.reserve(w, h);
        if !render(api, ctx, &mut back) {
            continue;
        }
        if frames.publish(&mut back) {
            woke = Some(Instant::now());
            on_event(VideoEvent::Frame);
        }
    }
}

/// mpv's software render of the current frame into `into` (its size and stride); `false` when
/// mpv refused.
fn render(api: &ffi::VideoApi, ctx: Ctx, back: &mut Frame) -> bool {
    {
        let (w, h) = (back.width, back.height);
        let mut size: [c_int; 2] = [w as c_int, h as c_int];
        let mut stride: usize = back.stride;
        let mut params = [
            ffi::mpv_render_param {
                kind: ffi::RENDER_PARAM_SW_SIZE,
                data: size.as_mut_ptr().cast(),
            },
            ffi::mpv_render_param {
                kind: ffi::RENDER_PARAM_SW_FORMAT,
                data: c"rgb0".as_ptr() as *mut c_void,
            },
            ffi::mpv_render_param {
                kind: ffi::RENDER_PARAM_SW_STRIDE,
                data: (&raw mut stride).cast(),
            },
            ffi::mpv_render_param {
                kind: ffi::RENDER_PARAM_SW_POINTER,
                data: back.data.as_mut_ptr().cast(),
            },
            ffi::mpv_render_param {
                kind: ffi::RENDER_PARAM_INVALID,
                data: std::ptr::null_mut(),
            },
        ];
        // SAFETY: the buffer holds `stride × h` bytes (Frame::reserve); the params outlive the
        // call; mpv writes only inside the buffer.
        let r = unsafe { (api.render)(ctx.0, params.as_mut_ptr()) };
        r >= 0
    }
}

/// Continues a running mpv hook when dropped.
struct Continue<'a> {
    core: &'a Core,
    api: &'a ffi::VideoApi,
    id: u64,
}

impl Drop for Continue<'_> {
    fn drop(&mut self) {
        // SAFETY: a live handle; the id of the hook that is running.
        unsafe { (self.api.hook_continue)(self.core.handle, self.id) };
    }
}

/// Why a file is not handed to mpv, if it is not (event thread; reads the file's metadata and,
/// for `.ts`, its first packets).
pub fn refuse(path: &Path) -> Option<&'static str> {
    // (a file that is not there: mpv says so in its own words)
    let meta = std::fs::metadata(path).ok()?;
    if !meta.is_file() {
        // a pipe would block mpv's open forever; a folder would play as a playlist
        return Some("not a regular file (a folder, a pipe or a device)");
    }
    let ts = path
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("ts"));
    if ts && !is_transport_stream(path) {
        // `.ts` is also TypeScript: only an MPEG transport stream goes to mpv
        return Some("not an MPEG transport stream (a .ts that is not a video)");
    }
    None
}

/// An MPEG transport stream: the 0x47 sync byte twice, one packet (188 or 192 bytes) apart, in
/// its first packets (a recording may start mid-packet).
pub fn is_transport_stream(path: &Path) -> bool {
    use std::io::Read;
    let mut head = [0u8; 192 * 3];
    let mut n = 0;
    if let Ok(mut f) = std::fs::File::open(path) {
        while n < head.len() {
            match f.read(&mut head[n..]) {
                Ok(0) | Err(_) => break,
                Ok(k) => n += k,
            }
        }
    }
    let head = &head[..n];
    // 188-byte packets (broadcast `.ts`), or 192 (`.m2ts`-style, a 4-byte time code first)
    [188usize, 192].into_iter().any(|p| {
        (0..p).any(|i| {
            i + p < n
                && head[i] == 0x47
                && head[i + p] == 0x47
                && head.get(i + 2 * p).is_none_or(|&b| b == 0x47)
        })
    })
}

/// The subtitle files that load with `film` (AC-VIDEO-7): `film.srt`, `film.<anything>.srt` (and
/// the other subtitle extensions; the name's case aside, as mpv's `sub-auto` matched) beside it or
/// in a `Subs/` folder there (any case: `subs/`, `SUBS/`); regular files under the size caps;
/// sorted by name, at most [`MAX_SUBTITLES`]. Each folder is read once, from its parent's listing,
/// so a case-insensitive file system (NTFS, APFS) never lists a folder twice.
pub fn subtitles_for(film: &Path) -> Vec<PathBuf> {
    let (Some(dir), Some(stem)) = (film.parent(), film.file_stem()) else {
        return Vec::new();
    };
    let mut prefix = stem.as_encoded_bytes().to_vec();
    prefix.push(b'.');
    let mut out = Vec::new();
    let mut sub_dirs = Vec::new();
    collect(dir, &prefix, &mut out, Some(&mut sub_dirs));
    sub_dirs.sort();
    for d in sub_dirs {
        if out.len() >= MAX_SUBTITLES {
            break;
        }
        collect(&d, &prefix, &mut out, None);
    }
    out.truncate(MAX_SUBTITLES);
    out
}

/// The matching subtitle files of one folder, sorted, appended to `out`; with `sub_dirs`, also
/// its `Subs/` folders (any case).
fn collect(
    dir: &Path,
    prefix: &[u8],
    out: &mut Vec<PathBuf>,
    mut sub_dirs: Option<&mut Vec<PathBuf>>,
) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let mut here = Vec::new();
    for e in entries.flatten() {
        let name = e.file_name();
        if let Some(dirs) = sub_dirs.as_deref_mut()
            && SUB_DIRS.iter().any(|d| name.eq_ignore_ascii_case(d))
        {
            if std::fs::metadata(e.path()).is_ok_and(|m| m.is_dir()) {
                dirs.push(e.path());
            }
            continue;
        }
        let bytes = name.as_encoded_bytes();
        if bytes.len() <= prefix.len() || !bytes[..prefix.len()].eq_ignore_ascii_case(prefix) {
            continue;
        }
        let Some(ext) = Path::new(&name).extension().and_then(OsStr::to_str) else {
            continue;
        };
        let ext = ext.to_ascii_lowercase();
        if !SUBTITLE_EXTENSIONS.contains(&ext.as_str()) {
            continue;
        }
        let cap = match ext.as_str() {
            "sup" | "sub" | "idx" => MAX_PICTURE_SUBTITLE,
            _ => MAX_TEXT_SUBTITLE,
        };
        // (metadata follows a link: a link loop or a dangling link is skipped)
        match std::fs::metadata(e.path()) {
            Ok(m) if m.is_file() && m.len() <= cap => here.push(e.path()),
            _ => {}
        }
    }
    here.sort();
    out.extend(here);
}

/// mpv's `on_load` hook (event thread, mpv waits): a file that must not be opened is pointed at
/// nothing and reported failed at once; else the subtitles named like it are set as its
/// `sub-files` (instead of mpv's `sub-auto`, which loads every match, however many or large).
fn on_load(core: &Core, api: &ffi::VideoApi, on_event: &dyn Fn(VideoEvent)) {
    let Some(name) = core.get_string(c"stream-open-filename") else {
        return;
    };
    let path = c_path(&name);
    if let Some(why) = refuse(&path) {
        // (an unknown protocol fails at once, without touching the disk or the network)
        let nothing = c"lucidra-refused://";
        let mut p = nothing.as_ptr();
        // SAFETY: STRING data is a pointer to a `char *`; writable during on_load.
        unsafe {
            (api.set_property)(
                core.handle,
                c"stream-open-filename".as_ptr(),
                ffi::FORMAT_STRING,
                (&raw mut p).cast::<c_void>(),
            )
        };
        let mut s = core.shared();
        let id = s.starting;
        if let Some(l) = s.load.clone().filter(|l| l.is(id) || l.path == name) {
            s.load = None;
            drop(s);
            on_event(VideoEvent::Failed {
                path: l.file.clone(),
                message: why.to_string(),
            });
        }
        return;
    }
    let subs = subtitles_for(&path);
    if subs.is_empty() {
        return;
    }
    let names: Vec<CString> = subs.iter().map(|p| path_c(p)).collect();
    let mut values: Vec<ffi::mpv_node> = names
        .iter()
        .map(|n| ffi::mpv_node {
            u: ffi::mpv_node_value {
                string: n.as_ptr() as *mut c_char,
            },
            format: ffi::FORMAT_STRING,
        })
        .collect();
    let mut list = ffi::mpv_node_list {
        num: values.len() as c_int,
        values: values.as_mut_ptr(),
        keys: std::ptr::null_mut(),
    };
    let mut node = ffi::mpv_node {
        u: ffi::mpv_node_value {
            list: &raw mut list,
        },
        format: ffi::FORMAT_NODE_ARRAY,
    };
    // SAFETY: a NODE_ARRAY of strings that outlive the call (mpv copies them); per-file options
    // may be set during on_load.
    unsafe {
        (api.set_property)(
            core.handle,
            c"file-local-options/sub-files".as_ptr(),
            ffi::FORMAT_NODE,
            (&raw mut node).cast::<c_void>(),
        )
    };
}

/// mpv's `track-list` node as [`Track`]s (video tracks included; the app shows audio and subs).
///
/// # Safety
/// `node` must be a node mpv handed over (valid during this call).
unsafe fn tracks(node: &ffi::mpv_node) -> Vec<Track> {
    let mut out = Vec::new();
    // SAFETY: forwarded: every node read here is part of `node`.
    unsafe {
        for t in ffi::node_items(node) {
            let get = |k: &CStr| ffi::node_get(t, k);
            let kind = match get(c"type").and_then(|n| ffi::node_str(n)).as_deref() {
                Some("video") => TrackKind::Video,
                Some("audio") => TrackKind::Audio,
                Some("sub") => TrackKind::Subtitle,
                _ => continue,
            };
            let Some(id) = get(c"id").and_then(|n| ffi::node_i64(n)) else {
                continue;
            };
            let channels = get(c"demux-channel-count")
                .and_then(|n| ffi::node_i64(n))
                .or_else(|| get(c"audio-channels").and_then(|n| ffi::node_i64(n)));
            out.push(Track {
                kind,
                id,
                title: get(c"title").and_then(|n| ffi::node_str(n)),
                lang: get(c"lang").and_then(|n| ffi::node_str(n)),
                codec: get(c"codec").and_then(|n| ffi::node_str(n)),
                channels,
                external: get(c"external")
                    .and_then(|n| ffi::node_flag(n))
                    .unwrap_or(false),
                selected: get(c"selected")
                    .and_then(|n| ffi::node_flag(n))
                    .unwrap_or(false),
            });
        }
    }
    out
}

/// The event thread: mpv's events as [`VideoEvent`]s; while playing and wanted, the position
/// when its whole second changes. Blocks while paused or idle (no timer).
fn events(core: &Core, api: &ffi::VideoApi, on_event: &dyn Fn(VideoEvent)) {
    let mut next_position: Option<Instant> = None;
    let (mut dw, mut dh) = (0u32, 0u32);
    loop {
        let (playing, wanted) = {
            let s = core.shared();
            (s.loaded && !s.paused, s.want_position)
        };
        if !(playing && wanted) {
            next_position = None;
        }
        let timeout = match (playing && wanted, next_position) {
            (true, Some(t)) => t.saturating_duration_since(Instant::now()).as_secs_f64(),
            (true, None) => 0.0,
            _ => -1.0,
        };
        // SAFETY: the handle lives until this thread has ended (see `VideoMpv`).
        let ev = unsafe { &*(core.lib.wait_event)(core.handle, timeout) };
        match ev.event_id {
            ffi::EVENT_SHUTDOWN => return,
            ffi::EVENT_HOOK if !ev.data.is_null() => {
                // SAFETY: HOOK carries an mpv_event_hook; mpv waits until it is continued.
                let id = unsafe { (*(ev.data as *const ffi::mpv_event_hook)).id };
                // (continued by the guard's drop, also if `on_load` panics: mpv never hangs)
                let _go_on = Continue { core, api, id };
                on_load(core, api, on_event);
            }
            ffi::EVENT_COMMAND_REPLY if ev.reply_userdata != 0 => {
                // SAFETY: COMMAND_REPLY carries an mpv_event_command (or NULL on old mpv).
                let id = (!ev.data.is_null())
                    .then(|| unsafe {
                        ffi::node_map_i64(
                            &(*(ev.data as *const ffi::mpv_event_command)).result,
                            c"playlist_entry_id",
                        )
                    })
                    .flatten();
                let mut s = core.shared();
                if let Some(l) = s.load.as_mut().filter(|l| l.reply == ev.reply_userdata) {
                    l.replied = true;
                    l.id = id;
                    if ev.error < 0 {
                        let path = l.file.clone();
                        s.load = None;
                        drop(s);
                        on_event(VideoEvent::Failed {
                            path,
                            message: core.error_text(ev.error),
                        });
                    }
                }
            }
            ffi::EVENT_START_FILE if !ev.data.is_null() => {
                // SAFETY: START_FILE carries an mpv_event_start_file.
                let id =
                    unsafe { (*(ev.data as *const ffi::mpv_event_start_file)).playlist_entry_id };
                let mut s = core.shared();
                s.starting = Some(id);
                if let Some(l) = s.load.as_mut().filter(|l| l.replied && l.id.is_none()) {
                    l.id = Some(id);
                }
            }
            ffi::EVENT_FILE_LOADED => {
                let mut s = core.shared();
                let id = s.starting;
                let Some(l) = s.load.clone().filter(|l| l.is(id)) else {
                    continue; // replaced before it loaded
                };
                s.load = None;
                s.loaded = true;
                s.current = id.map(|i| (i, l.file.clone()));
                drop(s);
                // the new file's frames from here on (its size comes with VIDEO_RECONFIG)
                (dw, dh) = (0, 0);
                core.frames.loaded();
                if l.start > 0.0 {
                    let to = cstring(&format!("{:.3}", l.start));
                    core.command(&[c"seek", &to, c"absolute+exact"]);
                }
                next_position = None;
                on_event(VideoEvent::Loaded {
                    path: l.file.clone(),
                    duration: core.get_double(c"duration"),
                });
            }
            ffi::EVENT_END_FILE if !ev.data.is_null() => {
                // SAFETY: END_FILE carries an mpv_event_end_file.
                let end = unsafe { &*(ev.data as *const ffi::mpv_event_end_file) };
                let id = Some(end.playlist_entry_id);
                let mut s = core.shared();
                let error = end.reason == ffi::END_ERROR;
                let failed = if let Some(l) = s.load.clone().filter(|l| l.is(id)) {
                    // the load ended before it loaded: it could not be opened
                    s.load = None;
                    s.loaded = false;
                    (error || end.reason == ffi::END_EOF).then(|| l.file.clone())
                } else if let Some((_, file)) = s.current.clone().filter(|(c, _)| Some(*c) == id) {
                    s.loaded = false;
                    error.then_some(file)
                } else {
                    None
                };
                drop(s);
                if let Some(path) = failed {
                    on_event(VideoEvent::Failed {
                        path,
                        message: core.error_text(end.error),
                    });
                }
            }
            ffi::EVENT_VIDEO_RECONFIG => {
                // the size now, not at the next property batch (the render thread fits to it)
                if let (Some(w), Some(h)) = (core.get_i64(c"dwidth"), core.get_i64(c"dheight")) {
                    dw = u32::try_from(w).unwrap_or(0);
                    dh = u32::try_from(h).unwrap_or(0);
                    core.frames.set_video(dw, dh);
                }
            }
            ffi::EVENT_PLAYBACK_RESTART => {
                if let Some(t) = core.get_double(c"time-pos") {
                    next_position = Some(Instant::now() + to_next_second(t));
                    on_event(VideoEvent::Position(t.max(0.0)));
                }
            }
            ffi::EVENT_PROPERTY_CHANGE if !ev.data.is_null() => {
                // SAFETY: PROPERTY_CHANGE carries an mpv_event_property; `data` is NULL when the
                // property is unavailable (format NONE).
                let p = unsafe { &*(ev.data as *const ffi::mpv_event_property) };
                if p.data.is_null() {
                    continue;
                }
                match (ev.reply_userdata, p.format) {
                    (1, ffi::FORMAT_FLAG) => {
                        // SAFETY: FLAG data points at an int.
                        let paused = unsafe { *(p.data as *const c_int) } != 0;
                        core.shared().paused = paused;
                        on_event(VideoEvent::Paused(paused));
                        // while paused the position changes only by a seek or a frame step:
                        // watch it then (a few events), never while playing (one per frame)
                        // SAFETY: a live handle; observation id 8.
                        unsafe {
                            match paused {
                                true => (core.lib.observe_property)(
                                    core.handle,
                                    8,
                                    c"time-pos".as_ptr(),
                                    ffi::FORMAT_DOUBLE,
                                ),
                                false => (core.lib.unobserve_property)(core.handle, 8),
                            }
                        };
                    }
                    (2, ffi::FORMAT_DOUBLE) => {
                        // SAFETY: DOUBLE data points at a double.
                        let d = unsafe { *(p.data as *const f64) };
                        if d.is_finite() && d > 0.0 {
                            on_event(VideoEvent::Duration(d));
                        }
                    }
                    (3, ffi::FORMAT_FLAG) => {
                        // SAFETY: FLAG data points at an int.
                        let eof = unsafe { *(p.data as *const c_int) } != 0;
                        if eof && core.shared().loaded {
                            on_event(VideoEvent::Ended);
                        }
                    }
                    (4, ffi::FORMAT_DOUBLE) => {
                        // SAFETY: DOUBLE data points at a double.
                        let v = unsafe { *(p.data as *const f64) };
                        if v.is_finite() {
                            on_event(VideoEvent::Speed(v));
                        }
                    }
                    (5, ffi::FORMAT_NODE) => {
                        // SAFETY: NODE data points at an mpv_node valid during this event.
                        let list = unsafe { tracks(&*(p.data as *const ffi::mpv_node)) };
                        on_event(VideoEvent::Tracks(list));
                    }
                    (8, ffi::FORMAT_DOUBLE) => {
                        // SAFETY: DOUBLE data points at a double.
                        let t = unsafe { *(p.data as *const f64) };
                        if t.is_finite() && core.shared().want_position {
                            on_event(VideoEvent::Position(t.max(0.0)));
                        }
                    }
                    (6 | 7, ffi::FORMAT_INT64) => {
                        // SAFETY: INT64 data points at an int64.
                        let v = unsafe { *(p.data as *const i64) };
                        let v = u32::try_from(v).unwrap_or(0);
                        match ev.reply_userdata {
                            6 => dw = v,
                            _ => dh = v,
                        }
                        core.frames.set_video(dw, dh);
                    }
                    _ => {}
                }
            }
            _ => {}
        }
        let (playing, wanted) = {
            let s = core.shared();
            (s.loaded && !s.paused, s.want_position)
        };
        if playing && wanted {
            let now = Instant::now();
            if next_position.is_none_or(|t| now >= t) {
                // (a failed read waits a second too: never a zero-timeout loop)
                next_position = Some(
                    now + match core.get_double(c"time-pos") {
                        Some(t) => {
                            on_event(VideoEvent::Position(t.max(0.0)));
                            to_next_second(t)
                        }
                        None => Duration::from_secs(1),
                    },
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Breaker 8: rapid open / Esc cycles must not pile engines up — a new engine waits while
    /// `MAX_LIVE` are alive and gets its place once an older one is freed.
    #[test]
    fn breaker8_engine_pile_up_is_bounded() {
        // (its own count: the real engines' tests run in other processes)
        let a = Live::take(MAX_LIVE, Duration::ZERO).expect("first");
        let b = Live::take(MAX_LIVE, Duration::ZERO).expect("second");
        assert!(
            Live::take(MAX_LIVE, Duration::from_millis(20)).is_none(),
            "a third waits, then gives up"
        );
        let waiter = std::thread::spawn(|| Live::take(MAX_LIVE, Duration::from_secs(5)).is_some());
        std::thread::sleep(Duration::from_millis(50));
        drop(a); // an older engine's reaper finished
        assert!(
            waiter.join().unwrap(),
            "the waiting one gets the freed place"
        );
        drop(b);
    }

    #[test]
    fn ac_video_7_subtitles_named_like_the_film_beside_it_and_in_subs() {
        let dir = std::env::temp_dir().join(format!("lucidra-subs-for-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("Subs")).unwrap();
        let film = dir.join("فيلم.mkv");
        for n in [
            "فيلم.srt",
            "فيلم.ar.srt",
            "فيلم.en.forced.ASS",
            "فيلم.txt",
            "other.srt",
        ] {
            std::fs::write(dir.join(n), "1\n").unwrap();
        }
        std::fs::write(dir.join("Subs").join("فيلم.fr.vtt"), "WEBVTT\n").unwrap();
        std::fs::create_dir_all(dir.join("فيلم.dir.srt")).unwrap(); // a folder: skipped
        let names: Vec<String> = subtitles_for(&film)
            .iter()
            .map(|p| {
                let rel = p.strip_prefix(&dir).unwrap().to_string_lossy();
                rel.replace('\\', "/")
            })
            .collect();
        assert_eq!(
            names,
            [
                "فيلم.ar.srt",
                "فيلم.en.forced.ASS",
                "فيلم.srt",
                "Subs/فيلم.fr.vtt"
            ]
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Re-review 8: 192-byte packets (a time code before each sync byte) are a transport stream
    /// too; text is not.
    #[test]
    fn rereview8_transport_streams_with_188_and_192_byte_packets() {
        let dir = std::env::temp_dir().join(format!("lucidra-ts-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        for (name, packet, ok) in [("a.ts", 188usize, true), ("b.ts", 192, true)] {
            let mut b = Vec::new();
            for _ in 0..4 {
                let mut p = vec![0u8; packet];
                p[packet - 188] = 0x47;
                b.extend(p);
            }
            let f = dir.join(name);
            std::fs::write(&f, b).unwrap();
            assert_eq!(is_transport_stream(&f), ok, "{name}");
        }
        let f = dir.join("c.ts");
        std::fs::write(&f, "export const G = 1;\n".repeat(40)).unwrap();
        assert!(!is_transport_stream(&f));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Re-review 1: a subtitle folder is read once on a case-insensitive file system (macOS
    /// listed `Subs/` and `subs/` both), `SUBS/` counts, and the film's name matches in any case
    /// (`Film.en.srt` beside `film.mkv`, as mpv's `sub-auto` did).
    #[test]
    fn rereview1_subtitle_folders_and_names_match_in_any_case_and_once() {
        let dir = std::env::temp_dir().join(format!("lucidra-subs-case-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("SUBS")).unwrap();
        std::fs::write(dir.join("Film.en.srt"), "1\n").unwrap();
        std::fs::write(dir.join("SUBS").join("FILM.fr.srt"), "1\n").unwrap();
        let found = subtitles_for(&dir.join("film.mkv"));
        let names: Vec<String> = found
            .iter()
            .map(|p| {
                let rel = p.strip_prefix(&dir).unwrap().to_string_lossy();
                rel.replace('\\', "/")
            })
            .collect();
        assert_eq!(names, ["Film.en.srt", "SUBS/FILM.fr.srt"]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    // (APFS refuses names that are not UTF-8: os error 92)
    #[cfg(all(unix, not(target_os = "macos")))]
    #[test]
    fn ac_video_7_subtitles_of_a_film_with_a_non_utf8_name() {
        use std::os::unix::ffi::OsStrExt;
        let dir = std::env::temp_dir().join(format!("lucidra-subs-raw-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let film = dir.join(OsStr::from_bytes(b"film\xff.mkv"));
        let sub = dir.join(OsStr::from_bytes(b"film\xff.en.srt"));
        std::fs::write(&sub, "1\n").unwrap();
        assert_eq!(subtitles_for(&film), [sub]);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
