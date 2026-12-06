// SPDX-License-Identifier: GPL-3.0-or-later
//! The slice of libmpv's client API (`mpv/client.h`, API 1.108 and 2.x) Lucidra's audio uses,
//! resolved at run time (ADR 0010 §2): the app never links libmpv, so it starts without it.
//!
//! Every function here is part of the stable client API since mpv 0.33 (client API 1.108) and
//! unchanged in libmpv 2 (mpv 0.35+). Struct layouts are the documented ones.
#![allow(non_camel_case_types)]

use std::ffi::{c_char, c_double, c_int, c_ulong, c_void};
use std::path::{Path, PathBuf};

use libloading::Library;

#[repr(C)]
pub struct mpv_handle {
    _private: [u8; 0],
}

pub const FORMAT_STRING: c_int = 1;
pub const FORMAT_FLAG: c_int = 3;
pub const FORMAT_DOUBLE: c_int = 5;

pub const EVENT_NONE: c_int = 0;
pub const EVENT_SHUTDOWN: c_int = 1;
pub const EVENT_START_FILE: c_int = 6;
pub const EVENT_END_FILE: c_int = 7;
pub const EVENT_FILE_LOADED: c_int = 8;
pub const EVENT_PLAYBACK_RESTART: c_int = 21;
pub const EVENT_PROPERTY_CHANGE: c_int = 22;

pub const END_EOF: c_int = 0;
pub const END_ERROR: c_int = 4;

#[repr(C)]
pub struct mpv_event {
    pub event_id: c_int,
    pub error: c_int,
    pub reply_userdata: u64,
    pub data: *mut c_void,
}

#[repr(C)]
pub struct mpv_event_property {
    pub name: *const c_char,
    pub format: c_int,
    pub data: *mut c_void,
}

/// The leading fields of `mpv_event_end_file` (the only ones read; stable since 1.0).
#[repr(C)]
pub struct mpv_event_end_file {
    pub reason: c_int,
    pub error: c_int,
}

type Create = unsafe extern "C" fn() -> *mut mpv_handle;
type Initialize = unsafe extern "C" fn(*mut mpv_handle) -> c_int;
type TerminateDestroy = unsafe extern "C" fn(*mut mpv_handle);
type SetOptionString = unsafe extern "C" fn(*mut mpv_handle, *const c_char, *const c_char) -> c_int;
type CommandAsync = unsafe extern "C" fn(*mut mpv_handle, u64, *mut *const c_char) -> c_int;
type SetPropertyAsync =
    unsafe extern "C" fn(*mut mpv_handle, u64, *const c_char, c_int, *mut c_void) -> c_int;
type GetProperty =
    unsafe extern "C" fn(*mut mpv_handle, *const c_char, c_int, *mut c_void) -> c_int;
type ObserveProperty = unsafe extern "C" fn(*mut mpv_handle, u64, *const c_char, c_int) -> c_int;
type WaitEvent = unsafe extern "C" fn(*mut mpv_handle, c_double) -> *mut mpv_event;
type Wakeup = unsafe extern "C" fn(*mut mpv_handle);
type ErrorString = unsafe extern "C" fn(c_int) -> *const c_char;
type Free = unsafe extern "C" fn(*mut c_void);
type ClientApiVersion = unsafe extern "C" fn() -> c_ulong;

/// libmpv, loaded, with the functions resolved. Lives for the process (a `OnceLock` in
/// `mpv::library`), so the function pointers never outlive the library.
pub struct Lib {
    pub create: Create,
    pub initialize: Initialize,
    pub terminate_destroy: TerminateDestroy,
    pub set_option_string: SetOptionString,
    pub command_async: CommandAsync,
    pub set_property_async: SetPropertyAsync,
    pub get_property: GetProperty,
    pub observe_property: ObserveProperty,
    pub wait_event: WaitEvent,
    pub wakeup: Wakeup,
    pub error_string: ErrorString,
    pub free: Free,
    /// Where it was loaded from (About, error details).
    pub from: PathBuf,
    /// `major.minor` of the client API.
    pub api: (u32, u32),
    _lib: Library,
}

// SAFETY: the struct holds plain function pointers into a library that stays loaded as long as
// the struct; libmpv's client API is thread-safe (client.h: "all functions are thread-safe").
unsafe impl Send for Lib {}
unsafe impl Sync for Lib {}

/// The names to try, most specific first: next to the executable (what the installers ship),
/// then the system's.
pub fn candidates(exe_dir: Option<&Path>) -> Vec<PathBuf> {
    let mut out = Vec::new();
    #[cfg(windows)]
    let (local, system): (&[&str], &[&str]) = (
        &["libmpv-2.dll", "mpv-2.dll", "mpv-1.dll"],
        &["libmpv-2.dll", "mpv-2.dll", "mpv-1.dll"],
    );
    #[cfg(target_os = "macos")]
    let (local, system): (&[&str], &[&str]) = (
        &[
            "../libs/libmpv.2.dylib",
            "../Frameworks/libmpv.2.dylib",
            "libmpv.2.dylib",
        ],
        &[
            "libmpv.2.dylib",
            "libmpv.dylib",
            "/opt/homebrew/lib/libmpv.2.dylib",
            "/usr/local/lib/libmpv.2.dylib",
        ],
    );
    #[cfg(all(unix, not(target_os = "macos")))]
    let (local, system): (&[&str], &[&str]) = (
        &[
            "../lib/libmpv.so.2",
            "../lib/libmpv.so.1",
            "libmpv.so.2",
            "libmpv.so.1",
        ],
        &["libmpv.so.2", "libmpv.so.1", "libmpv.so"],
    );
    if let Some(dir) = exe_dir {
        out.extend(local.iter().map(|n| dir.join(n)));
    }
    out.extend(system.iter().map(PathBuf::from));
    out
}

/// Loads libmpv from the first of `candidates` that loads and resolves. The error lists what
/// was tried (shown under "Show details" on the error card).
pub fn load(candidates: &[PathBuf]) -> Result<Lib, String> {
    let mut tried = Vec::new();
    for path in candidates {
        // a relative name goes to the OS search; a path that is not there is skipped quietly
        if path.is_absolute() && !path.exists() {
            continue;
        }
        // SAFETY: loading libmpv runs its (and FFmpeg's) initialisers, which have no
        // preconditions on our side.
        match unsafe { Library::new(path) } {
            Ok(lib) => match resolve(lib, path) {
                Ok(lib) => return Ok(lib),
                Err(e) => tried.push(format!("{}: {e}", path.display())),
            },
            Err(e) => tried.push(format!("{}: {e}", path.display())),
        }
    }
    Err(tried.join("\n"))
}

fn resolve(lib: Library, from: &Path) -> Result<Lib, libloading::Error> {
    // SAFETY: each symbol is looked up by its client.h name and given its client.h signature.
    unsafe {
        let version: ClientApiVersion = *lib.get(b"mpv_client_api_version\0")?;
        let v = version();
        Ok(Lib {
            create: *lib.get(b"mpv_create\0")?,
            initialize: *lib.get(b"mpv_initialize\0")?,
            terminate_destroy: *lib.get(b"mpv_terminate_destroy\0")?,
            set_option_string: *lib.get(b"mpv_set_option_string\0")?,
            command_async: *lib.get(b"mpv_command_async\0")?,
            set_property_async: *lib.get(b"mpv_set_property_async\0")?,
            get_property: *lib.get(b"mpv_get_property\0")?,
            observe_property: *lib.get(b"mpv_observe_property\0")?,
            wait_event: *lib.get(b"mpv_wait_event\0")?,
            wakeup: *lib.get(b"mpv_wakeup\0")?,
            error_string: *lib.get(b"mpv_error_string\0")?,
            free: *lib.get(b"mpv_free\0")?,
            from: from.to_path_buf(),
            api: ((v >> 16) as u32, (v & 0xffff) as u32),
            _lib: lib,
        })
    }
}
