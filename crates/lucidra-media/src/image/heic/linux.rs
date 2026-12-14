// SPDX-License-Identifier: GPL-3.0-or-later
//! HEIC on Linux (AC-HC-4): the system's libheif, loaded at run time like libmpv (ADR 0010 §2):
//! the build never links it, and a machine without it gets the friendly card. libheif applies
//! `irot`/`imir`/`clap` itself, so the pixels come out upright.
use std::ffi::{CStr, c_char, c_int, c_void};
use std::path::PathBuf;
use std::sync::Mutex;

use libloading::Library;

use super::{Failure, Info, Missing, WithProfile};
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
    /// Thumbnail calls (libheif 1.x has them all; probed anyway).
    thumb_count: Option<unsafe extern "C" fn(*const c_void) -> c_int>,
    thumb_ids: Option<unsafe extern "C" fn(*const c_void, *mut u32, c_int) -> c_int>,
    thumb_handle: Option<unsafe extern "C" fn(*const c_void, u32, *mut *mut c_void) -> HeifError>,
    /// `heif_context_get_security_limits` (libheif 1.19+): the context's own limits.
    get_limits: Option<unsafe extern "C" fn(Ctx) -> *const u8>,
    /// The image's colour profile (libheif 1.x has them; probed anyway).
    profile_type: Option<unsafe extern "C" fn(*const c_void) -> u32>,
    profile_size: Option<unsafe extern "C" fn(*const c_void) -> usize>,
    profile_bytes: Option<unsafe extern "C" fn(*const c_void, *mut c_void) -> HeifError>,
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
            thumb_count: lib
                .get(b"heif_image_handle_get_number_of_thumbnails\0")
                .ok()
                .map(|f| *f),
            thumb_ids: lib
                .get(b"heif_image_handle_get_list_of_thumbnail_IDs\0")
                .ok()
                .map(|f| *f),
            thumb_handle: lib
                .get(b"heif_image_handle_get_thumbnail\0")
                .ok()
                .map(|f| *f),
            get_limits: lib
                .get(b"heif_context_get_security_limits\0")
                .ok()
                .map(|f| *f),
            profile_type: lib
                .get(b"heif_image_handle_get_color_profile_type\0")
                .ok()
                .map(|f| *f),
            profile_size: lib
                .get(b"heif_image_handle_get_raw_color_profile_size\0")
                .ok()
                .map(|f| *f),
            profile_bytes: lib
                .get(b"heif_image_handle_get_raw_color_profile\0")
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
    /// The thumbnail's handle, when one is asked for.
    thumb: *mut c_void,
    image: *mut c_void,
}

impl Drop for Guard<'_> {
    fn drop(&mut self) {
        // SAFETY: each pointer is null or was returned by the matching libheif call, freed once.
        unsafe {
            if !self.image.is_null() {
                (self.api.image_release)(self.image);
            }
            for h in [self.thumb, self.handle] {
                if !h.is_null() {
                    (self.api.handle_release)(h);
                }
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

/// The primary image's ICC profile (`prof` or `rICC`), at most `colour::profile::MAX_BYTES`. An
/// `nclx` (CICP) description is not read.
// ponytail: nclx only (a camera that names Display P3 by CICP codes rather than a profile) is shown
// as decoded; build the profile from the CICP codes with moxcms when such a file turns up.
fn icc_profile(g: &Guard<'_>) -> Option<Vec<u8>> {
    const PROF: u32 = u32::from_be_bytes(*b"prof");
    const RICC: u32 = u32::from_be_bytes(*b"rICC");
    let (kind, size, read) = (
        g.api.profile_type?,
        g.api.profile_size?,
        g.api.profile_bytes?,
    );
    // SAFETY: the handle is live; the buffer is as long as libheif said and is filled by it.
    unsafe {
        if !matches!(kind(g.handle), PROF | RICC) {
            return None;
        }
        let n = size(g.handle);
        if n == 0 || n > crate::colour::profile::MAX_BYTES {
            return None;
        }
        let mut buf = vec![0u8; n];
        let e = read(g.handle, buf.as_mut_ptr().cast());
        (e.code == 0).then_some(buf)
    }
}

/// A context reading `bytes` in place, with its limits set and the primary handle taken.
///
/// # Safety
/// `bytes` must outlive the returned guard.
unsafe fn open<'a>(api: &'a Api, bytes: &[u8]) -> Result<Guard<'a>, Failure> {
    // SAFETY: per the contract; every pointer handed back is checked and owned by the guard.
    unsafe {
        let ctx = (api.context_alloc)();
        if ctx.is_null() {
            return Err(Failure::Damaged("out of memory".into()));
        }
        let mut g = Guard {
            api,
            ctx,
            handle: std::ptr::null_mut(),
            thumb: std::ptr::null_mut(),
            image: std::ptr::null_mut(),
        };
        cap_limits(api, ctx);
        let e = (api.read_from_memory)(ctx, bytes.as_ptr().cast(), bytes.len(), std::ptr::null());
        if e.code != 0 {
            return Err(failure(&e));
        }
        let e = (api.primary_handle)(ctx, &mut g.handle);
        if e.code != 0 {
            return Err(failure(&e));
        }
        Ok(g)
    }
}

/// Sets libheif's own limits to ours: the older call limits a side (16384² RGBA is the cap), the
/// newer one the pixel count, whichever the loaded version has. The pixel count is always set to
/// the cap, up or down: libheif 1.19.0 shipped a default of 16,384 pixels in total, which would
/// refuse every photo, and a later default may be higher than our byte cap.
///
/// # Safety
/// `ctx` is a live context.
unsafe fn cap_limits(api: &Api, ctx: Ctx) {
    // SAFETY: per the contract; the pointer is the context's own limits struct. Every version
    // (1 and later) starts with `LimitsPrefix`, later ones only append; `max_image_size_pixels` is
    // the only field written.
    unsafe {
        let Some(get) = api.get_limits else {
            // before libheif 1.19: the older call, a side (which sets the pixel count too)
            if let Some(limit) = api.size_limit {
                limit(ctx, MAX_SIDE_LIMIT);
            }
            return;
        };
        let now = get(ctx).cast_mut().cast::<LimitsPrefix>();
        // (version 0 is not a layout heif.h has: nothing is changed)
        if now.is_null() || (*now).version < 1 {
            return;
        }
        (*now).max_image_size_pixels = PIXEL_CAP;
    }
}

/// The pixel count libheif may open: the byte cap as RGBA.
const PIXEL_CAP: u64 = crate::image::decode::MAX_ALLOC / 4;

/// The pixel limit a fresh libheif context holds after [`open`], when this libheif has the call
/// (libheif 1.19+): what the limits wiring made of it.
#[cfg(test)]
pub fn pixel_limit_after_open(bytes: &[u8]) -> Option<u64> {
    let api = api().ok()?;
    let get = api.get_limits?;
    // SAFETY: `bytes` outlives the guard; the pointer is the context's own limits, read as the prefix.
    unsafe {
        let g = open(api, bytes).ok()?;
        let now = get(g.ctx).cast::<LimitsPrefix>();
        (!now.is_null()).then(|| (*now).max_image_size_pixels)
    }
}

/// The start of libheif's `heif_security_limits` (heif.h, versions 1 and 2 share it): the version
/// byte, 7 bytes of padding, then `max_image_size_pixels`. Never copied or built here: only the
/// one field is written, in the context's own struct.
#[repr(C)]
struct LimitsPrefix {
    version: u8,
    max_image_size_pixels: u64,
}

// (heif.h: `uint8_t version;` then `uint64_t max_image_size_pixels;` at offset 8)
const _: () = assert!(std::mem::offset_of!(LimitsPrefix, max_image_size_pixels) == 8);
const _: () = assert!(std::mem::offset_of!(LimitsPrefix, version) == 0);

/// The decoded size must be the size the handle gave before the decode (nothing else was checked
/// before the pixels existed): another one is refused as too large, never copied out.
pub(super) fn agree(handle: (u32, u32), decoded: (u32, u32)) -> Result<(), Failure> {
    match handle == decoded {
        true => Ok(()),
        false => Err(Failure::TooLarge),
    }
}

/// The RGBA of `handle`, after `check` has seen the handle's own size and then the decoded one.
///
/// # Safety
/// `g.api` and `handle` are live; `g` owns the image made here.
unsafe fn pixels(
    g: &mut Guard<'_>,
    handle: *mut c_void,
    check: impl Fn(u32, u32) -> Result<(), Failure>,
) -> Result<Rgba, Failure> {
    let api = g.api;
    // SAFETY: per the contract; the plane is copied before the image is released.
    unsafe {
        // the decoder's own size, before it decodes a pixel
        let size = |w: c_int, h: c_int| (w.max(0) as u32, h.max(0) as u32);
        let (hw, hh) = size((api.handle_width)(handle), (api.handle_height)(handle));
        check(hw, hh)?;
        let e = (api.decode_image)(
            handle,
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
        // the decoded size is the one the handle said (nothing else was checked before the decode)
        let (dw, dh) = size(w, h);
        agree((hw, hh), (dw, dh))?;
        check(dw, dh)?;
        let mut stride: c_int = 0;
        let plane = (api.plane)(g.image, CHANNEL_INTERLEAVED, &mut stride);
        if plane.is_null() || (stride as i64) < i64::from(w) * 4 {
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

// ponytail: libheif decodes the whole image and the caller halves it to the screen level (no
// scaled decode: HEVC has none; ~0.6 s for 12 MP). The `thmb` thumbnail is the first frame; a
// progressive or tiled partial decode (heif_decode_image with a crop) is the upgrade if a screen
// level of a thumbnail-less file must be faster.
pub fn decode(bytes: &[u8], info: Option<Info>, _max_side: u32) -> Result<WithProfile, Failure> {
    let api = api().map_err(|_| Failure::Missing(Missing::Codec))?;
    // SAFETY: `bytes` outlives the guard, which is dropped at the end of this function.
    unsafe {
        let mut g = open(api, bytes)?;
        let handle = g.handle;
        let rgba = pixels(&mut g, handle, |w, h| super::check_size(w, h, info))?;
        Ok((rgba, icc_profile(&g)))
    }
}

/// The primary image's `thmb` thumbnail, decoded (`None`: the file has none, or this libheif
/// cannot give it). Upright like the image; the container names its size.
pub fn thumbnail(bytes: &[u8], info: Info) -> Result<Option<WithProfile>, Failure> {
    let Some(expected) = info.thumb else {
        return Ok(None);
    };
    let api = api().map_err(|_| Failure::Missing(Missing::Codec))?;
    let (Some(count), Some(ids), Some(get)) = (api.thumb_count, api.thumb_ids, api.thumb_handle)
    else {
        return Ok(None);
    };
    // SAFETY: `bytes` outlives the guard; the id list is as long as the count libheif gave.
    unsafe {
        let mut g = open(api, bytes)?;
        if count(g.handle) < 1 {
            return Ok(None);
        }
        let mut id = 0u32;
        if ids(g.handle, &mut id, 1) < 1 {
            return Ok(None);
        }
        let e = get(g.handle, id, &mut g.thumb);
        if e.code != 0 {
            return Err(failure(&e));
        }
        let handle = g.thumb;
        let rgba = pixels(&mut g, handle, |w, h| {
            super::check_thumb_size(w, h, expected)
        })?;
        // (the thumbnail is the image's own: the image's profile is its profile)
        Ok(Some((rgba, icc_profile(&g))))
    }
}
