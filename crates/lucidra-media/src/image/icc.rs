// SPDX-License-Identifier: GPL-3.0-or-later
//! The glue between a decoded [`Source`] and [`crate::colour`] (ADR 0021): where each format keeps
//! its ICC profile, and the one call every decode path makes after it has pixels.
use super::decode::{Rgba, Source};
use super::format::Format;
use crate::colour;

// ponytail: HEIC is not converted yet. claude/heic (OS decoders) is not merged here; once it is, call
// `colour::to_srgb` in its `heic_rgba` with libheif's raw colour profile (Linux) or WIC's
// IWICColorContext (Windows). macOS's decoder is display-ready. See ADR 0021 §5.

/// The profile of `src` that can be read without decoding it: JPEG (APP2) and TIFF (tag 34675,
/// through the EXIF reader `Source` already ran, so the TIFF decoder's buffer limits do not apply).
/// PNG (iCCP) and WebP (ICCP) come from the decoder that decodes them (`decode_image_icc`'s
/// second result). JXL is rendered to sRGB by its decoder; GIF/BMP/ICO/TGA/QOI and SVG have no
/// profile; RAW previews come back from `rawler` already decoded (ponytail in `raw.rs`); HEIC is
/// the OS decoder's (ADR 0021 §5).
pub(super) fn of(src: &Source) -> Option<Vec<u8>> {
    match src.format {
        Format::Jpeg => colour::profile::from_jpeg(&src.bytes),
        Format::Tiff => {
            let field = src
                .exif()?
                .get_field(exif::Tag(exif::Context::Tiff, 34675), exif::In::PRIMARY)?;
            match &field.value {
                exif::Value::Undefined(v, _) | exif::Value::Byte(v) => {
                    (v.len() <= colour::profile::MAX_BYTES).then(|| v.clone())
                }
                _ => None,
            }
        }
        _ => None,
    }
}

/// Converts `rgba`, decoded from `src`, to sRGB in place: with `decoded` (the profile the image
/// decoder read, PNG/WebP) or else the one [`of`] finds. Never fails: a profile that cannot be used
/// leaves the pixels as decoded (AC-CM-4).
pub(super) fn to_srgb(src: &Source, rgba: &mut Rgba, decoded: Option<Vec<u8>>) {
    let icc = decoded
        .filter(|p| p.len() <= colour::profile::MAX_BYTES)
        .or_else(|| of(src));
    if let Some(icc) = icc {
        colour::to_srgb(rgba, &icc);
    }
}

#[cfg(test)]
#[path = "icc_tests.rs"]
mod tests;
