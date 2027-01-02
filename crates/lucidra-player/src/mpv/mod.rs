// SPDX-License-Identifier: GPL-3.0-or-later
//! libmpv as the [`PlaybackEngine`] (ADR 0010): audio only (`vo=null`, no GPU), loaded at run
//! time, one event thread per engine that blocks while nothing plays.
//!
//! Threads: the caller's (any; every call is an mpv *async* call that queues and returns), and
//! the engine's event thread, which owns `mpv_wait_event` and is the only reader of properties.
//! Shutdown: dropping [`Mpv`] asks mpv to quit; a short-lived reaper thread joins the event thread
//! and then frees the handle (`mpv_terminate_destroy` must not race `mpv_wait_event`, and it waits
//! for the audio output to close, which the UI thread must not).
pub mod convert;
mod feed;
mod ffi;
pub mod grab;
pub mod video;
#[cfg(windows)]
mod vulkan;

use std::ffi::{CStr, CString, c_char, c_int, c_void};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use crate::engine::{AudioOptions, Event, PlaybackEngine, ReplayGain};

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
            Error::TooOld(v) => write!(
                f,
                "libmpv {v} is not supported (client API 1.108 or newer, or 2.x)"
            ),
            Error::Init(why) => write!(f, "mpv did not start: {why}"),
        }
    }
}

impl std::error::Error for Error {}

/// libmpv, loaded once per process (the first play), or why not. A failure is not kept: the
/// next play looks again (the user may have installed it meanwhile).
pub fn library() -> Result<&'static ffi::Lib, Error> {
    static LIB: Mutex<Option<&'static ffi::Lib>> = Mutex::new(None);
    // (the shared keeper: loaded for the life of the process, as the engine's function pointers
    // point into it; a failure, a too-old libmpv included, is looked at again next time)
    lucidra_core::loader::keep(&LIB, || {
        // `LUCIDRA_LIBMPV`: one library to use instead of the search (a custom mpv build; tests)
        let candidates = match lucidra_core::loader::env_candidate(LIBMPV_ENV) {
            Some(path) => vec![path],
            None => {
                let exe = std::env::current_exe().ok();
                ffi::candidates(exe.as_deref().and_then(Path::parent))
            }
        };
        #[cfg(windows)]
        vulkan::stand_in();
        let lib = ffi::load(&candidates).map_err(|tried| match tried.is_empty() {
            true => Error::Missing(format!("{}: not found", candidates[0].display())),
            false => Error::Missing(tried),
        })?;
        // client API 1.108+ (mpv 0.33, playlist entry ids) or 2.x (mpv 0.35+); nothing else is known
        match lib.api {
            (1, 108..) | (2, _) => Ok(lib),
            (major, minor) => Err(Error::TooOld(format!("API {major}.{minor}"))),
        }
    })
}

/// Sets the C numeric locale, which mpv requires (it parses numbers with `strtod`). Call it
/// once from `main` before any other thread exists (`setlocale` is not thread-safe); Lucidra
/// never sets another locale, so this only guards against a toolkit or library that did.
pub fn use_c_numeric_locale() {
    #[cfg(unix)]
    // SAFETY: called from `main` before threads start (documented contract above).
    unsafe {
        libc::setlocale(libc::LC_NUMERIC, c"C".as_ptr());
    }
}

/// Where libmpv was loaded from and its client API version (Settings › About, logs).
pub fn library_info() -> Option<(PathBuf, (u32, u32))> {
    library().ok().map(|l| (l.from.clone(), l.api))
}

/// The sound outputs there are (mpv's name and the one to show), without a film: an mpv of its own, made
/// and gone within this call. Blocking (~50 ms). Nothing where there is no libmpv.
pub fn outputs() -> Vec<(String, String)> {
    let Ok(lib) = library() else {
        return Vec::new();
    };
    // SAFETY: mpv_create has no preconditions; NULL means it failed. The handle is this call's alone and is
    // destroyed once, at its end; the node is mpv's until it is freed, once, and read in between.
    unsafe {
        let handle = (lib.create)();
        if handle.is_null() {
            return Vec::new();
        }
        for (name, value) in [(c"config", c"no"), (c"vo", c"null"), (c"idle", c"yes")] {
            (lib.set_option_string)(handle, name.as_ptr(), value.as_ptr());
        }
        let mut list = Vec::new();
        if (lib.initialize)(handle) >= 0 {
            let mut node = std::mem::zeroed::<ffi::mpv_node>();
            let name = c"audio-device-list".as_ptr();
            let to = (&raw mut node).cast::<c_void>();
            if (lib.get_property)(handle, name, ffi::FORMAT_NODE, to) >= 0 {
                list = video::devices(&node);
                (lib.free_node_contents)(&raw mut node);
            }
        }
        (lib.terminate_destroy)(handle);
        list
    }
}

/// A file the caller asked mpv to play (`load`) or to continue with (`set_next`), matched to
/// mpv's playlist entry by the id `loadfile` replies with, so every event names the right file
/// even when loads race mpv (fast next / previous, a broken file replaced at once).
#[derive(Debug, Clone)]
struct Asked {
    /// The `reply_userdata` of its `loadfile`.
    reply: u64,
    path: CString,
    /// The path as the caller gave it: what every event names (never a round trip through
    /// mpv's bytes, which is lossy on Windows: the app matches events to its own path).
    file: PathBuf,
    /// mpv's playlist entry id: from the command's reply (or, for an mpv that does not return
    /// it, the next `START_FILE` after the reply).
    id: Option<i64>,
    replied: bool,
    /// Where to start (loads only).
    start: f64,
    /// Which part, should it be a disc.
    pick: crate::disc::Pick,
    /// The film already playing, opened again with its table (`video::quick`): the app is not told.
    again: bool,
}

impl Asked {
    fn is(&self, id: Option<i64>) -> bool {
        id.is_some() && self.id == id
    }
}

/// What the event thread and the callers share.
struct Shared {
    want_position: bool,
    paused: bool,
    /// A file is loaded (between its `FILE_LOADED` and its `END_FILE`).
    loaded: bool,
    /// The last `reply_userdata` handed out.
    replies: u64,
    /// The latest load, until mpv reports it loaded or failed.
    load: Option<Asked>,
    /// The preloaded next file (gapless), until it takes over or is replaced.
    next: Option<Asked>,
    /// What mpv plays now (entry id and path).
    current: Option<(i64, PathBuf)>,
    /// The entry of the last `START_FILE`.
    starting: Option<i64>,
    /// A server's songs whose address the event thread has still to find, and what was asked after them (it
    /// goes to mpv after them): by their replies.
    waiting: Vec<u64>,
    /// A song ended before the address of the next one was found: that one plays as soon as mpv has it.
    owed: bool,
}

/// One mpv handle and the library it came from: the calls both engines make (ADR 0012 §3).
struct Client {
    lib: &'static ffi::Lib,
    handle: *mut ffi::mpv_handle,
}

// SAFETY: `handle` is only used through libmpv's client API, which is thread-safe; its owner
// frees it once, after every thread that uses it has ended.
unsafe impl Send for Client {}
unsafe impl Sync for Client {}

struct Core {
    client: Client,
    shared: Mutex<Shared>,
    server: Option<crate::FindFile>,
    /// A server's songs, read by the app.
    feeds: feed::Feeds,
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

impl Client {
    /// `mpv_command_async` (queued; mpv copies the arguments); no reply wanted.
    fn command(&self, args: &[&CStr]) {
        self.command_with(0, args);
    }

    /// `mpv_command_async` whose `COMMAND_REPLY` carries `reply`.
    fn command_with(&self, reply: u64, args: &[&CStr]) {
        let mut ptrs: Vec<*const c_char> = args.iter().map(|a| a.as_ptr()).collect();
        ptrs.push(std::ptr::null());
        // SAFETY: a NULL-terminated array of valid C strings that outlive the call.
        unsafe { (self.lib.command_async)(self.handle, reply, ptrs.as_mut_ptr()) };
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
        self.set_double_with(0, name, value);
    }

    /// [`Client::set_double`] whose `SET_PROPERTY_REPLY` carries `reply`.
    fn set_double_with(&self, reply: u64, name: &CStr, value: f64) {
        let mut v = value;
        // SAFETY: DOUBLE data is a pointer to a double; mpv copies it before returning.
        unsafe {
            (self.lib.set_property_async)(
                self.handle,
                reply,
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

    /// A string property, read now (event threads only); bytes as mpv has them.
    fn get_string(&self, name: &CStr) -> Option<CString> {
        let mut p: *mut c_char = std::ptr::null_mut();
        // SAFETY: STRING writes a `char *` mpv allocated into `p`; freed with mpv_free below.
        let r = unsafe {
            (self.lib.get_property)(
                self.handle,
                name.as_ptr(),
                ffi::FORMAT_STRING,
                (&raw mut p).cast::<c_void>(),
            )
        };
        if r < 0 || p.is_null() {
            return None;
        }
        // SAFETY: a NUL-terminated string mpv allocated; copied, then freed once.
        let s = unsafe { CStr::from_ptr(p) }.to_owned();
        unsafe { (self.lib.free)(p.cast()) };
        Some(s)
    }

    /// An integer property, read now (event threads only).
    fn get_i64(&self, name: &CStr) -> Option<i64> {
        let mut v = 0i64;
        // SAFETY: INT64 writes one int64 into `v`.
        let r = unsafe {
            (self.lib.get_property)(
                self.handle,
                name.as_ptr(),
                ffi::FORMAT_INT64,
                (&raw mut v).cast::<c_void>(),
            )
        };
        (r >= 0).then_some(v)
    }

    fn error_text(&self, code: c_int) -> String {
        // SAFETY: mpv_error_string returns a static string (checked for NULL all the same).
        let p = unsafe { (self.lib.error_string)(code) };
        if p.is_null() {
            return format!("mpv error {code}");
        }
        // SAFETY: a NUL-terminated static string.
        unsafe { CStr::from_ptr(p) }.to_string_lossy().into_owned()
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
        // SAFETY: mpv_create has no preconditions; NULL means it failed.
        let handle = unsafe { (lib.create)() };
        if handle.is_null() {
            return Err(Error::Init("mpv_create returned nothing".into()));
        }
        let core = Arc::new(Core {
            client: Client { lib, handle },
            shared: Mutex::new(Shared {
                want_position: false,
                paused: false,
                loaded: false,
                replies: 0,
                load: None,
                next: None,
                current: None,
                starting: None,
                waiting: Vec::new(),
                owed: false,
            }),
            server: options.server,
            feeds: feed::Feeds::default(),
        });
        let mut opts: Vec<(&CStr, CString)> = vec![
            // audio only: no window, no GPU, no cover-art "video", no user config or scripts
            (c"vo", c"null".into()),
            (c"vid", c"no".into()),
            (c"audio-display", c"no".into()),
            (c"ytdl", c"no".into()),
            // a playlist or EDL file named like music is not followed: it could point at a
            // URL and turn a local file into a network request (AGENTS.md rule 4)
            // (it also holds for the next song, which mpv opens ahead without that song's own options,
            // `sound_alone`: keep it for the whole engine)
            (c"access-references", c"no".into()),
            (c"config", c"no".into()),
            (c"load-scripts", c"no".into()),
            (c"input-default-bindings", c"no".into()),
            (c"terminal", c"no".into()),
            (c"idle", c"yes".into()),
            (c"keep-open", c"no".into()),
            (c"audio-client-name", c"Nyra".into()),
            (c"replaygain-clip", c"yes".into()),
            (c"volume-max", c"100".into()),
            // nothing looked up or loaded beside the file: no subtitle, audio or cover-art
            // files next to it, no stats / console scripts, no auto profiles
            (c"sub-auto", c"no".into()),
            (c"audio-file-auto", c"no".into()),
            (c"cover-art-auto", c"no".into()),
            (c"load-stats-overlay", c"no".into()),
            (c"load-osd-console", c"no".into()),
            (c"load-auto-profiles", c"no".into()),
            // (a server's song: nothing else comes from the net)
            (c"demuxer-max-bytes", c"48MiB".into()),
            (c"demuxer-max-back-bytes", c"16MiB".into()),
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
        // SAFETY: in `core`, which every thread that destroys the handle holds until after it did.
        unsafe { core.feeds.install(&core.client) };
        // SAFETY: valid names; observation ids 1–3.
        unsafe {
            (lib.observe_property)(handle, 1, c"pause".as_ptr(), ffi::FORMAT_FLAG);
            (lib.observe_property)(handle, 2, c"duration".as_ptr(), ffi::FORMAT_DOUBLE);
            (lib.observe_property)(handle, 3, c"idle-active".as_ptr(), ffi::FORMAT_FLAG);
        }
        let idle_after = options.idle_after;
        let spawned = {
            let core = core.clone();
            std::thread::Builder::new()
                .name("lucidra-mpv-events".into())
                .spawn(move || events(&core, idle_after, &on_event))
        };
        let thread = match spawned {
            Ok(t) => t,
            Err(e) => {
                // SAFETY: no event thread exists; nothing else uses the handle.
                unsafe { (lib.terminate_destroy)(handle) };
                return Err(Error::Init(e.to_string()));
            }
        };
        Ok(Mpv {
            core,
            thread: Some(thread),
        })
    }

    /// Asks mpv to quit, waits for the event thread to end, then frees the handle; blocks for
    /// as long as mpv takes to close its audio output (tens of ms). For tests,
    /// `--self-test-audio` and app exit; dropping an [`Mpv`] does the same on a reaper thread,
    /// so the UI thread never waits for it.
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
        (c"replaygain", CString::from(replaygain(o.replaygain))),
        (c"volume", cstring(&o.volume.min(100).to_string())),
        (c"mute", yes_no(o.muted)),
    ]
}

/// mpv's `replaygain` value.
fn replaygain(rg: ReplayGain) -> &'static CStr {
    match rg {
        ReplayGain::Off => c"no",
        ReplayGain::Track => c"track",
        ReplayGain::Album => c"album",
    }
}

fn cstring(s: &str) -> CString {
    CString::new(s.replace('\0', "")).unwrap_or_default()
}

/// A path as mpv takes it: the bytes on Unix (any file name works), UTF-8 on Windows (mpv
/// converts to UTF-16 itself).
// ponytail: a Windows name with an unpaired UTF-16 surrogate (not valid Unicode; Explorer cannot
// make one) is converted lossily and fails to open with mpv's message; pass it as a
// `\\?\` wide path once mpv's API takes one.
fn path_c(path: &Path) -> CString {
    if lucidra_core::film::is_link(path) {
        return cstring(&path.to_string_lossy());
    }
    // (a server's item is no path: mpv, newer ones, would make one of it. An address of no kind mpv knows is
    // left as it is until `on_load` gives the real one.)
    if let Some(at) = lucidra_core::remote::parse(path) {
        let hex = lucidra_core::remote::hex;
        return cstring(&format!(
            "nyra-item://{}/{}",
            hex(&at.source),
            hex(&at.item)
        ));
    }
    // (nor is a song on an audio CD)
    if let Some((disc, song)) = lucidra_core::cd::parse(path) {
        return cstring(&format!("nyra-item://cd/{disc}/{song}"));
    }
    // mpv opens the file later on its own thread; resolve a relative path against the caller's
    // working directory now, so a later directory change cannot break it (CI run 47661723831).
    let abs = std::path::absolute(path);
    let path = abs.as_deref().unwrap_or(path);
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

impl Mpv {
    /// Leaves the file asked for with `reply` to the event thread: a server's song or a CD's, still to
    /// be found, or what was asked for after one.
    fn later(&self, path: &Path, reply: u64) -> bool {
        let mut s = self.core.shared();
        if !lucidra_core::is_given(path) && s.waiting.is_empty() && !s.owed {
            return false;
        }
        s.waiting.push(reply);
        drop(s);
        self.wake();
        true
    }

    /// The event thread looks at what is shared at once.
    fn wake(&self) {
        // SAFETY: a live handle.
        unsafe { (self.core.lib.wakeup)(self.core.handle) };
    }
}

/// This libmpv cannot take a file from the app.
const TOO_OLD: &str = "server: the player library is too old";

/// The options of a server's song: sound in one file, read by the app, and nothing else. A list of pieces (HLS,
/// a playlist, a cue sheet) may name another computer or a file here, and what is on a server need not be its
/// owner's own.
fn sound_alone() -> CString {
    const KINDS: &str = "mp3,flac,ogg,wav,w64,aac,mov,mp4,m4a,3gp,3g2,mj2,matroska,webm,aiff,ape,wv,asf,mpc,\
                         mpc8,tta,dsf,iff,caf,ac3,eac3,dts,amr,au,tak";
    // (its bytes come through mpv: FFmpeg itself opens nothing)
    const WAYS: &str = "data";
    // (`%n%`: mpv's quoting of a value with commas in it, here twice over)
    let quoted = |t: &str| format!("%{}%{t}", t.len());
    let only = format!(
        "format_whitelist={},protocol_whitelist={}",
        quoted(KINDS),
        quoted(WAYS)
    );
    cstring(&format!("demuxer=lavf,demuxer-lavf-o={}", quoted(&only)))
}

/// Gives mpv the next file that waits for the event thread (it may block on a server).
fn send_waiting(core: &Core, on_event: &dyn Fn(Event)) {
    let of = |s: &Shared, reply: u64| {
        let (load, next) = (s.load.as_ref(), s.next.as_ref());
        (load.filter(|a| a.reply == reply).map(|a| (a.clone(), true))).or_else(|| {
            next.filter(|a| a.reply == reply)
                .map(|a| (a.clone(), false))
        })
    };
    let (reply, asked) = {
        let mut s = core.shared();
        let Some(&reply) = s.waiting.first() else {
            // (the next song was taken out of the queue while it was waited for)
            if s.owed && s.next.is_none() {
                s.owed = false;
                drop(s);
                on_event(Event::Ended);
            }
            return;
        };
        (reply, of(&s, reply))
    };
    // (`None`: another was asked for meanwhile)
    let at = asked
        .as_ref()
        .map(|(a, _)| match lucidra_core::is_given(&a.file) {
            false => Ok(a.path.clone()),
            true => (core.server.ok_or("no server".into()))
                .and_then(|find| find(&a.file))
                .and_then(|song| (core.feeds.offer(&song, false)).ok_or(TOO_OLD.into())),
        });
    let mut s = core.shared();
    s.waiting.retain(|r| *r != reply);
    let (Some((a, load)), Some(at), true) = (asked, at, of(&s, reply).is_some()) else {
        return;
    };
    // (the song before may have ended while the address was looked for, its end not read yet: as long as the app
    // was not told of the end, the next one is to play)
    let goes_on = std::mem::take(&mut s.owed) || s.loaded || s.load.is_some();
    let how = match (load, goes_on) {
        (true, _) => c"replace",
        (false, true) => c"append-play",
        (false, false) => c"append",
    };
    match at {
        // (sent with the lock held: what is asked for next comes after it)
        Ok(at) if lucidra_core::is_given(&a.file) => {
            let only = sound_alone();
            let mut args = vec![c"loadfile", &*at, how];
            // (an argument more since mpv 0.38: where in the list, -1 for its end)
            if core.lib.api >= (2, 3) {
                args.push(c"-1");
            }
            args.push(&only);
            core.command_with(reply, &args);
        }
        Ok(at) => core.command_with(reply, &[c"loadfile", &at, how]),
        Err(message) if load => {
            s.load = None;
            drop(s);
            // (what plays is not what was asked for any more)
            core.command(&[c"stop"]);
            on_event(Event::Failed {
                path: a.file,
                message,
            });
        }
        // (an address that opens nothing: it fails when its turn comes, and the app goes on to the one after)
        Err(_) => core.command_with(reply, &[c"loadfile", &a.path, how]),
    }
}

impl PlaybackEngine for Mpv {
    fn load(&self, path: &Path, start: f64, paused: bool) {
        let p = path_c(path);
        let reply = {
            let mut s = self.core.shared();
            s.replies += 1;
            s.load = Some(Asked {
                pick: Default::default(),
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
            });
            s.next = None;
            s.owed = false;
            s.replies
        };
        self.core.set_flag(c"pause", paused);
        if !self.later(path, reply) {
            self.core
                .command_with(reply, &[c"loadfile", &p, c"replace"]);
        }
    }

    fn set_next(&self, path: Option<&Path>) {
        let next = path.map(path_c);
        let reply = {
            let mut s = self.core.shared();
            s.replies += 1;
            let reply = s.replies;
            s.next = next.clone().map(|c| Asked {
                pick: Default::default(),
                reply,
                again: false,
                path: c,
                file: path.map(Path::to_path_buf).unwrap_or_default(),
                id: None,
                replied: false,
                start: 0.0,
            });
            reply
        };
        // mpv's playlist: what plays, then the next one (ADR 0010 §6)
        self.core.command(&[c"playlist-clear"]);
        if next.is_none() {
            self.wake();
        }
        if let (Some(n), Some(path)) = (&next, path)
            && !self.later(path, reply)
        {
            self.core.command_with(reply, &[c"loadfile", n, c"append"]);
        }
    }

    fn set_paused(&self, paused: bool) {
        self.core.set_flag(c"pause", paused);
    }

    fn seek(&self, secs: f64) {
        if !secs.is_finite() {
            return;
        }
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
            self.wake();
        }
    }

    fn stop(&self) {
        {
            let mut s = self.core.shared();
            s.next = None;
            s.load = None;
            s.waiting.clear();
            s.owed = false;
        }
        self.core.command(&[c"stop"]);
    }
}

/// How long until the position's next whole second (a timecode changes then), at least 50 ms.
#[allow(clippy::disallowed_methods)] // (never more than a second, whatever `t` is)
fn to_next_second(t: f64) -> Duration {
    let left = (t.floor() + 1.0 - t).max(0.05) + 0.005;
    Duration::from_secs_f64(left)
}

/// The event thread: waits for mpv's events (blocking while nothing plays), turns them into
/// [`Event`]s, and — while playing and wanted — reads the position when its whole second
/// changes (about once a second; ADR 0010 §4). Never spins: every wait has a future deadline or
/// none.
fn events(core: &Core, idle_after: Duration, on_event: &dyn Fn(Event)) {
    let mut next_position: Option<Instant> = None;
    let mut idle_since = Some(Instant::now());
    let mut idle_told = false;
    loop {
        send_waiting(core, on_event);
        let (playing, wanted, waiting) = {
            let s = core.shared();
            (
                s.loaded && !s.paused,
                s.want_position,
                !s.waiting.is_empty(),
            )
        };
        if !(playing && wanted) {
            next_position = None;
        }
        let now = Instant::now();
        let timeout = match (playing, wanted, idle_since) {
            _ if waiting => 0.0,
            (true, true, _) => {
                next_position.map_or(0.0, |t| t.saturating_duration_since(now).as_secs_f64())
            }
            (false, _, Some(since)) if !idle_told => {
                idle_after.saturating_sub(since.elapsed()).as_secs_f64()
            }
            _ => -1.0,
        };
        // SAFETY: the handle lives until this thread has ended (see `Mpv`).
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
                let failed = ev.error < 0;
                if let Some(l) = s.load.as_mut().filter(|l| l.reply == ev.reply_userdata) {
                    l.replied = true;
                    l.id = id;
                    if failed {
                        let path = l.file.clone();
                        s.load = None;
                        drop(s);
                        on_event(Event::Failed {
                            path,
                            message: core.error_text(ev.error),
                        });
                        continue;
                    }
                } else if let Some(n) = s.next.as_mut().filter(|n| n.reply == ev.reply_userdata) {
                    n.replied = true;
                    n.id = id;
                    if failed {
                        s.next = None; // nothing preloaded: the end of the current file ends it
                    }
                }
            }
            ffi::EVENT_START_FILE if !ev.data.is_null() => {
                // SAFETY: START_FILE carries an mpv_event_start_file.
                let id =
                    unsafe { (*(ev.data as *const ffi::mpv_event_start_file)).playlist_entry_id };
                let mut s = core.shared();
                s.starting = Some(id);
                // (an mpv whose loadfile does not reply with the entry id: the first entry that
                // starts after the reply is that load's — a replace starts at once)
                if let Some(l) = s.load.as_mut().filter(|l| l.replied && l.id.is_none()) {
                    l.id = Some(id);
                } else if let Some(n) = s.next.as_mut().filter(|n| n.replied && n.id.is_none()) {
                    n.id = Some(id);
                }
            }
            ffi::EVENT_FILE_LOADED => {
                let mut s = core.shared();
                let id = s.starting;
                let duration = core.get_double(c"duration");
                let event = if let Some(l) = s.load.clone().filter(|l| l.is(id)) {
                    s.load = None;
                    s.loaded = true;
                    s.current = id.map(|i| (i, l.file.clone()));
                    if l.start > 0.0 {
                        let to = cstring(&format!("{:.3}", l.start));
                        core.command(&[c"seek", &to, c"absolute"]);
                    }
                    Event::Started {
                        path: l.file.clone(),
                        duration,
                    }
                } else if s.load.is_none()
                    && let Some(n) = s.next.clone().filter(|n| n.is(id))
                {
                    s.next = None;
                    s.loaded = true;
                    s.current = id.map(|i| (i, n.file.clone()));
                    Event::Advanced {
                        path: n.file.clone(),
                        duration,
                    }
                } else {
                    // a file replaced before it loaded (a newer load is on its way): nothing to say
                    continue;
                };
                drop(s);
                next_position = None;
                on_event(event);
            }
            ffi::EVENT_END_FILE if !ev.data.is_null() => {
                // SAFETY: END_FILE carries an mpv_event_end_file.
                let end = unsafe { &*(ev.data as *const ffi::mpv_event_end_file) };
                let id = Some(end.playlist_entry_id);
                let mut s = core.shared();
                let error = end.reason == ffi::END_ERROR;
                let message = || core.error_text(end.error);
                let mut out = Vec::new();
                if let Some(l) = s.load.clone().filter(|l| l.is(id)) {
                    // the load itself ended before it loaded (it could not be opened)
                    s.load = None;
                    s.loaded = false;
                    if error || end.reason == ffi::END_EOF {
                        out.push(Event::Failed {
                            path: l.file.clone(),
                            message: message(),
                        });
                    }
                } else if let Some((_, file)) = s.current.clone().filter(|(c, _)| Some(*c) == id) {
                    s.loaded = false;
                    match end.reason {
                        ffi::END_EOF if s.next.is_none() && s.load.is_none() => {
                            out.push(Event::Ended)
                        }
                        ffi::END_EOF => {
                            let next = s.next.as_ref().map(|n| n.reply);
                            s.owed = next.is_some_and(|r| s.waiting.contains(&r));
                        }
                        ffi::END_ERROR => out.push(Event::Failed {
                            path: file,
                            message: message(),
                        }),
                        _ => {}
                    }
                } else if let Some(n) = s.next.clone().filter(|n| n.is(id)) {
                    // the preloaded next one could not take over: say it did, then that it failed
                    // (the app moves to its row, marks it and skips on)
                    s.next = None;
                    s.loaded = false;
                    s.current = id.map(|i| (i, n.file.clone()));
                    if error {
                        out.push(Event::Advanced {
                            path: n.file.clone(),
                            duration: None,
                        });
                        out.push(Event::Failed {
                            path: n.file.clone(),
                            message: message(),
                        });
                    }
                }
                drop(s);
                for e in out {
                    on_event(e);
                }
            }
            ffi::EVENT_PLAYBACK_RESTART => {
                // a seek finished (or playback began): one position, whatever the state
                if let Some(t) = core.get_double(c"time-pos") {
                    next_position = Some(Instant::now() + to_next_second(t));
                    on_event(Event::Position(t.max(0.0)));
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
                    // SAFETY: FLAG data points at an int.
                    (3, ffi::FORMAT_FLAG)
                        if !p.data.is_null() && unsafe { *(p.data as *const c_int) } != 0 =>
                    {
                        // mpv has nothing to play (stopped, or the playlist ran out)
                        core.shared().loaded = false;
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
            let now = Instant::now();
            if wanted && next_position.is_none_or(|t| now >= t) {
                // (a failed read waits a second too: never a zero-timeout loop)
                next_position = Some(
                    now + match core.get_double(c"time-pos") {
                        Some(t) => {
                            on_event(Event::Position(t.max(0.0)));
                            to_next_second(t)
                        }
                        None => Duration::from_secs(1),
                    },
                );
            }
        } else {
            let since = *idle_since.get_or_insert_with(Instant::now);
            if !idle_told && since.elapsed() >= idle_after {
                idle_told = true;
                on_event(Event::IdleTimeout);
            }
        }
    }
}
