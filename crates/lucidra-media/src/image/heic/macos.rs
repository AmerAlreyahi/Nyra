// SPDX-License-Identifier: GPL-3.0-or-later
//! HEIC on macOS (AC-HC-3): ImageIO, which every supported macOS has. The thumbnail call decodes
//! to at most `max_side` (a scaled decode) and applies `irot`/`imir`, so the pixels come out
//! upright; drawing into an sRGB bitmap converts Display P3 (the iPhone's) to sRGB.
//!
//! The frameworks are declared here by hand (a dozen functions) instead of through a binding
//! crate: ImageIO has none in the tree, and nothing new is built for it.
use std::ffi::c_void;

use super::{Failure, Info, WithProfile};
use crate::image::decode::Rgba;

type Ref = *const c_void;

#[repr(C)]
struct Rect {
    x: f64,
    y: f64,
    w: f64,
    h: f64,
}

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    static kCFTypeDictionaryKeyCallBacks: u8;
    static kCFTypeDictionaryValueCallBacks: u8;
    static kCFBooleanTrue: Ref;
    fn CFDictionaryGetValue(dict: Ref, key: Ref) -> Ref;
    fn CFNumberGetValue(number: Ref, kind: isize, out: *mut c_void) -> bool;
    fn CFRelease(cf: Ref);
    fn CFDataCreate(alloc: Ref, bytes: *const u8, len: isize) -> Ref;
    fn CFNumberCreate(alloc: Ref, kind: isize, value: *const c_void) -> Ref;
    fn CFDictionaryCreate(
        alloc: Ref,
        keys: *const Ref,
        values: *const Ref,
        count: isize,
        key_callbacks: *const u8,
        value_callbacks: *const u8,
    ) -> Ref;
}

#[link(name = "ImageIO", kind = "framework")]
unsafe extern "C" {
    static kCGImageSourceCreateThumbnailFromImageAlways: Ref;
    static kCGImageSourceCreateThumbnailFromImageIfAbsent: Ref;
    static kCGImageSourceCreateThumbnailWithTransform: Ref;
    static kCGImageSourceThumbnailMaxPixelSize: Ref;
    static kCGImagePropertyPixelWidth: Ref;
    static kCGImagePropertyPixelHeight: Ref;
    fn CGImageSourceCopyPropertiesAtIndex(source: Ref, index: usize, options: Ref) -> Ref;
    fn CGImageSourceCreateWithData(data: Ref, options: Ref) -> Ref;
    fn CGImageSourceCreateThumbnailAtIndex(source: Ref, index: usize, options: Ref) -> Ref;
}

#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    static kCGColorSpaceSRGB: Ref;
    fn CGColorSpaceCreateWithName(name: Ref) -> Ref;
    fn CGColorSpaceRelease(space: Ref);
    fn CGImageGetWidth(image: Ref) -> usize;
    fn CGImageGetHeight(image: Ref) -> usize;
    fn CGImageRelease(image: Ref);
    fn CGBitmapContextCreate(
        data: *mut c_void,
        width: usize,
        height: usize,
        bits_per_component: usize,
        bytes_per_row: usize,
        space: Ref,
        bitmap_info: u32,
    ) -> Ref;
    fn CGContextDrawImage(context: Ref, rect: Rect, image: Ref);
    fn CGContextRelease(context: Ref);
}

/// `kCGImageAlphaPremultipliedLast`: RGBA, byte order as written.
const ALPHA_PREMULTIPLIED_LAST: u32 = 1;
const CF_NUMBER_SINT32: isize = 3;

/// Releases a CoreFoundation / CoreGraphics object when it goes out of scope.
struct Owned(Ref);

impl Drop for Owned {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: a +1 object from a Create call, released once (CGImage is a CF type).
            unsafe { CFRelease(self.0) };
        }
    }
}

// (the sRGB bitmap the thumbnail is drawn into is the conversion: no profile is left to apply)
pub fn decode(bytes: &[u8], info: Option<Info>, max_side: u32) -> Result<WithProfile, Failure> {
    make(bytes, info, max_side, true).map(|px| (px, None))
}

/// The embedded `thmb` thumbnail: `CreateThumbnailFromImageIfAbsent` makes ImageIO use the file's
/// own thumbnail when it has one, and only decode (and shrink) the image when it has not.
pub fn thumbnail(bytes: &[u8], info: Info) -> Result<Option<WithProfile>, Failure> {
    let Some((w, h)) = info.thumb else {
        return Ok(None);
    };
    let px = make(bytes, Some(info), w.max(h), false)?;
    super::check_thumb_size(px.width, px.height, (w, h)).map(|()| Some((px, None)))
}

/// `from_image`: the thumbnail is always made from the full image (a scaled decode); else the
/// file's own thumbnail is used when it has one.
fn make(
    bytes: &[u8],
    info: Option<Info>,
    max_side: u32,
    from_image: bool,
) -> Result<Rgba, Failure> {
    let damaged = |what: &str| Failure::Damaged(what.into());
    // SAFETY: every object is created by a Create call, checked for null and owned by an `Owned`
    // (or released below); `pixels` outlives the bitmap context that draws into it.
    unsafe {
        let data = Owned(CFDataCreate(
            std::ptr::null(),
            bytes.as_ptr(),
            bytes.len() as isize,
        ));
        if data.0.is_null() {
            return Err(damaged("out of memory"));
        }
        let source = Owned(CGImageSourceCreateWithData(data.0, std::ptr::null()));
        if source.0.is_null() {
            return Err(damaged("ImageIO does not read this file"));
        }
        // the decoder's own size, before it makes an image
        let (pw, ph) = pixel_size(source.0);
        super::check_size(pw, ph, info)?;
        let side = max_side.max(1) as i32;
        let number = Owned(CFNumberCreate(
            std::ptr::null(),
            CF_NUMBER_SINT32,
            (&raw const side).cast(),
        ));
        let keys = [
            match from_image {
                true => kCGImageSourceCreateThumbnailFromImageAlways,
                false => kCGImageSourceCreateThumbnailFromImageIfAbsent,
            },
            kCGImageSourceCreateThumbnailWithTransform,
            kCGImageSourceThumbnailMaxPixelSize,
        ];
        let values = [kCFBooleanTrue, kCFBooleanTrue, number.0];
        let options = Owned(CFDictionaryCreate(
            std::ptr::null(),
            keys.as_ptr(),
            values.as_ptr(),
            keys.len() as isize,
            &raw const kCFTypeDictionaryKeyCallBacks,
            &raw const kCFTypeDictionaryValueCallBacks,
        ));
        let image = CGImageSourceCreateThumbnailAtIndex(source.0, 0, options.0);
        if image.is_null() {
            return Err(damaged("ImageIO could not decode this image"));
        }
        let (w, h) = (CGImageGetWidth(image), CGImageGetHeight(image));
        let Some(len) = w
            .checked_mul(h)
            .and_then(|p| p.checked_mul(4))
            .filter(|_| w > 0 && h > 0)
        else {
            CGImageRelease(image);
            return Err(damaged("no pixels"));
        };
        let mut pixels = vec![0u8; len];
        let space = CGColorSpaceCreateWithName(kCGColorSpaceSRGB);
        let ctx = CGBitmapContextCreate(
            pixels.as_mut_ptr().cast(),
            w,
            h,
            8,
            w * 4,
            space,
            ALPHA_PREMULTIPLIED_LAST,
        );
        CGColorSpaceRelease(space);
        if ctx.is_null() {
            CGImageRelease(image);
            return Err(damaged("no bitmap"));
        }
        CGContextDrawImage(
            ctx,
            Rect {
                x: 0.0,
                y: 0.0,
                w: w as f64,
                h: h as f64,
            },
            image,
        );
        CGContextRelease(ctx);
        CGImageRelease(image);
        unpremultiply(&mut pixels);
        Ok(Rgba {
            width: w as u32,
            height: h as u32,
            pixels,
        })
    }
}

/// ImageIO's `PixelWidth` / `PixelHeight` of the first image (0 × 0 when it says none).
///
/// # Safety
/// `source` is a live CGImageSource.
unsafe fn pixel_size(source: Ref) -> (u32, u32) {
    // SAFETY: per the contract; the properties dictionary is owned here and its numbers are only
    // read while it lives.
    unsafe {
        let props = Owned(CGImageSourceCopyPropertiesAtIndex(
            source,
            0,
            std::ptr::null(),
        ));
        if props.0.is_null() {
            return (0, 0);
        }
        let get = |key: Ref| {
            let n = CFDictionaryGetValue(props.0, key);
            let mut v: i32 = 0;
            match !n.is_null() && CFNumberGetValue(n, CF_NUMBER_SINT32, (&raw mut v).cast()) {
                true => v.max(0) as u32,
                false => 0,
            }
        };
        (
            get(kCGImagePropertyPixelWidth),
            get(kCGImagePropertyPixelHeight),
        )
    }
}

/// Straight alpha from premultiplied (opaque pixels, the usual photo, are left as they are).
fn unpremultiply(pixels: &mut [u8]) {
    for p in pixels.as_chunks_mut::<4>().0 {
        let a = u32::from(p[3]);
        if a != 0 && a != 255 {
            for c in &mut p[..3] {
                *c = ((u32::from(*c) * 255 + a / 2) / a).min(255) as u8;
            }
        }
    }
}
