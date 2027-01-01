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
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use lucidra_core::film::{self, Gains, Look, Speakers, SubStyle};
use lucidra_core::settings::Player;

use super::feed::Feeds;
use super::{Asked, Client, Error, c_path, cstring, ffi, library, path_c, to_next_second};
use crate::disc::Pick;
use crate::video::{
    Frame, Frames, SUBTITLE_EXTENSIONS, Track, TrackKind, VideoEngine, VideoEvent, VideoOptions,
    hwdec_value,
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

/// The reply id of the `on_preloaded` hook (`on_load`'s is 0).
const PRELOADED: u64 = 1;
/// The reply id of a new size preset's last number.
const PRESET: u64 = 1;
/// The reply id of a changed geometry's last number (a step of a glide).
const STEP: u64 = 2;
/// mpv took a new preset's numbers: its output draws by all of them this much later, at the latest.
const SETTLES: Duration = Duration::from_millis(8);
/// How long a new preset waits for mpv at most (busy with a seek or a file).
const PRESET_WAIT: Duration = Duration::from_millis(250);

/// What the event thread and the callers share.
struct Shared {
    /// The size preset mpv was last told.
    size: crate::video_view::VideoSize,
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
    /// The film playing (or loading) was opened without its table of pieces.
    quick: Option<Quick>,
    sound: tune::Sound,
    /// Where the picture being saved goes.
    saving: Option<PathBuf>,
    recording: record::Recording,
}

struct Core {
    client: Client,
    shared: Mutex<Shared>,
    frames: Arc<Frames>,
    /// Frames stay on the graphics card ([`card`]).
    card: AtomicBool,
    /// [`VideoOptions::server`].
    server: Option<crate::video::FindFile>,
    page: Option<fn(&Path) -> Option<crate::video::Page>>,
    /// The files the app reads for mpv.
    feeds: Feeds,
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

/// Waits until every engine dropped so far is freed (a recording's file is whole then), for at most `wait`.
pub fn wait_freed(wait: Duration) {
    let live = LIVE.lock().unwrap_or_else(|e| e.into_inner());
    let _ = FREED.wait_timeout_while(live, wait, |n| *n > 0);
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
                size: Default::default(),
                want_position: false,
                paused: false,
                loaded: false,
                replies: 0,
                load: None,
                current: None,
                starting: None,
                quick: None,
                sound: tune::Sound::default(),
                saving: None,
                recording: record::Recording::default(),
            }),
            frames: frames.clone(),
            card: AtomicBool::new(false),
            server: options.server,
            page: options.page,
            feeds: Feeds::default(),
        });
        let yes_no = |on: bool| CString::from(if on { c"yes" } else { c"no" });
        let mut opts: Vec<(&CStr, CString)> = vec![
            // frames through the render API (ADR 0012 §4); no window of mpv's own
            (c"vo", c"libmpv".into()),
            (c"hwdec", cstring(hwdec_value(options.hwdec, false))),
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
            // the software renderer cannot turn a picture, but mpv still lays the frame out as a
            // turned one when the film's flag is applied (and asserts in `mp_image_crop` on a
            // film flagged 90: the render aborts); so no rotation is applied: the frame comes as
            // stored and the app turns it by the flag read from `video-dec-params/rotate`
            (c"video-rotate", c"no".into()),
            (c"osd-level", c"0".into()),
            (c"osd-bar", c"no".into()),
            (c"stop-screensaver", c"no".into()),
            (c"audio-client-name", c"Nyra".into()),
            (c"volume-max", cstring(&Player::FILM_VOLUME.to_string())),
            (c"volume", cstring(&options.volume.to_string())),
            (c"audio-device", cstring(device(&options.audio_device))),
            (
                c"deinterlace",
                (if options.smooth { c"auto" } else { c"no" }).into(),
            ),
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
        // (films on the card come from Direct3D 11 to ANGLE, and no other way is tried: looking for them
        // loaded CUDA and Direct3D 9, 35 MB and 100 ms for every film on an RTX 3090)
        if cfg!(windows) {
            opts.push((c"gpu-hwdec-interop", c"d3d11-egl".into()));
        }
        if let Some(folder) = options.shaders.as_deref().and_then(Path::to_str) {
            opts.push((c"gpu-shader-cache-dir", cstring(folder)));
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
        // SAFETY: in `core`, which lives until the handle is gone (`VideoMpv::finish`).
        unsafe { core.feeds.install(&core) };
        // every file passes `on_load` first (regular files only, the bounded subtitle list):
        // without the hook nothing would guard mpv's open, so no engine
        // SAFETY: a live, initialised handle; the hook's reply id is unused (0).
        let r = unsafe { (api.hook_add)(handle, 0, c"on_load".as_ptr(), 0) };
        if r < 0 {
            return fail(format!("on_load hook: {}", core.error_text(r)));
        }
        // (without this one a film only holds more memory: `events::on_preloaded`)
        // SAFETY: as above; the reply id tells the two apart.
        unsafe { (api.hook_add)(handle, PRELOADED, c"on_preloaded".as_ptr(), 0) };
        let on_event: OnEvent = Arc::new(on_event);
        let callback = Arc::into_raw(frames.clone());
        // the render context (before any file loads): on the graphics card where this PC can
        #[cfg(windows)]
        let on_card = (options.card)
            .then(|| on_card(&core, api, callback, &frames, &on_event))
            .flatten();
        #[cfg(not(windows))]
        let on_card: Option<JoinHandle<()>> = None;
        // else the software one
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
        if on_card.is_some() {
            core.card.store(true, Ordering::Relaxed);
            let hwdec = cstring(hwdec_value(options.hwdec, true));
            core.set_string(c"hwdec", &hwdec);
        } else {
            // SAFETY: `params` is INVALID-terminated; `ctx` receives the new context.
            let r = unsafe { (api.render_create)(&mut ctx, handle, params.as_mut_ptr()) };
            if r < 0 || ctx.is_null() {
                // SAFETY: from `Arc::into_raw` above; mpv never got it.
                drop(unsafe { Arc::from_raw(callback) });
                return fail(format!("render context: {}", core.error_text(r)));
            }
            let data = callback as *mut c_void;
            // SAFETY: a live context; `callback` stays valid until the context is freed (drop).
            unsafe { (api.render_set_update_callback)(ctx, Some(on_update), data) };
        }
        // SAFETY: valid names; observation ids 1–7 and 9–11 (8 is the paused position's).
        unsafe {
            (lib.observe_property)(handle, 1, c"pause".as_ptr(), ffi::FORMAT_FLAG);
            (lib.observe_property)(handle, 2, c"duration".as_ptr(), ffi::FORMAT_DOUBLE);
            (lib.observe_property)(handle, 3, c"eof-reached".as_ptr(), ffi::FORMAT_FLAG);
            (lib.observe_property)(handle, 4, c"speed".as_ptr(), ffi::FORMAT_DOUBLE);
            (lib.observe_property)(handle, 5, c"track-list".as_ptr(), ffi::FORMAT_NODE);
            (lib.observe_property)(handle, 6, c"dwidth".as_ptr(), ffi::FORMAT_INT64);
            (lib.observe_property)(handle, 7, c"dheight".as_ptr(), ffi::FORMAT_INT64);
            (lib.observe_property)(handle, 9, c"chapter-list".as_ptr(), ffi::FORMAT_NODE);
            (lib.observe_property)(handle, 10, c"seeking".as_ptr(), ffi::FORMAT_FLAG);
            (lib.observe_property)(handle, 11, c"paused-for-cache".as_ptr(), ffi::FORMAT_FLAG);
            // (an mpv without them answers each once, with nothing)
            (lib.observe_property)(
                handle,
                discs::MENU,
                c"disc-menu-active".as_ptr(),
                ffi::FORMAT_FLAG,
            );
            (lib.observe_property)(
                handle,
                discs::EDITION,
                c"current-edition".as_ptr(),
                ffi::FORMAT_INT64,
            );
        }
        let mut engine = VideoMpv {
            core,
            api,
            ctx: Ctx(ctx),
            callback,
            events: None,
            render: None,
            live: Some(live),
        };
        let render = match on_card {
            Some(running) => Ok(running),
            None => {
                let (frames, on_event, ctx) = (frames.clone(), on_event.clone(), engine.ctx);
                std::thread::Builder::new()
                    .name("lucidra-video-render".into())
                    .spawn(move || {
                        let ctx = ctx;
                        let mut software = Software { api, ctx: ctx.0 };
                        render_loop(api, ctx.0, &mut software, &frames, &*on_event);
                    })
            }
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
    fn load_part(&self, path: &Path, pick: Pick, start: f64, paused: bool) {
        let p = path_c(path);
        let reply = {
            let mut s = self.core.shared();
            s.replies += 1;
            s.quick = None;
            s.load = Some(Asked {
                reply: s.replies,
                again: false,
                path: p.clone(),
                file: path.to_path_buf(),
                id: None,
                replied: false,
                start: if start.is_finite() {
                    start.max(0.0)
                } else {
                    0.0
                },
                pick,
            });
            s.replies
        };
        self.core.equalise_again();
        self.core.frames.begin_load();
        self.core.set_flag(c"pause", paused);
        self.core
            .command_with(reply, &[c"loadfile", &p, c"replace"]);
    }

    fn disc_key(&self, key: crate::disc::Key) {
        self.core.disc_key(key);
    }

    fn set_paused(&self, paused: bool) {
        if paused {
            self.core.record_behind();
        }
        self.core.set_flag(c"pause", paused);
    }

    fn seek(&self, secs: f64, exact: bool) {
        if !secs.is_finite() {
            return;
        }
        if self.core.open_again(secs.max(0.0)) {
            return;
        }
        self.core.record_behind();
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

    fn set_ab_loop(&self, a: Option<f64>, b: Option<f64>) {
        match a {
            Some(t) if t.is_finite() => self.core.set_double(c"ab-loop-a", t.max(0.0)),
            _ => self.core.set_string(c"ab-loop-a", c"no"),
        }
        match b {
            Some(t) if t.is_finite() => self.core.set_double(c"ab-loop-b", t.max(0.0)),
            _ => self.core.set_string(c"ab-loop-b", c"no"),
        }
    }

    fn set_loop_file(&self, on: bool) {
        self.core
            .set_string(c"loop-file", if on { c"inf" } else { c"no" });
    }

    fn set_volume(&self, percent: u8) {
        self.core
            .set_double(c"volume", f64::from(percent.min(Player::FILM_VOLUME)));
    }

    fn set_muted(&self, muted: bool) {
        self.core.set_flag(c"mute", muted);
    }

    fn set_audio(&self, id: Option<i64>) {
        let id = track_value(id);
        if let Some(q) = &mut self.core.shared().quick {
            q.audio = Some(id.clone());
        }
        self.core.equalise_again();
        self.core.set_string(c"aid", &id);
    }

    fn set_subtitle(&self, id: Option<i64>) {
        let id = track_value(id);
        if let Some(q) = &mut self.core.shared().quick {
            q.subtitle = Some(id.clone());
        }
        self.core.set_string(c"sid", &id);
    }

    fn add_subtitle(&self, path: &Path) {
        let p = path_c(path);
        if let Some(q) = &mut self.core.shared().quick {
            q.subtitles.push(p.clone());
            q.subtitle = None;
        }
        self.core.command(&[c"sub-add", &p, c"select"]);
    }

    fn add_sound(&self, path: &Path) {
        let p = path_c(path);
        if let Some(q) = &mut self.core.shared().quick {
            q.sounds.push(p.clone());
            q.audio = None;
        }
        self.core.equalise_again();
        self.core.command(&[c"audio-add", &p, c"select"]);
    }

    fn set_speakers(&self, to: Speakers) {
        self.core.speakers(to);
    }

    fn set_even_sound(&self, on: bool) {
        self.core.even_sound(on);
    }

    fn set_hwdec(&self, on: bool) {
        let card = self.core.card.load(Ordering::Relaxed);
        (self.core).set_string(c"hwdec", &cstring(hwdec_value(on, card)));
    }

    fn set_subtitle_position(&self, percent: u32) {
        // (`sub-pos` applies at once; `sub-margin-y` is baked into a text track's style when it
        // loads, so changing it later moves nothing)
        self.core
            .set_string(c"sub-pos", &cstring(&percent.min(100).to_string()));
    }

    fn set_subtitle_delay(&self, secs: f64) {
        self.core.set_double(c"sub-delay", secs);
    }

    fn set_subtitle_scale(&self, scale: f64) {
        self.core.set_double(c"sub-scale", scale);
    }

    fn set_second_subtitle(&self, id: Option<i64>) {
        self.core.set_string(c"secondary-sid", &track_value(id));
    }

    fn set_subtitle_style(&self, style: &SubStyle) {
        self.core.subtitle_style(style);
    }

    fn set_look(&self, look: &Look, smooth: bool) {
        self.core.look(look, smooth);
    }

    fn set_equaliser(&self, gains: Option<Gains>) {
        self.core.equalise(gains);
    }

    fn set_audio_delay(&self, secs: f64) {
        self.core.set_double(c"audio-delay", secs);
    }

    fn set_audio_device(&self, name: &str) {
        (self.core).set_string(c"audio-device", &cstring(device(name)));
    }

    fn watch_devices(&self) {
        self.core.watch_devices();
    }

    fn save_picture(&self, to: &Path) {
        self.core.save_picture(to);
    }

    fn record(&self, to: &Path) {
        if let Some(folder) = to.parent() {
            self.core.record_folder(folder);
        }
        self.core.record(to);
    }

    fn record_stop(&self) {
        self.core.record_stop();
    }

    fn set_view(&self, view: crate::video_view::View) {
        // (a preset and the scale that leads to it change together, in several numbers)
        let preset = {
            let mut s = self.core.shared();
            std::mem::replace(&mut s.size, view.size) != view.size
        };
        if preset {
            self.core.frames.quiet(PRESET_WAIT);
        }
        let (panscan, keepaspect, unscaled) = view.mpv_size();
        self.core.set_double(c"panscan", panscan);
        self.core.set_flag(c"keepaspect", keepaspect);
        self.core.set_flag(c"video-unscaled", unscaled);
        let (x, y) = view.mpv_scale();
        self.core.set_double(c"video-scale-x", x);
        self.core.set_double(c"video-scale-y", y);
        self.core.set_double(c"video-zoom", view.mpv_zoom());
        let pan = |v: f64| {
            if v.is_finite() {
                v.clamp(-4.0, 4.0)
            } else {
                0.0
            }
        };
        self.core.set_double(c"video-pan-x", pan(view.pan.0));
        self.core.frames.set_full(!view.is_default());
        let last = if preset { PRESET } else { STEP };
        (self.core).set_double_with(last, c"video-pan-y", pan(view.pan.1));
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

/// mpv's `audio-device` for the setting (empty: the system's choice).
fn device(name: &str) -> &str {
    match name {
        "" => "auto",
        name => name,
    }
}

/// `aid` / `sid` for a track id (`no`: none).
fn track_value(id: Option<i64>) -> CString {
    match id {
        Some(i) => cstring(&i.to_string()),
        None => c"no".into(),
    }
}

/// How the render thread gets mpv's current frame.
trait Painter {
    /// Drawn at this size into `into` (`read_back`: as bytes, whatever the painter); `false` when mpv
    /// refused.
    fn paint(&mut self, size: (u32, u32), read_back: bool, into: &mut Frame) -> bool;
    /// Taken from mpv, which waits for that, and drawn nowhere.
    fn skip(&mut self);
}

/// mpv's software renderer: rows in memory.
struct Software {
    api: &'static ffi::VideoApi,
    ctx: *mut ffi::mpv_render_context,
}

impl Painter for Software {
    fn paint(&mut self, (w, h): (u32, u32), _: bool, into: &mut Frame) -> bool {
        into.reserve(w, h);
        render(self.api, self.ctx, into)
    }

    fn skip(&mut self) {
        // (at 2 × 2 the colour conversion costs nothing)
        let mut unseen = Frame::default();
        unseen.reserve(2, 2);
        render(self.api, self.ctx, &mut unseen);
    }
}

/// mpv's OpenGL renderer on the graphics card ([`card`]).
#[cfg(windows)]
struct OnCard {
    api: &'static ffi::VideoApi,
    ctx: *mut ffi::mpv_render_context,
    card: card::Card,
}

#[cfg(windows)]
impl Painter for OnCard {
    fn paint(&mut self, size: (u32, u32), read_back: bool, into: &mut Frame) -> bool {
        self.card.render(self.api, self.ctx, size, read_back, into)
    }

    fn skip(&mut self) {
        let mut yes: c_int = 1;
        let mut params = [
            ffi::mpv_render_param {
                kind: ffi::RENDER_PARAM_SKIP_RENDERING,
                data: (&raw mut yes).cast(),
            },
            ffi::mpv_render_param {
                kind: ffi::RENDER_PARAM_INVALID,
                data: std::ptr::null_mut(),
            },
        ];
        // SAFETY: a live context on its own thread; the params outlive the call.
        unsafe { (self.api.render)(self.ctx, params.as_mut_ptr()) };
    }
}

/// The render thread on the graphics card, running; `None`: this PC cannot (the software way is taken).
/// Everything of the card's is made, used and freed on that thread: an OpenGL context belongs to one.
#[cfg(windows)]
fn on_card(
    core: &Arc<Core>,
    api: &'static ffi::VideoApi,
    callback: *const Frames,
    frames: &Arc<Frames>,
    on_event: &OnEvent,
) -> Option<JoinHandle<()>> {
    let (up, is_up) = std::sync::mpsc::channel();
    let (core, frames, on_event) = (core.clone(), frames.clone(), on_event.clone());
    let callback = callback as usize;
    let thread = std::thread::Builder::new()
        .name("lucidra-video-render".into())
        .spawn(move || {
            let made = card::Card::open().ok().and_then(|card| {
                let ctx = card.render_context(api, core.handle).ok()?;
                Some((card, ctx))
            });
            let Some((card, ctx)) = made else {
                let _ = up.send(false);
                return;
            };
            // SAFETY: a live context; `callback` stays valid until the engine has joined this thread.
            unsafe {
                (api.render_set_update_callback)(ctx, Some(on_update), callback as *mut c_void);
            }
            let _ = up.send(true);
            let mut painter = OnCard { api, ctx, card };
            render_loop(api, ctx, &mut painter, &frames, &*on_event);
            // SAFETY: nothing renders any more; the callback is cleared before the free, and the
            // OpenGL context, still current here, goes after it.
            unsafe {
                (api.render_set_update_callback)(ctx, None, std::ptr::null_mut());
                (api.render_free)(ctx);
            }
        })
        .ok()?;
    match is_up.recv() {
        Ok(true) => Some(thread),
        _ => {
            let _ = thread.join();
            None
        }
    }
}

/// The render thread (ADR 0012 §4): sleeps until mpv has a frame or the target size changed,
/// renders the video fitted into the target into the back buffer, swaps it in, wakes the app.
fn render_loop(
    api: &ffi::VideoApi,
    ctx: *mut ffi::mpv_render_context,
    painter: &mut dyn Painter,
    frames: &Frames,
    on_event: &dyn Fn(VideoEvent),
) {
    let mut back = Frame::default();
    let mut woke: Option<Instant> = None;
    while let Some(resized) = frames.wait() {
        // SAFETY: a live context, used by this thread only.
        let flags = unsafe { (api.render_update)(ctx) };
        // a new frame; or the surface resized while a video shows (the frame again, at the new
        // size); never before the first frame (that would publish a black one)
        let has_video = frames.video().0 > 0;
        if flags & ffi::RENDER_UPDATE_FRAME == 0 && !(resized && has_video) {
            continue;
        }
        // a change of geometry is on its way to mpv: this frame could hold half of it (the current one
        // is drawn again right after)
        if frames.is_quiet() {
            if flags & ffi::RENDER_UPDATE_FRAME != 0 {
                painter.skip();
            }
            continue;
        }
        // nobody took the last frame for a while (minimised): mpv still needs this one
        // rendered, but nothing of it is needed
        if frames.waiting() && woke.is_some_and(|t| t.elapsed() >= UNSEEN_AFTER) {
            painter.skip();
            // (the first take after this asks for the current frame again, full size)
            frames.mark_unseen();
            continue;
        }
        // the app asked for fewer frames (the floating player's card, a hidden window): this
        // one is taken from mpv and not published
        if crate::video::throttled(woke, Instant::now(), frames.gap()) {
            painter.skip();
            continue;
        }
        // (mpv's first frame can come before its size reaches the event thread: render it at
        // the surface's size, letterboxed by mpv, rather than skip it — a skipped frame stalls
        // mpv's start by ~200 ms)
        // (mpv's software renderer draws the film as stored, ignoring its rotation flag: it is
        // rendered into the target turned back, and the surface turns the picture; a size preset or
        // a zoom renders at the whole stage)
        // ponytail: SDR colours only, as the render API gives them; HDR waits for the GPU path.
        let turns = frames.turns();
        let target = crate::video::turned(frames.target(), turns);
        let (w, h) = crate::video::render_size(frames.video(), target, frames.full()).unwrap_or(
            match target {
                (0, _) | (_, 0) => (1280, 720),
                t => t,
            },
        );
        back.turns = turns;
        if !painter.paint((w, h), frames.reads_back(), &mut back) {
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
fn render(api: &ffi::VideoApi, ctx: *mut ffi::mpv_render_context, back: &mut Frame) -> bool {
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
        let r = unsafe { (api.render)(ctx, params.as_mut_ptr()) };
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

// One job per file (ADR 0019); the children see this file's items and imports.
#[cfg(windows)]
mod card;
mod discs;
mod events;
mod files;
mod quick;
mod record;
mod tune;

use self::events::*;
pub use self::files::*;
use self::quick::Quick;
pub(super) use self::tune::devices;

#[cfg(test)]
#[path = "video_tests.rs"]
mod tests;
