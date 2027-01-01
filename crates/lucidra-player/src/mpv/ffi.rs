// SPDX-License-Identifier: GPL-3.0-or-later
//! The slice of libmpv's client API (`mpv/client.h`, API 1.108 and 2.x) and render API
//! (`mpv/render.h`, ADR 0012) Lucidra uses, resolved at run time (ADR 0010 §2): the app never
//! links libmpv, so it starts without it.
//!
//! Every function here is part of the stable API since mpv 0.33 (client API 1.108; the render API
//! since 0.28) and unchanged in libmpv 2 (mpv 0.35+). Struct layouts are the documented ones.
#![allow(non_camel_case_types)]

use std::ffi::{c_char, c_double, c_int, c_ulong, c_void};
use std::path::{Path, PathBuf};

use libloading::Library;

#[repr(C)]
pub struct mpv_handle {
    _private: [u8; 0],
}

#[repr(C)]
pub struct mpv_render_context {
    _private: [u8; 0],
}

pub const FORMAT_STRING: c_int = 1;
pub const FORMAT_FLAG: c_int = 3;
pub const FORMAT_INT64: c_int = 4;
pub const FORMAT_DOUBLE: c_int = 5;
pub const FORMAT_NODE: c_int = 6;
pub const FORMAT_NODE_ARRAY: c_int = 7;
pub const ERROR_LOADING_FAILED: c_int = -13;
pub const ERROR_GENERIC: c_int = -20;
pub const FORMAT_NODE_MAP: c_int = 8;

/// `mpv_render_param_type` values (render.h).
pub const RENDER_PARAM_INVALID: c_int = 0;
pub const RENDER_PARAM_API_TYPE: c_int = 1;
#[cfg(windows)]
pub const RENDER_PARAM_OPENGL_INIT: c_int = 2;
#[cfg(windows)]
pub const RENDER_PARAM_OPENGL_FBO: c_int = 3;
#[cfg(windows)]
pub const RENDER_PARAM_SKIP_RENDERING: c_int = 13;
pub const RENDER_PARAM_SW_SIZE: c_int = 17;
pub const RENDER_PARAM_SW_FORMAT: c_int = 18;
pub const RENDER_PARAM_SW_STRIDE: c_int = 19;
pub const RENDER_PARAM_SW_POINTER: c_int = 20;
/// `mpv_render_context_update` flag: a new frame should be rendered.
pub const RENDER_UPDATE_FRAME: u64 = 1;

/// `mpv_render_param`: a type and a pointer to its value.
#[repr(C)]
pub struct mpv_render_param {
    pub kind: c_int,
    pub data: *mut c_void,
}

pub const EVENT_SHUTDOWN: c_int = 1;
pub const EVENT_SET_PROPERTY_REPLY: c_int = 4;
pub const EVENT_COMMAND_REPLY: c_int = 5;
pub const EVENT_START_FILE: c_int = 6;
pub const EVENT_END_FILE: c_int = 7;
pub const EVENT_FILE_LOADED: c_int = 8;
pub const EVENT_VIDEO_RECONFIG: c_int = 17;
pub const EVENT_PLAYBACK_RESTART: c_int = 21;
pub const EVENT_PROPERTY_CHANGE: c_int = 22;
pub const EVENT_HOOK: c_int = 25;

pub const END_EOF: c_int = 0;
pub const END_ERROR: c_int = 4;
pub const END_REDIRECT: c_int = 5;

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
    /// `END_REDIRECT`: the first entry of the list the file turned out to be.
    pub playlist_insert_id: i64,
}

/// `mpv_event_hook`: a hook the client registered is running; mpv waits for
/// `mpv_hook_continue(id)`.
#[repr(C)]
pub struct mpv_event_hook {
    pub name: *const c_char,
    pub id: u64,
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
    // SAFETY: forwarded.
    let v = unsafe { node_get(node, key) }?;
    match v.format {
        // SAFETY: an INT64 node holds `int64`.
        FORMAT_INT64 => Some(unsafe { v.u.int64 }),
        _ => None,
    }
}

/// The value under `key` in a node map, if any.
///
/// # Safety
/// `node` must be a valid node (mpv's, alive for `'a`).
pub unsafe fn node_get<'a>(node: &'a mpv_node, key: &std::ffi::CStr) -> Option<&'a mpv_node> {
    if node.format != FORMAT_NODE_MAP {
        return None;
    }
    // SAFETY: a NODE_MAP's `list` is a valid mpv_node_list with `num` values and keys.
    unsafe {
        let list = node.u.list.as_ref()?;
        for i in 0..usize::try_from(list.num).ok()? {
            let k = *list.keys.add(i);
            if !k.is_null() && std::ffi::CStr::from_ptr(k) == key {
                return Some(&*list.values.add(i));
            }
        }
    }
    None
}

/// The items of a node array (empty for anything else).
///
/// # Safety
/// `node` must be a valid node (mpv's, alive for `'a`).
pub unsafe fn node_items(node: &mpv_node) -> &[mpv_node] {
    if node.format != FORMAT_NODE_ARRAY {
        return &[];
    }
    // SAFETY: a NODE_ARRAY's `list` holds `num` values.
    unsafe {
        match node.u.list.as_ref() {
            Some(list) if list.num > 0 && !list.values.is_null() => {
                std::slice::from_raw_parts(list.values, list.num as usize)
            }
            _ => &[],
        }
    }
}

/// A node's text (STRING), its number (INT64, DOUBLE) or its flag (FLAG).
///
/// # Safety
/// `node` must be a valid node.
pub unsafe fn node_str(node: &mpv_node) -> Option<String> {
    // SAFETY: a STRING node holds a NUL-terminated string.
    (node.format == FORMAT_STRING && unsafe { !node.u.string.is_null() }).then(|| unsafe {
        std::ffi::CStr::from_ptr(node.u.string)
            .to_string_lossy()
            .into_owned()
    })
}

/// # Safety
/// `node` must be a valid node.
pub unsafe fn node_i64(node: &mpv_node) -> Option<i64> {
    // SAFETY: the union member that `format` names.
    unsafe {
        match node.format {
            FORMAT_INT64 => Some(node.u.int64),
            FORMAT_DOUBLE if node.u.double_.is_finite() => Some(node.u.double_ as i64),
            _ => None,
        }
    }
}

/// # Safety
/// `node` must be a valid node.
pub unsafe fn node_f64(node: &mpv_node) -> Option<f64> {
    // SAFETY: the union member that `format` names.
    unsafe {
        match node.format {
            FORMAT_DOUBLE if node.u.double_.is_finite() => Some(node.u.double_),
            FORMAT_INT64 => Some(node.u.int64 as f64),
            _ => None,
        }
    }
}

/// # Safety
/// `node` must be a valid node.
pub unsafe fn node_flag(node: &mpv_node) -> Option<bool> {
    match node.format {
        // SAFETY: a FLAG node holds `flag`.
        FORMAT_FLAG => Some(unsafe { node.u.flag } != 0),
        _ => None,
    }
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
type UnobserveProperty = unsafe extern "C" fn(*mut mpv_handle, u64) -> c_int;
type WaitEvent = unsafe extern "C" fn(*mut mpv_handle, c_double) -> *mut mpv_event;
type Wakeup = unsafe extern "C" fn(*mut mpv_handle);
type ErrorString = unsafe extern "C" fn(c_int) -> *const c_char;
type Free = unsafe extern "C" fn(*mut c_void);
type FreeNode = unsafe extern "C" fn(*mut mpv_node);
type ClientApiVersion = unsafe extern "C" fn() -> c_ulong;
type SetProperty =
    unsafe extern "C" fn(*mut mpv_handle, *const c_char, c_int, *mut c_void) -> c_int;
type HookAdd = unsafe extern "C" fn(*mut mpv_handle, u64, *const c_char, c_int) -> c_int;
type HookContinue = unsafe extern "C" fn(*mut mpv_handle, u64) -> c_int;
type RenderCreate = unsafe extern "C" fn(
    *mut *mut mpv_render_context,
    *mut mpv_handle,
    *mut mpv_render_param,
) -> c_int;
/// `mpv_render_update_fn`.
pub type RenderUpdateFn = unsafe extern "C" fn(*mut c_void);
type RenderSetUpdateCallback =
    unsafe extern "C" fn(*mut mpv_render_context, Option<RenderUpdateFn>, *mut c_void);
type RenderUpdate = unsafe extern "C" fn(*mut mpv_render_context) -> u64;
type RenderRender = unsafe extern "C" fn(*mut mpv_render_context, *mut mpv_render_param) -> c_int;
type RenderFree = unsafe extern "C" fn(*mut mpv_render_context);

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
    pub unobserve_property: UnobserveProperty,
    pub wait_event: WaitEvent,
    pub wakeup: Wakeup,
    pub error_string: ErrorString,
    pub free: Free,
    pub free_node_contents: FreeNode,
    /// What only the video engine needs (ADR 0012 §2): `None` when this libmpv lacks one of
    /// them, so music still plays and video says the library is too old.
    pub video: Option<VideoApi>,
    /// Where it was loaded from (About, error details).
    pub from: PathBuf,
    /// `major.minor` of the client API.
    pub api: (u32, u32),
    _lib: Library,
}

/// A stream the app reads for mpv (stream_cb.h, client API 1.106).
#[repr(C)]
pub struct mpv_stream_cb_info {
    pub cookie: *mut c_void,
    pub read_fn: Option<unsafe extern "C" fn(*mut c_void, *mut c_char, u64) -> i64>,
    pub seek_fn: Option<unsafe extern "C" fn(*mut c_void, i64) -> i64>,
    pub size_fn: Option<unsafe extern "C" fn(*mut c_void) -> i64>,
    pub close_fn: Option<unsafe extern "C" fn(*mut c_void)>,
    pub cancel_fn: Option<unsafe extern "C" fn(*mut c_void)>,
}
pub type StreamOpen =
    unsafe extern "C" fn(*mut c_void, *mut c_char, *mut mpv_stream_cb_info) -> c_int;
type StreamCbAddRo =
    unsafe extern "C" fn(*mut mpv_handle, *const c_char, *mut c_void, StreamOpen) -> c_int;

/// The render API and the calls only the video engine makes.
pub struct VideoApi {
    pub set_property: SetProperty,
    pub hook_add: HookAdd,
    pub hook_continue: HookContinue,
    pub render_create: RenderCreate,
    pub render_set_update_callback: RenderSetUpdateCallback,
    pub render_update: RenderUpdate,
    pub render: RenderRender,
    pub render_free: RenderFree,
    /// Not in every build of libmpv.
    pub stream_cb_add_ro: Option<StreamCbAddRo>,
}

// SAFETY: the struct holds plain function pointers into a library that stays loaded as long as
// the struct; libmpv's client API is thread-safe (client.h: "all functions are thread-safe").
unsafe impl Send for Lib {}
unsafe impl Sync for Lib {}

/// The names to try, most specific first: next to the executable (what the installers ship),
/// then the system's.
pub fn candidates(exe_dir: Option<&Path>) -> Vec<PathBuf> {
    let mut out = Vec::new();
    // Windows: only next to nyra.exe — never the working folder or PATH, where anyone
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

/// Loads libmpv from the first of `candidates` that loads and resolves (the shared loader:
/// lucidra-core). The error lists what was tried (shown under "Show details" on the error card).
pub fn load(candidates: &[PathBuf]) -> Result<Lib, String> {
    lucidra_core::loader::load(candidates, resolve)
}

/// The video engine's functions, or `None` when one is missing (an old or trimmed libmpv).
fn video_api(lib: &Library) -> Option<VideoApi> {
    // SAFETY: each symbol is looked up by its client.h / render.h name and given its signature.
    unsafe {
        Some(VideoApi {
            set_property: *lib.get(b"mpv_set_property\0").ok()?,
            hook_add: *lib.get(b"mpv_hook_add\0").ok()?,
            hook_continue: *lib.get(b"mpv_hook_continue\0").ok()?,
            render_create: *lib.get(b"mpv_render_context_create\0").ok()?,
            render_set_update_callback: *lib
                .get(b"mpv_render_context_set_update_callback\0")
                .ok()?,
            render_update: *lib.get(b"mpv_render_context_update\0").ok()?,
            render: *lib.get(b"mpv_render_context_render\0").ok()?,
            render_free: *lib.get(b"mpv_render_context_free\0").ok()?,
            stream_cb_add_ro: lib.get(b"mpv_stream_cb_add_ro\0").ok().map(|f| *f),
        })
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
            unobserve_property: *lib.get(b"mpv_unobserve_property\0")?,
            wait_event: *lib.get(b"mpv_wait_event\0")?,
            wakeup: *lib.get(b"mpv_wakeup\0")?,
            error_string: *lib.get(b"mpv_error_string\0")?,
            free: *lib.get(b"mpv_free\0")?,
            free_node_contents: *lib.get(b"mpv_free_node_contents\0")?,
            video: video_api(&lib),
            from: from.to_path_buf(),
            api: ((v >> 16) as u32, (v & 0xffff) as u32),
            _lib: lib,
        })
    }
}
