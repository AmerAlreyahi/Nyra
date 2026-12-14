// SPDX-License-Identifier: GPL-3.0-or-later
//! HEIC on Linux (AC-HC-4): the system's libheif, loaded at run time like libmpv (ADR 0010 §2):
//! the build never links it, and a machine without it gets the friendly card. libheif applies
//! `irot`/`imir`/`clap` itself, so the pixels come out upright.
use std::ffi::{CStr, c_char, c_int, c_void};
use std::path::PathBuf;
use std::sync::Mutex;

use libloading::Library;

use super::{Failure, Info, Missing};
use crate::image::decode::Rgba;

/// The names tried, newest ABI first (the soname is `libheif.so.1` on every distribution).
const NAMES: [&str; 2] = ["libheif.so.1", "libheif.so"];

/// libheif's `heif_error`, returned by value.
#[repr(C)]
struct HeifError {
    code: c_int,
    subcode: c_int,
    message: *const c_char,
}

/// The longest side libheif may open (16384² × 4 bytes is the decode cap).
const MAX_SIDE_LIMIT: c_int = 16384;
const COLORSPACE_RGB: c_int = 1;
const CHROMA_INTERLEAVED_RGBA: c_int = 11;
const CHANNEL_INTERLEAVED: c_int = 10;
/// `heif_error_Unsupported_feature` / `heif_suberror_Unsupported_codec`: no HEVC plugin.
const ERROR_UNSUPPORTED_FEATURE: c_int = 4;
const SUBERROR_UNSUPPORTED_CODEC: c_int = 3000;

type Ctx = *mut c_void;
struct Api {
    context_alloc: unsafe extern "C" fn() -> Ctx,
    context_free: unsafe extern "C" fn(Ctx),
    read_from_memory: unsafe extern "C" fn(Ctx, *const c_void, usize, *const c_void) -> HeifError,
    primary_handle: unsafe extern "C" fn(Ctx, *mut *mut c_void) -> HeifError,
    handle_release: unsafe extern "C" fn(*mut c_void),
    decode_image: unsafe extern "C" fn(
        *mut c_void,
        *mut *mut c_void,
        c_int,
        c_int,
        *const c_void,
    ) -> HeifError,
    handle_width: unsafe extern "C" fn(*const c_void) -> c_int,
    handle_height: unsafe extern "C" fn(*const c_void) -> c_int,
    /// `heif_context_set_maximum_image_size_limit` (absent in the oldest libheif).
    size_limit: Option<unsafe extern "C" fn(Ctx, c_int)>,
    image_width: unsafe extern "C" fn(*const c_void, c_int) -> c_int,
    image_height: unsafe extern "C" fn(*const c_void, c_int) -> c_int,
    plane: unsafe extern "C" fn(*const c_void, c_int, *mut c_int) -> *const u8,
    image_release: unsafe extern "C" fn(*const c_void),
    _lib: Library,
}

// SAFETY: the function pointers are plain `extern "C"` code addresses, and `Library` is Send +
// Sync; every decode uses a context of its own.
unsafe impl Sync for Api {}
unsafe impl Send for Api {}

/// `LUCIDRA_LIBHEIF` names a libheif to use first (a build with its own copy; tests), like
/// `LUCIDRA_LIBMPV`: it is a path the user's own environment gives, never read from a file.
const ENV: &str = "LUCIDRA_LIBHEIF";

fn load() -> Result<Api, String> {
    let candidates: Vec<PathBuf> = lucidra_core::loader::env_candidate(ENV)
        .into_iter()
        .chain(NAMES.map(PathBuf::from))
        .collect();
    lucidra_core::loader::load(&candidates, |lib, _| resolve(lib))
}

fn resolve(lib: Library) -> Result<Api, libloading::Error> {
    // SAFETY: each symbol is looked up by its libheif/heif.h name and given its heif.h signature.
    unsafe {
        Ok(Api {
            context_alloc: *lib.get(b"heif_context_alloc\0")?,
            context_free: *lib.get(b"heif_context_free\0")?,
            read_from_memory: *lib.get(b"heif_context_read_from_memory_without_copy\0")?,
            primary_handle: *lib.get(b"heif_context_get_primary_image_handle\0")?,
            handle_release: *lib.get(b"heif_image_handle_release\0")?,
            decode_image: *lib.get(b"heif_decode_image\0")?,
            handle_width: *lib.get(b"heif_image_handle_get_width\0")?,
            handle_height: *lib.get(b"heif_image_handle_get_height\0")?,
            size_limit: lib
                .get(b"heif_context_set_maximum_image_size_limit\0")
                .ok()
                .map(|f| *f),
            image_width: *lib.get(b"heif_image_get_width\0")?,
            image_height: *lib.get(b"heif_image_get_height\0")?,
            plane: *lib.get(b"heif_image_get_plane_readonly\0")?,
            image_release: *lib.get(b"heif_image_release\0")?,
            _lib: lib,
        })
    }
}

/// libheif, loaded on the first HEIC (never at start-up). Only a success is kept, for the life of
/// the process (the function pointers point into it); a failure is looked at again on the next
/// HEIC, so installing libheif needs no restart (as libmpv, ADR 0010).
fn api() -> Result<&'static Api, String> {
    static API: Mutex<Option<&'static Api>> = Mutex::new(None);
    lucidra_core::loader::keep(&API, load)
}

/// Frees what a decode holds, in order, when it ends however it ends.
struct Guard<'a> {
    api: &'a Api,
    ctx: Ctx,
    handle: *mut c_void,
    image: *mut c_void,
}

impl Drop for Guard<'_> {
    fn drop(&mut self) {
        // SAFETY: each pointer is null or was returned by the matching libheif call, freed once.
        unsafe {
            if !self.image.is_null() {
                (self.api.image_release)(self.image);
            }
            if !self.handle.is_null() {
                (self.api.handle_release)(self.handle);
            }
            (self.api.context_free)(self.ctx);
        }
    }
}

fn failure(e: &HeifError) -> Failure {
    if e.code == ERROR_UNSUPPORTED_FEATURE && e.subcode == SUBERROR_UNSUPPORTED_CODEC {
        return Failure::Missing(Missing::Hevc);
    }
    let words = match e.message.is_null() {
        true => "libheif failed".into(),
        // SAFETY: libheif's messages are static NUL-terminated strings.
        false => unsafe { CStr::from_ptr(e.message) }
            .to_string_lossy()
            .into_owned(),
    };
    Failure::Damaged(words)
}

pub fn decode(bytes: &[u8], info: Option<Info>, _max_side: u32) -> Result<Rgba, Failure> {
    let api = api().map_err(|_| Failure::Missing(Missing::Codec))?;
    // SAFETY: `bytes` outlives the guard (the context reads them in place); every pointer handed
    // back is checked and owned by the guard; the plane is copied before the image is released.
    unsafe {
        let ctx = (api.context_alloc)();
        if ctx.is_null() {
            return Err(Failure::Damaged("out of memory".into()));
        }
        let mut g = Guard {
            api,
            ctx,
            handle: std::ptr::null_mut(),
            image: std::ptr::null_mut(),
        };
        // libheif refuses a side past this itself (16384² RGBA is the byte cap)
        if let Some(limit) = api.size_limit {
            limit(ctx, MAX_SIDE_LIMIT);
        }
        let e = (api.read_from_memory)(ctx, bytes.as_ptr().cast(), bytes.len(), std::ptr::null());
        if e.code != 0 {
            return Err(failure(&e));
        }
        let e = (api.primary_handle)(ctx, &mut g.handle);
        if e.code != 0 {
            return Err(failure(&e));
        }
        // the decoder's own size, before it decodes a pixel
        let (hw, hh) = ((api.handle_width)(g.handle), (api.handle_height)(g.handle));
        super::check_size(hw.max(0) as u32, hh.max(0) as u32, info)?;
        let e = (api.decode_image)(
            g.handle,
            &mut g.image,
            COLORSPACE_RGB,
            CHROMA_INTERLEAVED_RGBA,
            std::ptr::null(),
        );
        if e.code != 0 {
            return Err(failure(&e));
        }
        let (w, h) = (
            (api.image_width)(g.image, CHANNEL_INTERLEAVED),
            (api.image_height)(g.image, CHANNEL_INTERLEAVED),
        );
        let mut stride: c_int = 0;
        let plane = (api.plane)(g.image, CHANNEL_INTERLEAVED, &mut stride);
        if plane.is_null() || w <= 0 || h <= 0 || (stride as i64) < i64::from(w) * 4 {
            return Err(Failure::Damaged("no pixels".into()));
        }
        let (w, h, stride) = (w as usize, h as usize, stride as usize);
        let mut pixels = Vec::with_capacity(w * h * 4);
        for y in 0..h {
            pixels.extend_from_slice(std::slice::from_raw_parts(plane.add(y * stride), w * 4));
        }
        Ok(Rgba {
            width: w as u32,
            height: h as u32,
            pixels,
        })
    }
}
