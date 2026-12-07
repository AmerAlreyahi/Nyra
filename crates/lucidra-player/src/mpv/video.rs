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
use std::ffi::{CStr, CString, c_int, c_void};
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use super::{Asked, Client, Error, c_path, cstring, ffi, library, path_c, to_next_second};
use crate::video::{
    Frame, Frames, Track, TrackKind, VideoEngine, VideoEvent, VideoOptions, fit, hwdec_value,
};

/// Subtitle folders searched beside the film (AC-VIDEO-7), mpv's path-list separator.
#[cfg(windows)]
const SUB_PATHS: &CStr = c"Subs;subs";
#[cfg(not(windows))]
const SUB_PATHS: &CStr = c"Subs:subs";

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
    current: Option<(i64, CString)>,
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

/// The mpv video engine.
pub struct VideoMpv {
    core: Arc<Core>,
    ctx: Ctx,
    /// The `Arc<Frames>` handed to mpv's update callback (released after the context is freed).
    callback: *const Frames,
    events: Option<JoinHandle<()>>,
    render: Option<JoinHandle<()>>,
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
            // subtitles named like the film beside it or in Subs/ (AC-VIDEO-7); nothing else
            // looked up or loaded: no audio or cover files, no stats / console, no profiles
            (c"sub-auto", c"exact".into()),
            (c"sub-file-paths", SUB_PATHS.into()),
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
        let r = unsafe { (lib.render_create)(&mut ctx, handle, params.as_mut_ptr()) };
        if r < 0 || ctx.is_null() {
            return fail(format!("render context: {}", core.error_text(r)));
        }
        let callback = Arc::into_raw(frames.clone());
        // SAFETY: a live context; `callback` stays valid until the context is freed (drop).
        unsafe { (lib.render_set_update_callback)(ctx, Some(on_update), callback as *mut c_void) };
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
            ctx: Ctx(ctx),
            callback,
            events: None,
            render: None,
        };
        let render = {
            let (frames, on_event, ctx) = (frames.clone(), on_event.clone(), engine.ctx);
            std::thread::Builder::new()
                .name("lucidra-video-render".into())
                .spawn(move || render_loop(lib, ctx, &frames, &*on_event))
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
                .spawn(move || events(&core, &*on_event))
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
            let lib = self.core.lib;
            // SAFETY: the render thread has ended; the callback is cleared before the free, and
            // its `Arc` released after it.
            unsafe {
                (lib.render_set_update_callback)(self.ctx.0, None, std::ptr::null_mut());
                (lib.render_free)(self.ctx.0);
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
        self.free_render();
        self.core.command(&[c"quit"]);
        if let Some(t) = self.events.take() {
            let _ = t.join();
        }
        // SAFETY: both threads have ended; nothing else uses the handle.
        unsafe { (self.core.lib.terminate_destroy)(self.core.handle) };
    }
}

impl Drop for VideoMpv {
    fn drop(&mut self) {
        let Some(events) = self.events.take() else {
            return; // shut down already
        };
        let mut rest = VideoMpv {
            core: self.core.clone(),
            ctx: self.ctx,
            callback: self.callback,
            events: None,
            render: self.render.take(),
        };
        self.ctx = Ctx(std::ptr::null_mut());
        self.callback = std::ptr::null();
        let _ = std::thread::Builder::new()
            .name("lucidra-video-reaper".into())
            .spawn(move || {
                rest.free_render();
                rest.core.command(&[c"quit"]);
                let _ = events.join();
                // SAFETY: both threads have ended; nothing else uses the handle.
                unsafe { (rest.core.lib.terminate_destroy)(rest.core.handle) };
            });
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
        self.core.frames.blank();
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
fn render_loop(lib: &'static ffi::Lib, ctx: Ctx, frames: &Frames, on_event: &dyn Fn(VideoEvent)) {
    let mut back = Frame::default();
    while let Some(resized) = frames.wait() {
        // SAFETY: a live context, used by this thread only.
        let flags = unsafe { (lib.render_update)(ctx.0) };
        // a new frame; or the surface resized while a video shows (the frame again, at the new
        // size); never before the first frame (that would publish a black one)
        let has_video = frames.video().0 > 0;
        if flags & ffi::RENDER_UPDATE_FRAME == 0 && !(resized && has_video) {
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
        let r = unsafe { (lib.render)(ctx.0, params.as_mut_ptr()) };
        if r < 0 {
            continue;
        }
        if frames.publish(&mut back) {
            on_event(VideoEvent::Frame);
        }
    }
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
fn events(core: &Core, on_event: &dyn Fn(VideoEvent)) {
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
                        let path = l.path.clone();
                        s.load = None;
                        drop(s);
                        on_event(VideoEvent::Failed {
                            path: c_path(&path),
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
                s.current = id.map(|i| (i, l.path.clone()));
                drop(s);
                if l.start > 0.0 {
                    let to = cstring(&format!("{:.3}", l.start));
                    core.command(&[c"seek", &to, c"absolute+exact"]);
                }
                next_position = None;
                on_event(VideoEvent::Loaded {
                    path: c_path(&l.path),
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
                    (error || end.reason == ffi::END_EOF).then(|| l.path.clone())
                } else if let Some((_, path)) = s.current.clone().filter(|(c, _)| Some(*c) == id) {
                    s.loaded = false;
                    error.then_some(path)
                } else {
                    None
                };
                drop(s);
                if let Some(path) = failed {
                    on_event(VideoEvent::Failed {
                        path: c_path(&path),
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
                        if t.is_finite() {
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
