// SPDX-License-Identifier: GPL-3.0-or-later
//! Cover art (AC-AUDIO-5): JPEG / PNG bytes decoded and scaled to the sizes the player draws
//! (the stage, ≤ 480 px, and a queue row, 40 px), plus the stage card's tint (the art's mean
//! colour). Blocking: call from a worker thread.
use image::imageops::FilterType;

/// One decoded size, RGBA8, straight alpha.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rgba {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
}

/// A cover at the player's two sizes and its mean colour (0–255 RGB).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cover {
    pub stage: Rgba,
    pub row: Rgba,
    pub mean: [u8; 3],
}

/// The stage's largest art (`now_playing` `ART_WIDE`) and a queue row's (`QUEUE_ART`), in
/// physical px at scale 1; the caller passes its scale factor.
pub const STAGE_PX: u32 = 480;
pub const ROW_PX: u32 = 40;

/// The largest cover decoded (each side) and the most memory a decode may take: a cover is
/// shown at most 480 pt (×4 at the highest scale), so anything bigger is wasted work.
pub const MAX_SIDE: u32 = 4096;
pub const MAX_ALLOC: u64 = 96 * 1024 * 1024;
/// Encoded covers past this are not read at all.
pub const MAX_BYTES: usize = 24 * 1024 * 1024;

/// Decodes `bytes` (JPEG, PNG or WebP) and makes the two sizes at `scale` (HiDPI), each a centred
/// square crop. `None` for anything that does not decode, or is larger than [`MAX_SIDE`] /
/// [`MAX_ALLOC`] / [`MAX_BYTES`] (an 8000 × 8000 PNG would take ~490 MB).
pub fn decode(bytes: &[u8], scale: f32) -> Option<Cover> {
    if bytes.len() > MAX_BYTES {
        return None;
    }
    let format = image::guess_format(bytes).ok()?;
    if !matches!(
        format,
        image::ImageFormat::Jpeg | image::ImageFormat::Png | image::ImageFormat::WebP
    ) {
        return None;
    }
    let mut reader = image::ImageReader::with_format(std::io::Cursor::new(bytes), format);
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(MAX_SIDE);
    limits.max_image_height = Some(MAX_SIDE);
    limits.max_alloc = Some(MAX_ALLOC);
    reader.limits(limits);
    let img = reader.decode().ok()?;
    let (w, h) = (img.width(), img.height());
    if w == 0 || h == 0 {
        return None;
    }
    // the centred square
    let side = w.min(h);
    let square = img.crop_imm((w - side) / 2, (h - side) / 2, side, side);
    let size = |px: u32| ((px as f32 * scale.clamp(1.0, 4.0)).round() as u32).min(side);
    // the stage size first (Triangle: smooth, fast), the row from it (fewer pixels to read)
    let stage = square.resize_exact(size(STAGE_PX), size(STAGE_PX), FilterType::Triangle);
    let row = stage.resize_exact(size(ROW_PX), size(ROW_PX), FilterType::Triangle);
    let rgba = |i: image::DynamicImage| {
        let i = i.into_rgba8();
        Rgba {
            width: i.width(),
            height: i.height(),
            pixels: i.into_raw(),
        }
    };
    let row = rgba(row);
    let mean = mean(&row.pixels);
    Some(Cover {
        stage: rgba(stage),
        row,
        mean,
    })
}

/// A library thumbnail (a cover at most 320 px, `lucidra_library::thumbs`) as a list row's centred
/// square, `side` px (never scaled up): the textures of the rows on screen stay small (a 320 px
/// RGBA texture is 400 KB, a 80 px one 25 KB). `None` for an empty picture.
pub fn row_from_thumb(thumb: &crate::image::Rgba, side: u32) -> Option<crate::image::Rgba> {
    let src = image::RgbaImage::from_raw(thumb.width, thumb.height, thumb.pixels.clone())?;
    let (w, h) = src.dimensions();
    let square = w.min(h);
    if square == 0 {
        return None;
    }
    let crop = image::imageops::crop_imm(&src, (w - square) / 2, (h - square) / 2, square, square)
        .to_image();
    let side = side.min(square);
    let out = image::imageops::resize(&crop, side, side, FilterType::Triangle);
    Some(crate::image::Rgba {
        width: side,
        height: side,
        pixels: out.into_raw(),
    })
}

/// The mean RGB of RGBA pixels.
fn mean(px: &[u8]) -> [u8; 3] {
    let n = (px.len() / 4).max(1) as u64;
    let mut sum = [0u64; 3];
    for p in px.as_chunks::<4>().0 {
        for (s, v) in sum.iter_mut().zip(p) {
            *s += u64::from(*v);
        }
    }
    sum.map(|s| (s / n) as u8)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn png(w: u32, h: u32, rgb: [u8; 3]) -> Vec<u8> {
        let img = image::RgbaImage::from_pixel(w, h, image::Rgba([rgb[0], rgb[1], rgb[2], 255]));
        let mut out = std::io::Cursor::new(Vec::new());
        img.write_to(&mut out, image::ImageFormat::Png).unwrap();
        out.into_inner()
    }

    #[test]
    fn ac_audio_5_a_cover_decodes_to_the_stage_and_row_sizes_with_its_colour() {
        let c = decode(&png(1200, 1000, [200, 100, 50]), 1.0).unwrap();
        assert_eq!((c.stage.width, c.stage.height), (480, 480));
        assert_eq!((c.row.width, c.row.height), (40, 40));
        assert_eq!(c.row.pixels.len(), 40 * 40 * 4);
        assert_eq!(c.mean, [200, 100, 50]);
        // HiDPI: twice the pixels; a small cover is never scaled up
        let c = decode(&png(600, 600, [0, 0, 0]), 2.0).unwrap();
        assert_eq!(c.stage.width, 600);
        assert_eq!(c.row.width, 80);
    }

    /// Review should-fix 9: a huge cover is refused before it takes hundreds of MB.
    #[test]
    fn ac_audio_5_an_oversized_cover_is_refused() {
        let big = png(MAX_SIDE + 1, 8, [9, 9, 9]);
        assert_eq!(decode(&big, 1.0), None);
        assert!(decode(&png(MAX_SIDE, 8, [9, 9, 9]), 1.0).is_some());
    }

    #[test]
    fn ac_audio_5_junk_and_other_formats_give_nothing() {
        assert_eq!(decode(b"not an image", 1.0), None);
        assert_eq!(decode(&[], 1.0), None);
        // a GIF header: not a cover format Lucidra decodes here
        assert_eq!(decode(b"GIF89a\x01\x00\x01\x00\x00\x00\x00", 1.0), None);
        // a PNG cut short
        let mut cut = png(64, 64, [1, 2, 3]);
        cut.truncate(cut.len() / 2);
        assert_eq!(decode(&cut, 1.0), None);
    }
}
