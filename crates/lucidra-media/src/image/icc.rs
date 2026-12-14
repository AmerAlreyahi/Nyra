// SPDX-License-Identifier: GPL-3.0-or-later
//! The glue between a decoded [`Source`] and [`crate::colour`] (ADR 0021): where each format keeps
//! its ICC profile, and the one call every decode path makes after it has pixels.
use super::decode::{Rgba, Source};
use super::format::Format;
use crate::colour;

/// The embedded ICC profile of `src`, if its format carries one this build reads: JPEG (APP2),
/// PNG (iCCP), WebP (ICCP) and TIFF. JXL is rendered to sRGB by its decoder, GIF/BMP/ICO/TGA/QOI
/// and SVG have no profile, RAW previews come back from `rawler` already decoded (no profile), and
/// HEIC/AVIF are the OS decoder's (HEIC) or off (AVIF) in this build.
pub(super) fn of(src: &Source) -> Option<Vec<u8>> {
    use image::ImageDecoder;
    match src.format {
        Format::Jpeg => colour::profile::from_jpeg(&src.bytes),
        Format::Png | Format::WebP | Format::Tiff => {
            let icc = super::decode::reader(&src.bytes, src.format)
                .ok()?
                .into_decoder()
                .ok()?
                .icc_profile()
                .ok()??;
            (icc.len() <= colour::profile::MAX_BYTES).then_some(icc)
        }
        _ => None,
    }
}

/// Converts `rgba`, decoded from `src`, to sRGB in place when `src` carries a usable profile.
/// Never fails: a profile that cannot be used leaves the pixels as decoded (AC-CM-4).
pub(super) fn to_srgb(src: &Source, rgba: &mut Rgba) {
    if let Some(icc) = of(src) {
        colour::to_srgb(rgba, &icc);
    }
}

#[cfg(test)]
#[path = "icc_tests.rs"]
mod tests;
