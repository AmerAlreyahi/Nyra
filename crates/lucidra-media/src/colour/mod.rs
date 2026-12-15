// SPDX-License-Identifier: GPL-3.0-or-later
//! Colour management for the Viewer (ADR 0021, docs/specs/icc.md): an embedded ICC profile to sRGB.
//! One entry point, [`to_srgb`], used by every decode path (the photo levels, the EXIF preview, the
//! library thumbnails). A profile is parsed and its transform built once per distinct profile
//! ([`cache`]); an image without a profile, or with one that is sRGB, is not touched. Anything the
//! converter cannot take (damaged, truncated, over 4 MB, CMYK, Lab, named colour, v5) leaves the
//! pixels as they are: never an error, never a hang (AC-CM-4). Blocking: call from a worker.
pub mod cache;
pub mod profile;
pub mod transform;

use std::sync::Arc;

use crate::cover::Rgba;

#[cfg(test)]
pub(crate) mod tests;

/// Returns the shared cached ICC-to-sRGB [`transform::Converter`] for `icc`, or `None` when `icc`
/// is empty, over [`profile::MAX_BYTES`], sRGB, or unsupported (round-3 item 7). Callers decoding
/// many frames with the same profile can hold the `Arc` once per decoder instead of hitting
/// [`cache::global`] on every frame.
pub fn converter(icc: &[u8]) -> Option<Arc<transform::Converter>> {
    if icc.is_empty() || icc.len() > profile::MAX_BYTES {
        return None;
    }
    cache::global(icc)
}

/// Converts `rgba` (RGBA8, straight alpha) from the colours of the ICC profile `icc` to sRGB, in
/// place. True when the pixels changed; false when they are as they were (no profile, sRGB, or a
/// profile this build does not convert).
pub fn to_srgb(rgba: &mut Rgba, icc: &[u8]) -> bool {
    match converter(icc) {
        Some(c) => c.apply(&mut rgba.pixels),
        None => false,
    }
}
