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
pub const FORMAT_INT64: c_int = 4;
pub const FORMAT_DOUBLE: c_int = 5;
pub const FORMAT_NODE_MAP: c_int = 8;

pub const EVENT_SHUTDOWN: c_int = 1;
pub const EVENT_COMMAND_REPLY: c_int = 5;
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

/// The leading fields of `mpv_event_end_file` (the only ones read; `playlist_entry_id` since
/// client API 1.108).
#[repr(C)]
pub struct mpv_event_end_file {
    pub reason: c_int,
    pub error: c_int,
    pub playlist_entry_id: i64,
}

/// `mpv_event_start_file` (client API 1.108).
#[repr(C)]
pub struct mpv_event_start_file {
    pub playlist_entry_id: i64,
}

/// `mpv_node`: a tagged union (8 bytes of value, then the format).
#[repr(C)]
pub struct mpv_node {
    pub u: mpv_node_value,
    pub format: c_int,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub union mpv_node_value {
    pub string: *mut c_char,
    pub flag: c_int,
    pub int64: i64,
    pub double_: f64,
    pub list: *mut mpv_node_list,
}

/// `mpv_node_list` (arrays and maps; `keys` only for maps).
#[repr(C)]
pub struct mpv_node_list {
    pub num: c_int,
    pub values: *mut mpv_node,
    pub keys: *mut *mut c_char,
}

/// `mpv_event_command`: a command's result (`loadfile` gives `{playlist_entry_id}`).
#[repr(C)]
pub struct mpv_event_command {
    pub result: mpv_node,
}

/// The `int64` under `key` in a node map, if any.
///
/// # Safety
/// `node` must be a node mpv handed over (valid until the next `mpv_wait_event`).
pub unsafe fn node_map_i64(node: &mpv_node, key: &std::ffi::CStr) -> Option<i64> {
    if node.format != FORMAT_NODE_MAP {
        return None;
    }
    // SAFETY: a NODE_MAP's `list` is a valid mpv_node_list with `num` values and keys.
    unsafe {
        let list = node.u.list.as_ref()?;
        for i in 0..usize::try_from(list.num).ok()? {
            let k = *list.keys.add(i);
            let v = &*list.values.add(i);
            if !k.is_null() && std::ffi::CStr::from_ptr(k) == key && v.format == FORMAT_INT64 {
                return Some(v.u.int64);
            }
        }
    }
    None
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
    // Windows: only next to lucidra.exe — never the working folder or PATH, where anyone
    // could plant a libmpv-2.dll (`open` restricts the search the same way)
    #[cfg(windows)]
    let (local, system): (&[&str], &[&str]) = (&["libmpv-2.dll", "mpv-2.dll"], &[]);
    #[cfg(target_os = "macos")]
    let (local, system): (&[&str], &[&str]) = (
        &["../libs/libmpv.2.dylib", "../Frameworks/libmpv.2.dylib"],
        // (absolute paths only: no bare name for dyld to look up)
        &[
            "/opt/homebrew/lib/libmpv.2.dylib",
            "/usr/local/lib/libmpv.2.dylib",
            "/opt/local/lib/libmpv.2.dylib",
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
        match open(path) {
            Ok(lib) => match resolve(lib, path) {
                Ok(lib) => return Ok(lib),
                Err(e) => tried.push(format!("{}: {e}", path.display())),
            },
            Err(e) => tried.push(format!("{}: {e}", path.display())),
        }
    }
    Err(tried.join("\n"))
}

/// Opens one candidate. Windows: the DLL's own folder, the app's folder and System32 only
/// (`LOAD_LIBRARY_SEARCH_*`), for it and for the DLLs it needs.
fn open(path: &Path) -> Result<Library, libloading::Error> {
    #[cfg(windows)]
    {
        use libloading::os::windows as win;
        let flags = win::LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR
            | win::LOAD_LIBRARY_SEARCH_APPLICATION_DIR
            | win::LOAD_LIBRARY_SEARCH_SYSTEM32;
        // SAFETY: loading libmpv runs its (and FFmpeg's) initialisers, which have no
        // preconditions on our side.
        unsafe { win::Library::load_with_flags(path, flags) }.map(Library::from)
    }
    #[cfg(not(windows))]
    // SAFETY: as above.
    unsafe {
        Library::new(path)
    }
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
