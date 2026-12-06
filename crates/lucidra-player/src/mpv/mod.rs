// SPDX-License-Identifier: GPL-3.0-or-later
//! libmpv as the [`PlaybackEngine`] (ADR 0010): audio only (`vo=null`, no GPU), loaded at run
//! time, one event thread per engine that blocks while nothing plays.
//!
//! Threads: the caller's (any; every call is an mpv *async* call that queues and returns), and
//! the engine's event thread, which owns `mpv_wait_event` and is the only reader of properties.
//! Shutdown: dropping [`Mpv`] asks mpv to quit; a short-lived reaper thread joins the event thread
//! and then frees the handle (`mpv_terminate_destroy` must not race `mpv_wait_event`, and it waits
//! for the audio output to close, which the UI thread must not).
mod ffi;

use std::ffi::{CStr, CString, c_char, c_int, c_void};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use crate::engine::{AudioOptions, Event, PlaybackEngine};

/// The most position events a second (ADR 0010 §4).
pub const POSITION_EVERY: Duration = Duration::from_millis(250);
/// Nothing playing this long: [`Event::IdleTimeout`] (ADR 0010 §3).
pub const IDLE_AFTER: Duration = Duration::from_secs(600);

/// Names the one libmpv to load instead of searching for it.
pub const LIBMPV_ENV: &str = "LUCIDRA_LIBMPV";

/// Why there is no engine.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    /// libmpv is not installed / not next to the app (what was tried).
    Missing(String),
    /// libmpv is older than the client API Lucidra needs (1.108, mpv 0.33).
    TooOld(String),
    /// mpv would not start (its message).
    Init(String),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::Missing(tried) => write!(f, "libmpv was not found. Tried:\n{tried}"),
            Error::TooOld(v) => write!(f, "libmpv {v} is too old (client API 1.108 or newer)"),
            Error::Init(why) => write!(f, "mpv did not start: {why}"),
        }
    }
}

impl std::error::Error for Error {}

/// libmpv, loaded once per process (the first play), or why not. A failure is not kept: the
/// next play looks again (the user may have installed it meanwhile).
pub fn library() -> Result<&'static ffi::Lib, Error> {
    static LIB: Mutex<Option<&'static ffi::Lib>> = Mutex::new(None);
    let mut slot = LIB.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(lib) = *slot {
        return Ok(lib);
    }
    // `LUCIDRA_LIBMPV`: one library to use instead of the search (a custom mpv build; tests)
    let candidates = match std::env::var_os(LIBMPV_ENV) {
        Some(path) if !path.is_empty() => vec![PathBuf::from(path)],
        _ => {
            let exe = std::env::current_exe().ok();
            ffi::candidates(exe.as_deref().and_then(Path::parent))
        }
    };
    let lib = ffi::load(&candidates).map_err(|tried| match tried.is_empty() {
        true => Error::Missing(format!("{}: not found", candidates[0].display())),
        false => Error::Missing(tried),
    })?;
    match lib.api {
        (1, minor) if minor < 108 => return Err(Error::TooOld(format!("API 1.{minor}"))),
        (0, minor) => return Err(Error::TooOld(format!("API 0.{minor}"))),
        _ => {}
    }
    // (loaded for the life of the process: the engine's function pointers point into it)
    let lib: &'static ffi::Lib = Box::leak(Box::new(lib));
    *slot = Some(lib);
    Ok(lib)
}

/// Where libmpv was loaded from and its client API version (Settings › About, logs).
pub fn library_info() -> Option<(PathBuf, (u32, u32))> {
    library().ok().map(|l| (l.from.clone(), l.api))
}

/// What the event thread and the callers share.
struct Shared {
    want_position: bool,
    paused: bool,
    /// A file is loaded (playing or paused).
    loaded: bool,
    /// The file the caller loaded last, until mpv reports it loaded (`Started`), with where to
    /// start it.
    pending: Option<(CString, f64)>,
    /// What plays now (from mpv) and the preloaded next one.
    current: Option<CString>,
    next: Option<CString>,
}

struct Core {
    lib: &'static ffi::Lib,
    handle: *mut ffi::mpv_handle,
    shared: Mutex<Shared>,
}

// SAFETY: `handle` is only used through libmpv's client API, which is thread-safe; it is freed
// once, after the event thread has ended (`Mpv::drop`).
unsafe impl Send for Core {}
unsafe impl Sync for Core {}

impl Core {
    fn shared(&self) -> std::sync::MutexGuard<'_, Shared> {
        self.shared.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// `mpv_command_async` (queued; mpv copies the arguments).
    fn command(&self, args: &[&CStr]) {
        let mut ptrs: Vec<*const c_char> = args.iter().map(|a| a.as_ptr()).collect();
        ptrs.push(std::ptr::null());
        // SAFETY: a NULL-terminated array of valid C strings that outlive the call.
        unsafe { (self.lib.command_async)(self.handle, 0, ptrs.as_mut_ptr()) };
    }

    fn set_flag(&self, name: &CStr, on: bool) {
        let mut v: c_int = on.into();
        // SAFETY: FLAG data is a pointer to an int; mpv copies it before returning.
        unsafe {
            (self.lib.set_property_async)(
                self.handle,
                0,
                name.as_ptr(),
                ffi::FORMAT_FLAG,
                (&raw mut v).cast::<c_void>(),
            )
        };
    }

    fn set_double(&self, name: &CStr, value: f64) {
        let mut v = value;
        // SAFETY: DOUBLE data is a pointer to a double; mpv copies it before returning.
        unsafe {
            (self.lib.set_property_async)(
                self.handle,
                0,
                name.as_ptr(),
                ffi::FORMAT_DOUBLE,
                (&raw mut v).cast::<c_void>(),
            )
        };
    }

    fn set_string(&self, name: &CStr, value: &CStr) {
        let mut p = value.as_ptr();
        // SAFETY: STRING data is a pointer to a `char *`; mpv copies the string before returning.
        unsafe {
            (self.lib.set_property_async)(
                self.handle,
                0,
                name.as_ptr(),
                ffi::FORMAT_STRING,
                (&raw mut p).cast::<c_void>(),
            )
        };
    }

    /// A double property, read now (event thread only).
    fn get_double(&self, name: &CStr) -> Option<f64> {
        let mut v = 0f64;
        // SAFETY: DOUBLE writes one double into `v`.
        let r = unsafe {
            (self.lib.get_property)(
                self.handle,
                name.as_ptr(),
                ffi::FORMAT_DOUBLE,
                (&raw mut v).cast::<c_void>(),
            )
        };
        (r >= 0 && v.is_finite()).then_some(v)
    }

    /// A string property, read now (event thread only).
    fn get_string(&self, name: &CStr) -> Option<CString> {
        let mut p: *mut c_char = std::ptr::null_mut();
        // SAFETY: STRING writes a `char *` mpv allocated; we copy it and give it back to mpv.
        unsafe {
            let r = (self.lib.get_property)(
                self.handle,
                name.as_ptr(),
                ffi::FORMAT_STRING,
                (&raw mut p).cast::<c_void>(),
            );
            if r < 0 || p.is_null() {
                return None;
            }
            let s = CStr::from_ptr(p).to_owned();
            (self.lib.free)(p.cast());
            Some(s)
        }
    }

    fn error_text(&self, code: c_int) -> String {
        // SAFETY: mpv_error_string returns a static string for any code.
        unsafe { CStr::from_ptr((self.lib.error_string)(code)) }
            .to_string_lossy()
            .into_owned()
    }
}

/// The mpv audio engine.
pub struct Mpv {
    core: Arc<Core>,
    thread: Option<JoinHandle<()>>,
}

impl Mpv {
    /// Starts mpv for audio (blocking for its initialisation, ~10–50 ms: call it off the UI
    /// thread) and its event thread, which calls `on_event` for every [`Event`].
    pub fn new(
        options: &AudioOptions,
        on_event: impl Fn(Event) + Send + 'static,
    ) -> Result<Mpv, Error> {
        let lib = library()?;
        #[cfg(unix)]
        // SAFETY: mpv refuses a non-C numeric locale (it parses numbers with strtod); Lucidra
        // never sets one, this only undoes a toolkit that did. Called before mpv exists.
        unsafe {
            libc::setlocale(libc::LC_NUMERIC, c"C".as_ptr());
        }
        // SAFETY: mpv_create has no preconditions; NULL means it failed.
        let handle = unsafe { (lib.create)() };
        if handle.is_null() {
            return Err(Error::Init("mpv_create returned nothing".into()));
        }
        let core = Arc::new(Core {
            lib,
            handle,
            shared: Mutex::new(Shared {
                want_position: false,
                paused: false,
                loaded: false,
                pending: None,
                current: None,
                next: None,
            }),
        });
        let mut opts: Vec<(&CStr, CString)> = vec![
            // audio only: no window, no GPU, no cover-art "video", no user config or scripts
            (c"vo", c"null".into()),
            (c"vid", c"no".into()),
            (c"audio-display", c"no".into()),
            (c"ytdl", c"no".into()),
            (c"config", c"no".into()),
            (c"load-scripts", c"no".into()),
            (c"input-default-bindings", c"no".into()),
            (c"terminal", c"no".into()),
            (c"idle", c"yes".into()),
            (c"keep-open", c"no".into()),
            (c"audio-client-name", c"Lucidra".into()),
            (c"replaygain-clip", c"yes".into()),
            (c"volume-max", c"100".into()),
        ];
        opts.extend(option_values(options));
        if let Some(ao) = &options.audio_out {
            opts.push((c"ao", cstring(ao)));
        }
        for (name, value) in &opts {
            // SAFETY: valid C strings; before initialisation, as the API requires.
            unsafe { (lib.set_option_string)(handle, name.as_ptr(), value.as_ptr()) };
        }
        // SAFETY: called once on a created handle.
        let r = unsafe { (lib.initialize)(handle) };
        if r < 0 {
            let why = core.error_text(r);
            // SAFETY: the handle is ours and no other thread uses it yet.
            unsafe { (lib.terminate_destroy)(handle) };
            return Err(Error::Init(why));
        }
        // SAFETY: valid names; observation ids 1 and 2.
        unsafe {
            (lib.observe_property)(handle, 1, c"pause".as_ptr(), ffi::FORMAT_FLAG);
            (lib.observe_property)(handle, 2, c"duration".as_ptr(), ffi::FORMAT_DOUBLE);
        }
        let thread = {
            let core = core.clone();
            std::thread::Builder::new()
                .name("lucidra-mpv-events".into())
                .spawn(move || events(&core, &on_event))
                .map_err(|e| Error::Init(e.to_string()))?
        };
        Ok(Mpv {
            core,
            thread: Some(thread),
        })
    }

    /// Asks mpv to quit and waits for the event thread and the handle to be gone (tests,
    /// `--self-test-audio`, app exit). `Drop` does the same off the caller's thread.
    pub fn shutdown(mut self) {
        self.core.command(&[c"quit"]);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
        // SAFETY: the event thread has ended; nothing else uses the handle.
        unsafe { (self.core.lib.terminate_destroy)(self.core.handle) };
    }
}

impl Drop for Mpv {
    fn drop(&mut self) {
        let Some(thread) = self.thread.take() else {
            return; // shut down already
        };
        self.core.command(&[c"quit"]);
        let core = self.core.clone();
        // (the reaper: joins the event thread, then frees the handle; it ends on its own within
        // the audio output's close time)
        let _ = std::thread::Builder::new()
            .name("lucidra-mpv-reaper".into())
            .spawn(move || {
                let _ = thread.join();
                // SAFETY: the event thread has ended; nothing else uses the handle.
                unsafe { (core.lib.terminate_destroy)(core.handle) };
            });
    }
}

/// The options that follow the user's settings (gapless, ReplayGain, volume, mute).
fn option_values(o: &AudioOptions) -> Vec<(&'static CStr, CString)> {
    let yes_no = |on: bool| CString::from(if on { c"yes" } else { c"no" });
    vec![
        (
            c"gapless-audio",
            CString::from(if o.gapless { c"weak" } else { c"no" }),
        ),
        (c"prefetch-playlist", yes_no(o.gapless)),
        (c"replaygain", cstring(o.replaygain.mpv())),
        (c"volume", cstring(&o.volume.min(100).to_string())),
        (c"mute", yes_no(o.muted)),
    ]
}

fn cstring(s: &str) -> CString {
    CString::new(s.replace('\0', "")).unwrap_or_default()
}

/// A path as mpv takes it: the bytes on Unix (any file name works), UTF-8 on Windows (mpv
/// converts to UTF-16 itself).
fn path_c(path: &Path) -> CString {
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStrExt;
        CString::new(path.as_os_str().as_bytes()).unwrap_or_default()
    }
    #[cfg(not(unix))]
    {
        cstring(&path.to_string_lossy())
    }
}

fn c_path(c: &CStr) -> PathBuf {
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStrExt;
        PathBuf::from(std::ffi::OsStr::from_bytes(c.to_bytes()))
    }
    #[cfg(not(unix))]
    {
        PathBuf::from(c.to_string_lossy().into_owned())
    }
}

impl PlaybackEngine for Mpv {
    fn load(&self, path: &Path, start: f64, paused: bool) {
        let p = path_c(path);
        {
            let mut s = self.core.shared();
            s.pending = Some((p.clone(), start.max(0.0)));
            s.next = None;
        }
        self.core.set_flag(c"pause", paused);
        self.core.command(&[c"loadfile", &p, c"replace"]);
    }

    fn set_next(&self, path: Option<&Path>) {
        let next = path.map(path_c);
        self.core.shared().next = next.clone();
        // mpv's playlist: what plays, then the next one (ADR 0010 §6)
        self.core.command(&[c"playlist-clear"]);
        if let Some(n) = &next {
            self.core.command(&[c"loadfile", n, c"append"]);
        }
    }

    fn set_paused(&self, paused: bool) {
        self.core.set_flag(c"pause", paused);
    }

    fn seek(&self, secs: f64) {
        let to = cstring(&format!("{:.3}", secs.max(0.0)));
        self.core.command(&[c"seek", &to, c"absolute"]);
    }

    fn set_volume(&self, percent: u8) {
        self.core.set_double(c"volume", f64::from(percent.min(100)));
    }

    fn set_muted(&self, muted: bool) {
        self.core.set_flag(c"mute", muted);
    }

    fn apply(&self, options: &AudioOptions) {
        for (name, value) in option_values(options) {
            self.core.set_string(name, &value);
        }
    }

    fn want_position(&self, wanted: bool) {
        let changed = {
            let mut s = self.core.shared();
            std::mem::replace(&mut s.want_position, wanted) != wanted
        };
        if changed {
            // the event thread picks its new wait at once
            // SAFETY: a live handle.
            unsafe { (self.core.lib.wakeup)(self.core.handle) };
        }
    }

    fn stop(&self) {
        self.core.shared().next = None;
        self.core.command(&[c"stop"]);
    }
}

/// The event thread: waits for mpv's events (blocking while nothing plays), turns them into
/// [`Event`]s, and reads the position while playing and wanted (at most every 250 ms).
fn events(core: &Core, on_event: &dyn Fn(Event)) {
    let mut last_position = Instant::now();
    let mut idle_since = Some(Instant::now());
    let mut idle_told = false;
    loop {
        let (playing, wanted) = {
            let s = core.shared();
            (s.loaded && !s.paused, s.want_position)
        };
        let timeout = match (playing, wanted, idle_since) {
            (true, true, _) => POSITION_EVERY
                .saturating_sub(last_position.elapsed())
                .as_secs_f64(),
            (false, _, Some(since)) if !idle_told => {
                IDLE_AFTER.saturating_sub(since.elapsed()).as_secs_f64()
            }
            _ => -1.0,
        };
        // SAFETY: the handle lives until this thread has ended (see `Mpv`).
        let ev = unsafe { &*(core.lib.wait_event)(core.handle, timeout) };
        match ev.event_id {
            ffi::EVENT_SHUTDOWN => return,
            ffi::EVENT_NONE => {}
            ffi::EVENT_START_FILE => {
                let path = core.get_string(c"path");
                core.shared().current = path;
            }
            ffi::EVENT_FILE_LOADED => {
                let path = core.get_string(c"path");
                let duration = core.get_double(c"duration");
                let mut s = core.shared();
                s.loaded = true;
                let is_pending = matches!((&s.pending, &path), (Some((p, _)), Some(q)) if p == q);
                let event = match path {
                    Some(p) if is_pending => {
                        let start = s.pending.take().map_or(0.0, |(_, start)| start);
                        if start > 0.0 {
                            let to = cstring(&format!("{start:.3}"));
                            core.command(&[c"seek", &to, c"absolute"]);
                        }
                        s.current = Some(p.clone());
                        Event::Started {
                            path: c_path(&p),
                            duration,
                        }
                    }
                    Some(p) if s.next.as_ref() == Some(&p) => {
                        s.next = None;
                        s.current = Some(p.clone());
                        Event::Advanced {
                            path: c_path(&p),
                            duration,
                        }
                    }
                    Some(p) => Event::Started {
                        path: c_path(&p),
                        duration,
                    },
                    None => continue,
                };
                drop(s);
                last_position = Instant::now();
                on_event(event);
            }
            ffi::EVENT_END_FILE if !ev.data.is_null() => {
                // SAFETY: END_FILE carries an mpv_event_end_file.
                let end = unsafe { &*(ev.data as *const ffi::mpv_event_end_file) };
                let mut s = core.shared();
                match end.reason {
                    ffi::END_EOF => {
                        if s.next.is_none() && s.pending.is_none() {
                            s.loaded = false;
                            drop(s);
                            on_event(Event::Ended);
                        }
                    }
                    ffi::END_ERROR => {
                        s.loaded = false;
                        let path = s
                            .pending
                            .take()
                            .map(|(p, _)| p)
                            .or_else(|| s.current.clone());
                        if s.next.is_some() && s.next == path {
                            s.next = None; // the preloaded one failed as it took over
                        }
                        drop(s);
                        if let Some(p) = path {
                            on_event(Event::Failed {
                                path: c_path(&p),
                                message: core.error_text(end.error),
                            });
                        }
                    }
                    _ => {}
                }
            }
            ffi::EVENT_PLAYBACK_RESTART => {
                // a seek finished (or playback began): one position, whatever the state
                if let Some(t) = core.get_double(c"time-pos") {
                    last_position = Instant::now();
                    on_event(Event::Position(t));
                }
            }
            ffi::EVENT_PROPERTY_CHANGE if !ev.data.is_null() => {
                // SAFETY: PROPERTY_CHANGE carries an mpv_event_property; `data` is NULL when the
                // property is unavailable (format NONE).
                let p = unsafe { &*(ev.data as *const ffi::mpv_event_property) };
                match (ev.reply_userdata, p.format) {
                    (1, ffi::FORMAT_FLAG) if !p.data.is_null() => {
                        // SAFETY: FLAG data points at an int.
                        let paused = unsafe { *(p.data as *const c_int) } != 0;
                        core.shared().paused = paused;
                        on_event(Event::Paused(paused));
                    }
                    (2, ffi::FORMAT_DOUBLE) if !p.data.is_null() => {
                        // SAFETY: DOUBLE data points at a double.
                        let d = unsafe { *(p.data as *const f64) };
                        if d.is_finite() && d > 0.0 {
                            on_event(Event::Duration(d));
                        }
                    }
                    _ => {}
                }
            }
            _ => {}
        }
        // after any event: the position when it is due; the idle clock
        let (playing, wanted) = {
            let s = core.shared();
            (s.loaded && !s.paused, s.want_position)
        };
        if playing {
            idle_since = None;
            idle_told = false;
            if wanted
                && last_position.elapsed() >= POSITION_EVERY
                && let Some(t) = core.get_double(c"time-pos")
            {
                last_position = Instant::now();
                on_event(Event::Position(t));
            }
        } else {
            let since = *idle_since.get_or_insert_with(Instant::now);
            if !idle_told && since.elapsed() >= IDLE_AFTER {
                idle_told = true;
                on_event(Event::IdleTimeout);
            }
        }
    }
}
