// SPDX-License-Identifier: GPL-3.0-or-later
//! Library thumbnails (docs/specs/library-1.md AC-LIB-6, ADR 0013 §5): an image (or an audio
//! file's embedded cover) decoded through the Viewer's pipeline to at most [`SIDE`] px on its long
//! side, upright, and the bytes the disk cache keeps: JPEG (quality [`QUALITY`]) for opaque
//! thumbnails, QOI for ones with transparency. Blocking and CPU-heavy: run on a pool thread.
use std::path::Path;

use super::decode::{self, Error, Rgba, Source};
use super::format::Format;
use super::pool::Ticket;

/// The long side of a library thumbnail (device px at scale 1: a justified row is ≤ 220 px tall,
/// a 16:9 tile in it 391 px wide at most; 320 covers the design's rows of 168 px).
pub const SIDE: u32 = 320;
/// The long sides thumbnails are made at (AC-TT-1): [`SIDE`] for every tile, the others only for
/// tiles that show larger (zoomed in, the Videos page, a high-DPI screen). Nothing above the last.
pub const TIERS: [u32; 3] = [SIDE, 640, 1280];

/// The smallest of [`TIERS`] that covers `px` physical pixels of a tile's long side (the largest
/// when none does).
pub fn tier_for(px: f32) -> u32 {
    TIERS
        .into_iter()
        .find(|&t| t as f32 >= px)
        .unwrap_or(TIERS[TIERS.len() - 1])
}
/// The thumbnail pipeline's version, part of the cache folder's name: bump it when what a thumbnail
/// looks like changes, so old cached files are not shown (2: converted to sRGB, ADR 0021).
pub const PIPELINE: u32 = 2;
/// The cache's JPEG quality (measured in docs/perf.md "Library — thumbnails": 320 px photos are
/// 14–22 KB at 80, no visible blocking at grid size).
pub const QUALITY: u8 = 80;

/// The thumbnail of the image at `path`: the embedded EXIF preview first through `preview` when the
/// file has one of the right aspect (shown while the real one decodes), then the screen level fitted
/// into `SIDE`. Stops (an error of `Error::Io("cancelled")`) once `ticket` is cancelled.
pub fn make(path: &Path, ticket: &Ticket, preview: impl FnMut(Rgba)) -> Result<Rgba, Error> {
    make_at(path, ticket, SIDE, preview)
}

/// [`make`] fitted into `side` (one of [`TIERS`]): a RAW or HEIC larger than its embedded
/// preview gives `Err(Unsupported)` when no preview is big enough (the caller keeps the smaller tier).
pub fn make_at(
    path: &Path,
    ticket: &Ticket,
    side: u32,
    mut preview: impl FnMut(Rgba),
) -> Result<Rgba, Error> {
    let cancelled = || Error::Io("cancelled".into());
    let via_helper = || {
        if ticket.cancelled() {
            return Err(cancelled());
        }
        super::raw_helper::thumb(path, side, ticket)
    };
    if super::raw_helper::use_helper() && Format::of_path(path) == Some(Format::Raw) {
        // A JPEG named .nef: the helper says so and the normal decode below takes it.
        match via_helper() {
            Err(e) if super::raw_helper::is_not_raw(&e) => {}
            r => return r,
        }
    }
    let src = decode::read(path)?;
    if src.format == Format::Raw && super::raw_helper::use_helper() {
        drop(src);
        return via_helper();
    }
    let header = decode::header(&src)?;
    if ticket.cancelled() {
        return Err(cancelled());
    }
    let embedded = decode::preview(&src, &header);
    // (a HEIC's own thumbnail is the tile when it covers it: a small decode, not the whole image)
    if src.format == Format::Heic
        && let Some(t) = embedded.as_ref().filter(|t| t.width.max(t.height) >= side)
    {
        return Ok(decode::halve_to(t.clone(), None, side));
    }
    if let Some(p) = embedded {
        preview(p);
    }
    if ticket.cancelled() {
        return Err(cancelled());
    }
    fit(&src, &header, side)
}

/// The thumbnail of encoded image `bytes` (an audio file's cover: JPEG, PNG or WebP). A cover
/// past the player's size limit ([`crate::cover::MAX_SIDE`] a side: a 50 MP scan) is refused by
/// its header, before any pixel is made.
pub fn from_bytes(bytes: Vec<u8>) -> Result<Rgba, Error> {
    from_bytes_fit(bytes, SIDE)
}

/// [`from_bytes`] fitted into `side` px on the long side (the scrubber's 160 px seek previews).
pub fn from_bytes_fit(bytes: Vec<u8>, side: u32) -> Result<Rgba, Error> {
    let format = Format::sniff(&bytes)
        .filter(|f| matches!(f, Format::Jpeg | Format::Png | Format::WebP))
        .ok_or_else(|| Error::Unsupported(String::new()))?;
    let src = Source::new(bytes, format);
    let header = decode::header(&src)?;
    if header.width.max(header.height) > crate::cover::MAX_SIDE {
        return Err(Error::TooLarge);
    }
    fit(&src, &header, side)
}

fn fit(src: &Source, header: &decode::Header, side: u32) -> Result<Rgba, Error> {
    if src.format == Format::Raw {
        // AC-RAW-9: the smallest embedded preview that covers the tile, never a develop. (Shipped
        // builds reach here only inside the helper process, through `raw_helper::thumb`.)
        return super::raw::thumb_preview(src, header, side)?
            .ok_or_else(|| Error::Unsupported("raw".into()));
    }
    let screen = decode::screen(src, header, (side, side))?;
    Ok(decode::halve_to(screen, None, side))
}

/// The cached bytes of `rgba`: JPEG when every pixel is opaque, QOI (lossless, keeps alpha)
/// otherwise. `None` only if the encoder fails (the thumbnail is then shown but not cached).
pub fn encode(rgba: &Rgba) -> Option<Vec<u8>> {
    if decode::has_alpha(rgba) {
        return qoi(rgba);
    }
    jpeg(rgba, QUALITY)
}

fn qoi(rgba: &Rgba) -> Option<Vec<u8>> {
    use image::ImageEncoder;
    let mut out = Vec::new();
    image::codecs::qoi::QoiEncoder::new(&mut out)
        .write_image(
            &rgba.pixels,
            rgba.width,
            rgba.height,
            image::ExtendedColorType::Rgba8,
        )
        .ok()?;
    Some(out)
}

/// `rgba` (opaque) as a JPEG of this quality (the thumbnail cache's, the wallpaper copy's).
#[cfg(feature = "turbo")]
pub(super) fn jpeg(rgba: &Rgba, quality: u8) -> Option<Vec<u8>> {
    let mut c = turbojpeg::Compressor::new().ok()?;
    c.set_quality(i32::from(quality)).ok()?;
    c.set_subsamp(turbojpeg::Subsamp::Sub2x2).ok()?;
    c.compress_to_vec(turbojpeg::Image {
        pixels: rgba.pixels.as_slice(),
        width: rgba.width as usize,
        pitch: rgba.width as usize * 4,
        height: rgba.height as usize,
        format: turbojpeg::PixelFormat::RGBA,
    })
    .ok()
}

#[cfg(not(feature = "turbo"))]
pub(super) fn jpeg(rgba: &Rgba, quality: u8) -> Option<Vec<u8>> {
    // (`image`'s own encoder wants RGB: drop the opaque alpha)
    let rgb: Vec<u8> = rgba
        .pixels
        .as_chunks::<4>()
        .0
        .iter()
        .flat_map(|p| [p[0], p[1], p[2]])
        .collect();
    use image::ImageEncoder;
    let mut out = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, quality)
        .write_image(
            &rgb,
            rgba.width,
            rgba.height,
            image::ExtendedColorType::Rgb8,
        )
        .ok()?;
    Some(out)
}

/// Decodes cached thumbnail bytes (what [`encode`] wrote). Anything larger than a thumbnail is
/// refused (a cache file replaced by something else is a miss, never a big decode).
pub fn decode_cached(bytes: &[u8]) -> Result<Rgba, Error> {
    decode_cached_at(bytes, SIDE)
}

/// [`decode_cached`] for a file of tier `side`.
pub fn decode_cached_at(bytes: &[u8], side: u32) -> Result<Rgba, Error> {
    let format = Format::sniff(bytes);
    if let Some(f @ (Format::Jpeg | Format::Qoi)) = format {
        // the header first: a replaced cache file is never a big decode
        let (w, h) = decode::reader(bytes, f)?
            .into_dimensions()
            .map_err(|e| Error::Damaged(e.to_string()))?;
        if w.max(h) > side {
            return Err(Error::TooLarge);
        }
    }
    let rgba = match format {
        Some(Format::Jpeg) => decode::jpeg_or_image(bytes, None)?,
        Some(Format::Qoi) => {
            let img = decode::reader(bytes, Format::Qoi)?
                .decode()
                .map_err(|e| Error::Damaged(e.to_string()))?
                .into_rgba8();
            Rgba {
                width: img.width(),
                height: img.height(),
                pixels: img.into_raw(),
            }
        }
        _ => return Err(Error::Unsupported(String::new())),
    };
    if rgba.width.max(rgba.height) > side {
        return Err(Error::TooLarge);
    }
    Ok(rgba)
}

#[cfg(test)]
#[path = "thumb_tests.rs"]
mod tests;
