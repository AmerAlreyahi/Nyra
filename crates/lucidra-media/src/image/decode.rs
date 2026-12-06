// SPDX-License-Identifier: GPL-3.0-or-later
//! The decoders (ADR 0005, ADR 0011 §4, §8): read a file once, then its header, its embedded
//! preview, a screen-sized level and the full level, each as upright RGBA8 (straight alpha).
//! Blocking and CPU-heavy: call from the decode pool, never from the UI thread.
use std::fmt;
use std::io::Cursor;
use std::path::Path;

use super::format::Format;
use super::orient::Orientation;
pub use crate::cover::Rgba;

/// The full level's longest side (ADR 0011 §6: no tiles yet; every GPU and iced's atlas take it).
pub const MAX_SIDE: u32 = 8192;
/// What `image` may allocate for one decode (a 100 MP RGBA16 TIFF is 800 MB: refused, not an OOM).
const MAX_ALLOC: u64 = 1 << 30;

/// Why a file did not open (the error card's cause, AC-VIEW-10).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    /// The file is gone (moved, deleted, an unplugged drive).
    Missing,
    /// The OS refused to read it.
    Denied,
    /// Another read error (the OS's words).
    Io(String),
    /// The file has no bytes.
    Empty,
    /// Not an image this build decodes (the extension, lower case; empty when it has none).
    Unsupported(String),
    /// The decoder refused it: damaged, truncated or not what its name says (the decoder's words).
    Damaged(String),
    /// Larger than the decoders may allocate (`MAX_ALLOC`).
    TooLarge,
    /// The decoder panicked (a bug: caught on the worker, AC-VIEW-10).
    Crashed,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Missing => write!(f, "the file is not there"),
            Error::Denied => write!(f, "permission denied"),
            Error::Io(e) => write!(f, "read error: {e}"),
            Error::Empty => write!(f, "the file is empty"),
            Error::Unsupported(ext) => write!(f, "unsupported type .{ext}"),
            Error::Damaged(e) => write!(f, "damaged or incomplete: {e}"),
            Error::TooLarge => write!(f, "too large to decode"),
            Error::Crashed => write!(f, "the decoder failed"),
        }
    }
}

impl std::error::Error for Error {}

/// A file's bytes and its format (by content; by extension when the content has no signature).
pub struct Source {
    pub bytes: Vec<u8>,
    pub format: Format,
    exif: Option<exif::Exif>,
}

impl Source {
    /// `bytes` as `format` (tests, and callers that already hold the bytes).
    pub fn new(bytes: Vec<u8>, format: Format) -> Source {
        let exif = match format {
            Format::Jpeg | Format::Tiff | Format::Png | Format::WebP | Format::Avif => {
                exif::Reader::new()
                    .read_from_container(&mut Cursor::new(&bytes))
                    .ok()
            }
            _ => None,
        };
        Source {
            bytes,
            format,
            exif,
        }
    }

    /// The parsed EXIF block, when the file has one.
    pub fn exif(&self) -> Option<&exif::Exif> {
        self.exif.as_ref()
    }
}

/// Reads `path` whole (one read; every level decodes from these bytes).
pub fn read(path: &Path) -> Result<Source, Error> {
    let bytes = std::fs::read(path).map_err(|e| match e.kind() {
        std::io::ErrorKind::NotFound => Error::Missing,
        std::io::ErrorKind::PermissionDenied => Error::Denied,
        _ => Error::Io(e.to_string()),
    })?;
    if bytes.is_empty() {
        return Err(Error::Empty);
    }
    let format = Format::sniff(&bytes)
        .or_else(|| Format::of_path(path))
        .filter(|f| f.supported())
        .ok_or_else(|| {
            Error::Unsupported(
                path.extension()
                    .map(|e| e.to_string_lossy().to_lowercase())
                    .unwrap_or_default(),
            )
        })?;
    Ok(Source::new(bytes, format))
}

/// What the header says: the shown size (orientation applied) and how to turn the pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Header {
    pub format: Format,
    pub width: u32,
    pub height: u32,
    pub orientation: Orientation,
    /// The file's size in bytes.
    pub file_bytes: u64,
}

/// The header of `src` (no pixel decoded; SVG parses the document).
pub fn header(src: &Source) -> Result<Header, Error> {
    let orientation = match src.format {
        // JXL carries its own orientation and jxl-oxide applies it
        Format::Jxl | Format::Svg => Orientation::UPRIGHT,
        _ => exif_orientation(src),
    };
    let (w, h) = match src.format {
        Format::Jxl => {
            let image = jxl(&src.bytes)?;
            (image.width(), image.height())
        }
        Format::Svg => {
            let size = svg_tree(&src.bytes)?.size();
            (
                size.width().ceil().max(1.0) as u32,
                size.height().ceil().max(1.0) as u32,
            )
        }
        _ => {
            let stored = stored_size(src)?;
            orientation.shown(stored.0, stored.1)
        }
    };
    if w == 0 || h == 0 {
        return Err(Error::Damaged("zero size".into()));
    }
    Ok(Header {
        format: src.format,
        width: w,
        height: h,
        orientation,
        file_bytes: src.bytes.len() as u64,
    })
}

/// The EXIF orientation (1 when there is none).
fn exif_orientation(src: &Source) -> Orientation {
    src.exif()
        .and_then(|e| e.get_field(exif::Tag::Orientation, exif::In::PRIMARY))
        .and_then(|f| f.value.get_uint(0))
        .map_or(Orientation::UPRIGHT, Orientation::new)
}

/// The stored (not oriented) size from the format's header.
fn stored_size(src: &Source) -> Result<(u32, u32), Error> {
    #[cfg(feature = "turbo")]
    if src.format == Format::Jpeg
        && let Ok(h) = turbojpeg::read_header(&src.bytes)
    {
        return Ok((h.width as u32, h.height as u32));
    }
    reader(src)?.into_dimensions().map_err(image_error)
}

/// The embedded preview (EXIF IFD1 thumbnail, JPEG), upright. `None`: there is none, or it does
/// not decode (the screen level follows anyway).
pub fn preview(src: &Source, header: &Header) -> Option<Rgba> {
    let exif = src.exif()?;
    let offset = exif
        .get_field(exif::Tag::JPEGInterchangeFormat, exif::In::THUMBNAIL)?
        .value
        .get_uint(0)? as usize;
    let len = exif
        .get_field(exif::Tag::JPEGInterchangeFormatLength, exif::In::THUMBNAIL)?
        .value
        .get_uint(0)? as usize;
    let thumb = exif.buf().get(offset..offset.checked_add(len)?)?;
    let rgba = jpeg_or_image(thumb, None).ok()?;
    let (pixels, width, height) = header
        .orientation
        .apply(rgba.pixels, rgba.width, rgba.height);
    // a thumbnail of another aspect (a 4:3 thumb of a 16:9 photo, black bands) would jump
    let (a, b) = (
        width as f32 / height as f32,
        header.width as f32 / header.height as f32,
    );
    ((a / b - 1.0).abs() < 0.05).then_some(Rgba {
        width,
        height,
        pixels,
    })
}

/// The size of a `w × h` image fitted inside `room` (never enlarged, at least 1 × 1).
pub fn fit_size(w: u32, h: u32, room: (u32, u32)) -> (u32, u32) {
    let z = (room.0 as f64 / w as f64)
        .min(room.1 as f64 / h as f64)
        .min(1.0);
    (
        ((w as f64 * z).round() as u32).max(1),
        ((h as f64 * z).round() as u32).max(1),
    )
}

/// The screen level: at least the fitted size in `room` device px (or the whole image when it is
/// smaller), upright. JPEG decodes DCT-scaled; other formats decode whole and are halved down.
pub fn screen(src: &Source, header: &Header, room: (u32, u32)) -> Result<Rgba, Error> {
    let fit = fit_size(header.width, header.height, room);
    level(src, header, Some(fit))
}

/// The full level (at most `MAX_SIDE` on its long side), upright.
pub fn full(src: &Source, header: &Header) -> Result<Rgba, Error> {
    level(src, header, None)
}

/// Decodes `src` to at least `want` (shown px; `None`: as large as allowed), upright.
fn level(src: &Source, header: &Header, want: Option<(u32, u32)>) -> Result<Rgba, Error> {
    // the decoders see the stored (not turned) image
    let stored_want = want.map(|(w, h)| match header.orientation.swaps() {
        true => (h, w),
        false => (w, h),
    });
    let rgba = match src.format {
        Format::Svg => {
            let size = want.unwrap_or_else(|| {
                // vector: the full level is drawn large enough for a 4× zoom of a typical icon
                let long = header.width.max(header.height).max(1) as f64;
                let z = (4096.0 / long).max(1.0).min(MAX_SIDE as f64 / long);
                (
                    (header.width as f64 * z).round() as u32,
                    (header.height as f64 * z).round() as u32,
                )
            });
            return svg(&src.bytes, size);
        }
        Format::Jxl => jxl_rgba(&src.bytes)?,
        Format::Jpeg => jpeg_or_image(&src.bytes, stored_want)?,
        _ => decode_image(src)?,
    };
    let rgba = halve_to(rgba, stored_want, MAX_SIDE);
    let (pixels, width, height) = header
        .orientation
        .apply(rgba.pixels, rgba.width, rgba.height);
    Ok(Rgba {
        width,
        height,
        pixels,
    })
}

/// Halves `rgba` (2 × 2 box) while both sides stay ≥ `min` (`None`: no such step), and while
/// the long side is above `max_side`.
pub fn halve_to(mut rgba: Rgba, min: Option<(u32, u32)>, max_side: u32) -> Rgba {
    loop {
        let (w, h) = (rgba.width, rgba.height);
        let roomy = min.is_some_and(|(mw, mh)| w / 2 >= mw.max(1) && h / 2 >= mh.max(1));
        let huge = w.max(h) > max_side && w >= 2 && h >= 2;
        if !(roomy || huge) {
            return rgba;
        }
        rgba = halve(&rgba);
    }
}

/// One 2 × 2 box step (an odd last row / column is dropped).
fn halve(src: &Rgba) -> Rgba {
    let (w, h) = (src.width / 2, src.height / 2);
    let stride = src.width as usize * 4;
    let mut out = Vec::with_capacity(w as usize * h as usize * 4);
    for y in 0..h as usize {
        let r0 = &src.pixels[2 * y * stride..][..stride];
        let r1 = &src.pixels[(2 * y + 1) * stride..][..stride];
        for x in 0..w as usize {
            let a = 8 * x;
            for c in 0..4 {
                let s = u16::from(r0[a + c])
                    + u16::from(r0[a + 4 + c])
                    + u16::from(r1[a + c])
                    + u16::from(r1[a + 4 + c]);
                out.push(((s + 2) / 4) as u8);
            }
        }
    }
    Rgba {
        width: w,
        height: h,
        pixels: out,
    }
}

/// A JPEG through libjpeg-turbo, DCT-scaled to the smallest of 1/8 … 8/8 that still covers
/// `want` (stored px; `None`: full, within `MAX_SIDE`), RGBA straight out of the decoder; any
/// turbo error (CMYK, an odd marker) falls back to `image` (zune-jpeg).
fn jpeg_or_image(bytes: &[u8], want: Option<(u32, u32)>) -> Result<Rgba, Error> {
    #[cfg(feature = "turbo")]
    if let Ok(rgba) = turbo(bytes, want) {
        return Ok(rgba);
    }
    let _ = want;
    let src = Source {
        bytes: bytes.to_vec(),
        format: Format::Jpeg,
        exif: None,
    };
    decode_image(&src)
}

/// The eighths libjpeg-turbo can scale a JPEG by, as `n` of `n/8`, for a `w × h` image to cover
/// `want` and stay within `MAX_SIDE`.
pub fn dct_eighths(w: u32, h: u32, want: Option<(u32, u32)>) -> usize {
    let scaled = |n: usize, d: u32| (d as usize * n).div_ceil(8);
    let fits = |n: usize| scaled(n, w.max(h)) <= MAX_SIDE as usize;
    let covers = |n: usize| match want {
        Some((ww, wh)) => scaled(n, w) >= ww as usize && scaled(n, h) >= wh as usize,
        None => true,
    };
    match want {
        Some(_) => (1..=8).find(|&n| covers(n)).unwrap_or(8),
        None => (1..=8).rev().find(|&n| fits(n)).unwrap_or(1),
    }
}

#[cfg(feature = "turbo")]
fn turbo(bytes: &[u8], want: Option<(u32, u32)>) -> Result<Rgba, Error> {
    let damaged = |e: turbojpeg::Error| Error::Damaged(e.to_string());
    let mut d = turbojpeg::Decompressor::new().map_err(damaged)?;
    let head = d.read_header(bytes).map_err(damaged)?;
    let n = dct_eighths(head.width as u32, head.height as u32, want);
    let factor = turbojpeg::ScalingFactor::new(n, 8);
    d.set_scaling_factor(factor).map_err(damaged)?;
    let s = head.scaled(factor);
    let len = s
        .width
        .checked_mul(s.height)
        .and_then(|p| p.checked_mul(4))
        .filter(|&l| (l as u64) <= MAX_ALLOC)
        .ok_or(Error::TooLarge)?;
    let mut pixels = vec![0u8; len];
    d.decompress(
        bytes,
        turbojpeg::Image {
            pixels: pixels.as_mut_slice(),
            width: s.width,
            pitch: s.width * 4,
            height: s.height,
            format: turbojpeg::PixelFormat::RGBA,
        },
    )
    .map_err(damaged)?;
    Ok(Rgba {
        width: s.width as u32,
        height: s.height as u32,
        pixels,
    })
}

/// `image`'s reader for `src` with the allocation limit.
fn reader(src: &Source) -> Result<image::ImageReader<Cursor<&[u8]>>, Error> {
    let format = match src.format {
        Format::Jpeg => image::ImageFormat::Jpeg,
        Format::Png => image::ImageFormat::Png,
        Format::Gif => image::ImageFormat::Gif,
        Format::WebP => image::ImageFormat::WebP,
        Format::Bmp => image::ImageFormat::Bmp,
        Format::Tiff => image::ImageFormat::Tiff,
        Format::Ico => image::ImageFormat::Ico,
        Format::Tga => image::ImageFormat::Tga,
        Format::Qoi => image::ImageFormat::Qoi,
        Format::Avif => image::ImageFormat::Avif,
        Format::Jxl | Format::Svg => {
            return Err(Error::Unsupported(src.format.extensions()[0].into()));
        }
    };
    let mut r = image::ImageReader::with_format(Cursor::new(src.bytes.as_slice()), format);
    let mut limits = image::Limits::default();
    limits.max_alloc = Some(MAX_ALLOC);
    r.limits(limits);
    Ok(r)
}

/// A whole image through `image` (GIF: its first frame), as RGBA8.
fn decode_image(src: &Source) -> Result<Rgba, Error> {
    let img = reader(src)?.decode().map_err(image_error)?;
    let rgba = img.into_rgba8();
    Ok(Rgba {
        width: rgba.width(),
        height: rgba.height(),
        pixels: rgba.into_raw(),
    })
}

fn image_error(e: image::ImageError) -> Error {
    match e {
        image::ImageError::Limits(_) => Error::TooLarge,
        image::ImageError::Unsupported(u) => Error::Damaged(u.to_string()),
        other => Error::Damaged(other.to_string()),
    }
}

fn jxl(bytes: &[u8]) -> Result<jxl_oxide::JxlImage, Error> {
    let mut image = jxl_oxide::JxlImage::builder()
        .read(Cursor::new(bytes))
        .map_err(|e| Error::Damaged(e.to_string()))?;
    image.request_color_encoding(jxl_oxide::EnumColourEncoding::srgb(
        jxl_oxide::RenderingIntent::Relative,
    ));
    Ok(image)
}

/// A JPEG XL's first frame, upright (jxl-oxide applies its orientation), as RGBA8.
fn jxl_rgba(bytes: &[u8]) -> Result<Rgba, Error> {
    let image = jxl(bytes)?;
    let (w, h) = (image.width(), image.height());
    if u64::from(w) * u64::from(h) * 4 > MAX_ALLOC {
        return Err(Error::TooLarge);
    }
    let render = image
        .render_frame(0)
        .map_err(|e| Error::Damaged(e.to_string()))?;
    let mut stream = render.stream();
    let (w, h, ch) = (stream.width(), stream.height(), stream.channels() as usize);
    let mut buf = vec![0u8; w as usize * h as usize * ch];
    stream.write_to_buffer(&mut buf);
    let pixels = match ch {
        4 => buf,
        3 => buf
            .chunks_exact(3)
            .flat_map(|p| [p[0], p[1], p[2], 255])
            .collect(),
        2 => buf
            .chunks_exact(2)
            .flat_map(|p| [p[0], p[0], p[0], p[1]])
            .collect(),
        1 => buf.iter().flat_map(|&v| [v, v, v, 255]).collect(),
        // CMYK (black channel) and others: the first three as colour
        n => buf
            .chunks_exact(n)
            .flat_map(|p| [p[0], p[1], p[2], 255])
            .collect(),
    };
    Ok(Rgba {
        width: w,
        height: h,
        pixels,
    })
}

/// The SVG document (system fonts are loaded once, and only when the file has text).
fn svg_tree(bytes: &[u8]) -> Result<resvg::usvg::Tree, Error> {
    use std::sync::{Arc, OnceLock};
    static FONTS: OnceLock<Arc<resvg::usvg::fontdb::Database>> = OnceLock::new();
    let mut options = resvg::usvg::Options::default();
    if bytes.windows(5).any(|w| w == b"<text") {
        options.fontdb = FONTS
            .get_or_init(|| {
                let mut db = resvg::usvg::fontdb::Database::new();
                db.load_system_fonts();
                Arc::new(db)
            })
            .clone();
    }
    resvg::usvg::Tree::from_data(bytes, &options).map_err(|e| Error::Damaged(e.to_string()))
}

/// The SVG drawn to `size` px (straight alpha, as iced takes it).
fn svg(bytes: &[u8], size: (u32, u32)) -> Result<Rgba, Error> {
    let tree = svg_tree(bytes)?;
    let (w, h) = (size.0.clamp(1, MAX_SIDE), size.1.clamp(1, MAX_SIDE));
    let mut pixmap = resvg::tiny_skia::Pixmap::new(w, h).ok_or(Error::TooLarge)?;
    let s = tree.size();
    resvg::render(
        &tree,
        resvg::tiny_skia::Transform::from_scale(w as f32 / s.width(), h as f32 / s.height()),
        &mut pixmap.as_mut(),
    );
    let mut pixels = pixmap.take();
    for p in pixels.chunks_exact_mut(4) {
        let a = u16::from(p[3]);
        if a != 0 && a != 255 {
            for c in &mut p[..3] {
                *c = ((u16::from(*c) * 255 + a / 2) / a).min(255) as u8;
            }
        }
    }
    Ok(Rgba {
        width: w,
        height: h,
        pixels,
    })
}

/// Any pixel is not fully opaque (the checker stage, AC-VIEW-9).
pub fn has_alpha(rgba: &Rgba) -> bool {
    rgba.pixels.chunks_exact(4).any(|p| p[3] != 255)
}

#[cfg(test)]
mod tests {
    use super::super::testing::{
        self, AVIF_8X6, JXL_8X6, LEFT, RIGHT, halves, mean, near, quarters,
    };
    use super::*;
    use image::ImageFormat as F;

    fn src(bytes: Vec<u8>) -> Source {
        let format = Format::sniff(&bytes).expect("a known signature");
        Source::new(bytes, format)
    }

    /// Decodes `bytes` whole and checks size, the two halves' colours and the alpha.
    fn check(bytes: Vec<u8>, w: u32, h: u32, tolerance: u8, alpha: bool) {
        let s = src(bytes);
        let head = header(&s).unwrap();
        assert_eq!((head.width, head.height), (w, h), "{:?}", s.format);
        let px = full(&s, &head).unwrap();
        assert_eq!((px.width, px.height), (w, h));
        let left = mean(&px.pixels, w, (0, 0, w / 2, h / 2));
        let right = mean(&px.pixels, w, (w / 2, 0, w / 2, h / 2));
        assert!(near(left, LEFT, tolerance), "{:?} left {left:?}", s.format);
        assert!(
            near(right, RIGHT, tolerance),
            "{:?} right {right:?}",
            s.format
        );
        assert_eq!(has_alpha(&px), alpha, "{:?} alpha", s.format);
    }

    #[test]
    fn ac_view_9_every_raster_format_decodes() {
        let (w, h) = (16, 12);
        let opaque = halves(w, h, false);
        let clear = halves(w, h, true);
        check(testing::encode(&opaque, w, h, F::Jpeg), w, h, 12, false);
        check(testing::encode(&clear, w, h, F::Png), w, h, 0, true);
        check(testing::encode(&opaque, w, h, F::Gif), w, h, 8, false);
        check(testing::encode(&clear, w, h, F::WebP), w, h, 0, true);
        check(testing::encode(&opaque, w, h, F::Bmp), w, h, 0, false);
        check(testing::encode(&clear, w, h, F::Tiff), w, h, 0, true);
        check(testing::encode(&clear, w, h, F::Ico), w, h, 0, true);
        check(testing::encode(&clear, w, h, F::Qoi), w, h, 0, true);
    }

    #[test]
    fn ac_view_9_tga_decodes_by_its_extension() {
        // TGA has no signature: the extension names it
        let (w, h) = (16, 12);
        let bytes = testing::encode(&halves(w, h, false), w, h, F::Tga);
        assert_eq!(Format::sniff(&bytes), None);
        let s = Source::new(bytes, Format::Tga);
        let head = header(&s).unwrap();
        let px = full(&s, &head).unwrap();
        assert!(near(mean(&px.pixels, w, (0, 0, 8, 6)), LEFT, 0));
    }

    #[test]
    fn ac_view_9_jpeg_xl_decodes() {
        check(JXL_8X6.to_vec(), 8, 6, 2, false);
    }

    #[cfg(feature = "avif")]
    #[test]
    fn ac_view_9_avif_decodes() {
        check(AVIF_8X6.to_vec(), 8, 6, 24, false);
    }

    #[test]
    fn ac_view_9_avif_is_named_even_without_its_decoder() {
        assert_eq!(Format::sniff(&AVIF_8X6), Some(Format::Avif));
    }

    #[test]
    fn ac_view_9_svg_draws_at_the_size_asked() {
        let svg = br##"<svg xmlns="http://www.w3.org/2000/svg" width="40" height="20">
            <rect width="20" height="20" fill="#c86432"/>
            <rect x="20" width="20" height="20" fill="#3264c8" fill-opacity="0.5"/></svg>"##;
        let s = src(svg.to_vec());
        let head = header(&s).unwrap();
        assert_eq!((head.width, head.height), (40, 20));
        let px = screen(&s, &head, (80, 80)).unwrap();
        // never enlarged past its own size for the screen level
        assert_eq!((px.width, px.height), (40, 20));
        assert!(near(mean(&px.pixels, 40, (2, 2, 10, 10)), LEFT, 2));
        assert!(has_alpha(&px), "the half-transparent half");
        let big = full(&s, &head).unwrap();
        assert_eq!(big.width, 4096, "vector: drawn large for zoom");
    }

    #[test]
    fn ac_view_9_gif_shows_its_first_frame() {
        use image::codecs::gif::GifEncoder;
        let mut out = Vec::new();
        {
            let mut enc = GifEncoder::new(&mut out);
            let frame = |rgb: [u8; 3]| {
                let px: Vec<u8> = (0..64)
                    .flat_map(|_| [rgb[0], rgb[1], rgb[2], 255])
                    .collect();
                image::Frame::new(image::RgbaImage::from_raw(8, 8, px).unwrap())
            };
            enc.encode_frames([frame([255, 0, 0]), frame([0, 0, 255])])
                .unwrap();
        }
        let s = src(out);
        let head = header(&s).unwrap();
        let px = full(&s, &head).unwrap();
        assert!(near(mean(&px.pixels, 8, (0, 0, 8, 8)), [255, 0, 0], 4));
    }

    #[test]
    fn ac_view_4_the_header_comes_without_decoding() {
        let bytes = testing::encode(&halves(64, 32, false), 64, 32, F::Jpeg);
        let s = src(bytes);
        let h = header(&s).unwrap();
        assert_eq!((h.width, h.height, h.format), (64, 32, Format::Jpeg));
        assert_eq!(h.file_bytes, s.bytes.len() as u64);
    }

    #[test]
    fn ac_view_4_dct_scaling_picks_the_smallest_cover() {
        // 6000 × 4000 into a 2160 × 1440 fit: 3/8 gives 2250 × 1500
        assert_eq!(dct_eighths(6000, 4000, Some((2160, 1440))), 3);
        // a small stage: 1/8
        assert_eq!(dct_eighths(6000, 4000, Some((300, 200))), 1);
        // the image is smaller than the stage: whole
        assert_eq!(dct_eighths(800, 600, Some((800, 600))), 8);
        // full level: whole when it fits MAX_SIDE, else the largest that does
        assert_eq!(dct_eighths(6000, 4000, None), 8);
        assert_eq!(dct_eighths(12000, 8000, None), 5);
    }

    #[test]
    fn ac_view_4_the_screen_level_covers_the_stage_and_no_more() {
        let (w, h) = (640, 480);
        let bytes = testing::encode(&halves(w, h, false), w, h, F::Png);
        let s = src(bytes);
        let head = header(&s).unwrap();
        // a 100 × 100 stage: the fit is 100 × 75; halved while ≥ that: 160 × 120
        let px = screen(&s, &head, (100, 100)).unwrap();
        assert_eq!((px.width, px.height), (160, 120));
        let jpeg = src(testing::encode(&halves(w, h, false), w, h, F::Jpeg));
        let head = header(&jpeg).unwrap();
        let px = screen(&jpeg, &head, (100, 100)).unwrap();
        assert!(
            px.width >= 100 && px.height >= 75,
            "{}×{}",
            px.width,
            px.height
        );
        assert!(px.width <= 200, "DCT-scaled, not whole: {}", px.width);
    }

    #[test]
    fn ac_view_4_halving_keeps_the_colours_and_respects_max_side() {
        let img = Rgba {
            width: 9,
            height: 4,
            pixels: halves(9, 4, false),
        };
        let small = halve_to(img, None, 4);
        assert_eq!((small.width, small.height), (4, 2));
        assert!(near(mean(&small.pixels, 4, (0, 0, 1, 1)), LEFT, 0));
    }

    #[test]
    fn ac_view_4_the_embedded_preview_is_found_and_turned() {
        let main = testing::encode(&quarters(64, 48), 64, 48, F::Jpeg);
        let thumb = testing::encode(&quarters(16, 12), 16, 12, F::Jpeg);
        // stored as is, shown turned a quarter clockwise (6)
        let jpeg = testing::jpeg_with_exif(&main, &[], &[], &[], Some(6), Some(&thumb));
        let s = src(jpeg);
        let head = header(&s).unwrap();
        assert_eq!((head.width, head.height), (48, 64));
        let p = preview(&s, &head).expect("the IFD1 thumbnail");
        assert_eq!((p.width, p.height), (12, 16));
        // the stored top-left (red) is shown top-right
        assert!(near(mean(&p.pixels, 12, (7, 1, 4, 5)), [255, 0, 0], 40));
        // no EXIF: no preview
        let plain = src(main);
        assert!(preview(&plain, &header(&plain).unwrap()).is_none());
    }

    #[test]
    fn ac_view_6_jpegs_with_every_orientation_tag_decode_upright() {
        // What the camera stored for an upright 32 × 16 "quarters" picture under each tag, built
        // by turning it the opposite way; decoding must give the upright picture back.
        let upright = quarters(32, 16);
        for tag in 1..=8u16 {
            let inverse = match tag {
                6 => 8,
                8 => 6,
                t => t, // 1–5 and 7 are their own inverses
            };
            let (stored, sw, sh) =
                Orientation::new(u32::from(inverse)).apply(upright.clone(), 32, 16);
            let jpeg = testing::encode(&stored, sw, sh, F::Jpeg);
            let jpeg = testing::jpeg_with_exif(&jpeg, &[], &[], &[], Some(tag), None);
            let s = src(jpeg);
            let head = header(&s).unwrap();
            assert_eq!((head.width, head.height), (32, 16), "tag {tag}");
            let px = full(&s, &head).unwrap();
            assert_eq!((px.width, px.height), (32, 16), "tag {tag}");
            let at = |x, y| mean(&px.pixels, 32, (x, y, 4, 4));
            assert!(
                near(at(4, 2), [255, 0, 0], 40),
                "tag {tag}: top-left {:?}",
                at(4, 2)
            );
            assert!(near(at(22, 2), [0, 255, 0], 40), "tag {tag}: top-right");
            assert!(near(at(4, 10), [0, 0, 255], 40), "tag {tag}: bottom-left");
            assert!(
                near(at(22, 10), [255, 255, 255], 40),
                "tag {tag}: bottom-right"
            );
        }
    }

    #[test]
    fn ac_view_10_bad_files_are_errors_not_panics() {
        let dir = std::env::temp_dir().join(format!("lucidra-decode-bad-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let empty = dir.join("empty.jpg");
        std::fs::write(&empty, b"").unwrap();
        assert_eq!(read(&empty).err(), Some(Error::Empty));
        assert_eq!(read(&dir.join("gone.jpg")).err(), Some(Error::Missing));
        let junk = dir.join("notes.xyz");
        std::fs::write(&junk, b"hello").unwrap();
        assert_eq!(read(&junk).err(), Some(Error::Unsupported("xyz".into())));
        // truncated JPEGs and PNGs: the header may read, the pixels must not panic
        let jpeg = testing::encode(&halves(64, 64, false), 64, 64, F::Jpeg);
        let png = testing::encode(&halves(64, 64, false), 64, 64, F::Png);
        for bytes in [
            jpeg[..jpeg.len() / 3].to_vec(),
            png[..png.len() / 2].to_vec(),
            jpeg[..20].to_vec(),
        ] {
            let s = src(bytes);
            if let Ok(h) = header(&s) {
                let _ = full(&s, &h);
                let _ = screen(&s, &h, (10, 10));
            }
        }
        // a JPEG name on junk bytes: the extension is tried and the decoder refuses
        let fake = dir.join("fake.jpg");
        std::fs::write(&fake, b"not a jpeg at all").unwrap();
        let s = read(&fake).unwrap();
        assert!(header(&s).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn ac_view_4_fit_size_never_enlarges() {
        assert_eq!(fit_size(6000, 4000, (2560, 1440)), (2160, 1440));
        assert_eq!(fit_size(100, 50, (2560, 1440)), (100, 50));
        assert_eq!(fit_size(1, 100_000, (10, 10)), (1, 10));
    }
}
