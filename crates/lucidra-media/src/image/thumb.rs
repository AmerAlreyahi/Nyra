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
/// ponytail: one size for every scale; add a 640 px level for HiDPI screens (PLAN §4.3's 512).
pub const SIDE: u32 = 320;
/// The cache's JPEG quality (measured in docs/perf.md "Library — thumbnails": 320 px photos are
/// 14–22 KB at 80, no visible blocking at grid size).
pub const QUALITY: u8 = 80;

/// The thumbnail of the image at `path`: the embedded EXIF preview first through `preview` when the
/// file has one of the right aspect (shown while the real one decodes), then the screen level fitted
/// into `SIDE`. Stops (an error of `Error::Io("cancelled")`) once `ticket` is cancelled.
pub fn make(path: &Path, ticket: &Ticket, mut preview: impl FnMut(Rgba)) -> Result<Rgba, Error> {
    let cancelled = || Error::Io("cancelled".into());
    let via_helper = || {
        if ticket.cancelled() {
            return Err(cancelled());
        }
        super::raw_helper::thumb(path, SIDE, ticket)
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
    if let Some(p) = decode::preview(&src, &header) {
        preview(p);
    }
    if ticket.cancelled() {
        return Err(cancelled());
    }
    fit(&src, &header)
}

/// The thumbnail of encoded image `bytes` (an audio file's cover: JPEG, PNG or WebP). A cover
/// past the player's size limit ([`crate::cover::MAX_SIDE`] a side: a 50 MP scan) is refused by
/// its header, before any pixel is made.
pub fn from_bytes(bytes: Vec<u8>) -> Result<Rgba, Error> {
    let format = Format::sniff(&bytes)
        .filter(|f| matches!(f, Format::Jpeg | Format::Png | Format::WebP))
        .ok_or_else(|| Error::Unsupported(String::new()))?;
    let src = Source::new(bytes, format);
    let header = decode::header(&src)?;
    if header.width.max(header.height) > crate::cover::MAX_SIDE {
        return Err(Error::TooLarge);
    }
    fit(&src, &header)
}

fn fit(src: &Source, header: &decode::Header) -> Result<Rgba, Error> {
    if src.format == Format::Raw {
        // AC-RAW-9: the smallest embedded preview that covers the tile, never a develop. (Shipped
        // builds reach here only inside the helper process, through `raw_helper::thumb`.)
        return super::raw::thumb_preview(src, header, SIDE)?
            .ok_or_else(|| Error::Unsupported("raw".into()));
    }
    let screen = decode::screen(src, header, (SIDE, SIDE))?;
    Ok(decode::halve_to(screen, None, SIDE))
}

/// The cached bytes of `rgba`: JPEG when every pixel is opaque, QOI (lossless, keeps alpha)
/// otherwise. `None` only if the encoder fails (the thumbnail is then shown but not cached).
pub fn encode(rgba: &Rgba) -> Option<Vec<u8>> {
    if decode::has_alpha(rgba) {
        return qoi(rgba);
    }
    jpeg(rgba)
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

#[cfg(feature = "turbo")]
fn jpeg(rgba: &Rgba) -> Option<Vec<u8>> {
    let mut c = turbojpeg::Compressor::new().ok()?;
    c.set_quality(i32::from(QUALITY)).ok()?;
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
fn jpeg(rgba: &Rgba) -> Option<Vec<u8>> {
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
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, QUALITY)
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
    let format = Format::sniff(bytes);
    if let Some(f @ (Format::Jpeg | Format::Qoi)) = format {
        // the header first: a replaced cache file is never a big decode
        let (w, h) = decode::reader(bytes, f)?
            .into_dimensions()
            .map_err(|e| Error::Damaged(e.to_string()))?;
        if w.max(h) > SIDE {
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
    if rgba.width.max(rgba.height) > SIDE {
        return Err(Error::TooLarge);
    }
    Ok(rgba)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::image::testing::{encode as enc, halves, solid_jpeg};

    #[test]
    fn ac_lib_6_a_big_photo_becomes_a_320_px_jpeg_that_reads_back() {
        let dir = std::env::temp_dir().join(format!("lucidra-thumb-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("big.jpg");
        std::fs::write(&path, solid_jpeg(1600, 900, [10, 120, 200])).unwrap();
        let mut previews = 0;
        let t = make(&path, &Ticket::new(), |_| previews += 1).expect("decodes");
        assert_eq!((t.width, t.height), (320, 180));
        assert_eq!(previews, 0, "no EXIF preview in this file");
        let bytes = encode(&t).expect("encodes");
        assert_eq!(Format::sniff(&bytes), Some(Format::Jpeg));
        let back = decode_cached(&bytes).expect("reads back");
        assert_eq!((back.width, back.height), (320, 180));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn ac_lib_6_transparency_is_kept_as_qoi() {
        let px = halves(40, 20, true);
        let png = enc(&px, 40, 20, image::ImageFormat::Png);
        let t = from_bytes(png).expect("a PNG cover");
        let bytes = encode(&t).expect("encodes");
        assert_eq!(Format::sniff(&bytes), Some(Format::Qoi));
        assert_eq!(decode_cached(&bytes).unwrap().pixels, t.pixels);
    }

    #[test]
    fn review_a_replaced_cache_file_is_refused_by_its_header_not_decoded() {
        // a JPEG whose header says 30000 × 30000 (its scan data is a few bytes): the size check
        // comes first, so this is TooLarge at once, never a decode of 900 MP
        let mut bytes = solid_jpeg(16, 16, [1, 2, 3]);
        let sof = bytes
            .windows(2)
            .position(|w| w == [0xFF, 0xC0])
            .expect("a baseline JPEG");
        bytes[sof + 5..sof + 7].copy_from_slice(&30_000u16.to_be_bytes());
        bytes[sof + 7..sof + 9].copy_from_slice(&30_000u16.to_be_bytes());
        let t = std::time::Instant::now();
        assert!(matches!(decode_cached(&bytes), Err(Error::TooLarge)));
        assert!(t.elapsed() < std::time::Duration::from_millis(200));
    }

    #[test]
    fn ac_lib_6_a_cancelled_ticket_stops_and_junk_is_refused() {
        let dir = std::env::temp_dir().join(format!("lucidra-thumb-c-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("a.jpg");
        std::fs::write(&path, solid_jpeg(64, 64, [1, 2, 3])).unwrap();
        let t = Ticket::new();
        t.cancel();
        assert!(make(&path, &t, |_| {}).is_err());
        assert!(decode_cached(b"not a thumbnail").is_err());
        assert!(from_bytes(b"GIF89a....".to_vec()).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// AC-RAW-9 (was `rereview_low_thumb_skips_raw_files`): a RAW's library thumbnail is its
    /// embedded preview fitted to the tile, never a develop; a RAW with no usable preview is
    /// `Unsupported` (the tile keeps its placeholder).
    #[test]
    fn ac_raw_9_thumb_uses_the_embedded_preview_and_never_develops() {
        let dir = std::env::temp_dir().join(format!("lucidra-thumb-raw-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let prev_jpg = solid_jpeg(800, 600, [10, 120, 200]);
        let dng_with = |prev: bool| {
            crate::image::testing::dng(
                64,
                48,
                |_, _| [30_000, 30_000, 30_000],
                prev.then_some((800, 600, prev_jpg.as_slice())),
                Some(1),
                &[],
                &[],
                &[],
            )
        };
        let none = dir.join("no_prev.dng");
        std::fs::write(&none, dng_with(false)).unwrap();
        assert!(matches!(
            make(&none, &Ticket::new(), |_| {}),
            Err(Error::Unsupported(_))
        ));
        let some = dir.join("with_prev.dng");
        std::fs::write(&some, dng_with(true)).unwrap();
        let t = make(&some, &Ticket::new(), |_| {}).unwrap();
        assert_eq!((t.width, t.height), (400, 300)); // 800 halved once: stops above SIDE
        // the preview's colour (blue-ish), not the grey sensor
        assert!(t.pixels[2] > t.pixels[0]);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
