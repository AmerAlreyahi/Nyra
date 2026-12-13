// SPDX-License-Identifier: GPL-3.0-or-later
//! The decoders (ADR 0005, ADR 0011 §4, §8): read a file once, then its header, its embedded
//! preview, a screen-sized level and the full level, each as upright RGBA8 (straight alpha).
//! Blocking and CPU-heavy: call from the decode pool, never from the UI thread.
use std::cell::RefCell;
use std::fmt;
use std::io::{Cursor, Read};
use std::path::Path;
use std::sync::Arc;

use super::budget::{self, Reservation};
use super::format::Format;
use super::orient::Orientation;
use super::raw;
pub use crate::cover::Rgba;

/// The full level's longest side (ADR 0011 §6: no tiles yet; every GPU and iced's atlas take it).
pub const MAX_SIDE: u32 = 8192;
/// What `image` may allocate for one decode (a 100 MP RGBA16 TIFF is 800 MB: refused, not an OOM).
const MAX_ALLOC: u64 = 1 << 30;
/// The largest file the Viewer reads (review B1: a 4 GB PSB or `/dev/zero` named `.jpg` is refused
/// before a byte is read, not read until memory runs out).
pub const MAX_FILE_BYTES: u64 = 512 << 20;
/// An EXIF thumbnail's longest side (they are 160 px; a header claiming 18000 is a bomb, breaker 6).
pub const MAX_PREVIEW_SIDE: u32 = 1024;
/// jxl-oxide renders in f32 planes: about 30 bytes a pixel at its peak (breaker 3 measured 4.3 GB
/// for 12000²).
const JXL_BYTES_PER_PX: u64 = 32;
/// The deepest element nesting an SVG may have (breaker 1: roxmltree and usvg recurse per level;
/// 4,000 levels overflowed a decode thread's stack and aborted the app). Real drawings stay
/// under a few dozen.
pub const MAX_SVG_DEPTH: usize = 256;
/// An SVG's reported size is clamped to this (a 4e9 px viewBox is not a size anyone can show).
pub const MAX_SVG_SIDE: f32 = 65_535.0;
/// A raster embedded in an SVG as a `data:` URL decodes to at most this many bytes.
const MAX_EMBEDDED_BYTES: u64 = 64 << 20;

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
    pub bytes: Arc<Vec<u8>>,
    pub format: Format,
    exif: Option<exif::Exif>,
    /// What this decode holds of [`budget::MEMORY`] (`None`: bytes a caller brought itself).
    memory: RefCell<Option<Reservation>>,
}

impl Source {
    /// `bytes` as `format` (tests, and callers that already hold the bytes).
    pub fn new(bytes: Vec<u8>, format: Format) -> Source {
        Source::with_memory(bytes, format, None)
    }

    fn with_memory(bytes: Vec<u8>, format: Format, memory: Option<Reservation>) -> Source {
        let exif = match format {
            Format::Jpeg | Format::Tiff | Format::Png | Format::WebP | Format::Avif => {
                exif::Reader::new()
                    .read_from_container(&mut Cursor::new(&bytes))
                    .ok()
            }
            _ => None,
        };
        Source {
            bytes: Arc::new(bytes),
            format,
            exif,
            memory: RefCell::new(memory),
        }
    }

    /// Holds `bytes` more than the file's own from the decode budget before a decoder allocates
    /// them (waits while other decodes hold too much; nothing when the source has no budget).
    pub fn need(&self, bytes: u64) {
        if let Some(r) = self.memory.borrow_mut().as_mut() {
            r.grow_to(self.held_by_file().saturating_add(bytes));
        }
    }

    /// The file's bytes as the budget counts them (TIFF: twice, the EXIF reader copies it).
    fn held_by_file(&self) -> u64 {
        let n = self.bytes.len() as u64;
        match self.format {
            Format::Tiff => 2 * n,
            _ => n,
        }
    }

    /// The parsed EXIF block, when the file has one.
    pub fn exif(&self) -> Option<&exif::Exif> {
        self.exif.as_ref()
    }
}

fn io_error(e: std::io::Error) -> Error {
    match e.kind() {
        std::io::ErrorKind::NotFound => Error::Missing,
        std::io::ErrorKind::PermissionDenied => Error::Denied,
        _ => Error::Io(e.to_string()),
    }
}

/// Reads at most 4 KiB from `path` (regular files only) to detect its [`Format`] without loading
/// a 50 MB RAW file into the parent process before delegating to the helper (ADR 0017).
pub(super) fn sniff_file(path: &Path) -> Result<Format, Error> {
    let not_a_file = || Error::Io("not a regular file".into());
    let meta = std::fs::metadata(path).map_err(io_error)?;
    if !meta.is_file() {
        return Err(not_a_file());
    }
    if meta.len() > MAX_FILE_BYTES {
        return Err(Error::TooLarge);
    }
    let file = std::fs::File::open(path).map_err(io_error)?;
    let meta = file.metadata().map_err(io_error)?;
    if !meta.is_file() {
        return Err(not_a_file());
    }
    let mut prefix = Vec::with_capacity(4096);
    file.take(4096).read_to_end(&mut prefix).map_err(io_error)?;
    if prefix.is_empty() {
        return Err(Error::Empty);
    }
    Format::detect(&prefix, path)
        .filter(|f| f.supported())
        .ok_or_else(|| {
            Error::Unsupported(
                path.extension()
                    .map(|e| e.to_string_lossy().to_lowercase())
                    .unwrap_or_default(),
            )
        })
}

/// Reads `path` whole (one read; every level decodes from these bytes). Regular files only, at
/// most [`MAX_FILE_BYTES`]; the bytes are held from the decode budget while the source lives.
pub fn read(path: &Path) -> Result<Source, Error> {
    let not_a_file = || Error::Io("not a regular file".into());
    // (opening a FIFO blocks until a writer comes and a device never ends: they are refused
    // before the open, and the handle is checked again)
    // ponytail: a file swapped for a FIFO between the stat and the open still blocks the worker;
    // open with O_NONBLOCK (libc) if that race ever matters.
    let meta = std::fs::metadata(path).map_err(io_error)?;
    if !meta.is_file() {
        return Err(not_a_file());
    }
    if meta.len() > MAX_FILE_BYTES {
        return Err(Error::TooLarge);
    }
    let file = std::fs::File::open(path).map_err(io_error)?;
    let meta = file.metadata().map_err(io_error)?;
    if !meta.is_file() {
        return Err(not_a_file());
    }
    let len = meta.len().min(MAX_FILE_BYTES);
    let mut memory = budget::MEMORY.reserve(len);
    // (one allocation of the size the OS reports; `take` bounds a file that grows meanwhile)
    let mut bytes = Vec::with_capacity(len as usize + 1);
    file.take(MAX_FILE_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(io_error)?;
    if bytes.len() as u64 > MAX_FILE_BYTES {
        return Err(Error::TooLarge);
    }
    if bytes.is_empty() {
        return Err(Error::Empty);
    }
    let format = Format::detect(&bytes, path)
        .filter(|f| f.supported())
        .ok_or_else(|| {
            Error::Unsupported(
                path.extension()
                    .map(|e| e.to_string_lossy().to_lowercase())
                    .unwrap_or_default(),
            )
        })?;
    if format == Format::Tiff {
        memory.grow_to(2 * bytes.len() as u64);
    }
    Ok(Source::with_memory(bytes, format, Some(memory)))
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

/// The header of `src` (no pixel decoded; SVG parses the document; RAW reads dummy metadata).
pub fn header(src: &Source) -> Result<Header, Error> {
    if src.format == Format::Raw {
        return raw::header(src);
    }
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
            let (w, h) = (size.width(), size.height());
            // (an absurd viewBox is reported at a size that still means something)
            let z = (MAX_SVG_SIDE / w.max(h)).min(1.0);
            (
                (w * z).ceil().clamp(1.0, MAX_SVG_SIDE) as u32,
                (h * z).ceil().clamp(1.0, MAX_SVG_SIDE) as u32,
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
    reader(&src.bytes, src.format)?
        .into_dimensions()
        .map_err(image_error)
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
    // what the thumbnail says it is, checked before a pixel is decoded (breaker 6: a header
    // claiming 18000 × 12000 decoded to 864 MB)
    let (tw, th) = image::ImageReader::with_format(Cursor::new(thumb), image::ImageFormat::Jpeg)
        .into_dimensions()
        .ok()?;
    if tw == 0 || th == 0 || tw.max(th) > MAX_PREVIEW_SIDE {
        return None;
    }
    // a thumbnail of another aspect (a 4:3 thumb of a 16:9 photo, black bands) would jump
    let (sw, sh) = header.orientation.shown(tw, th);
    let (a, b) = (
        sw as f32 / sh as f32,
        header.width as f32 / header.height as f32,
    );
    if (a / b - 1.0).abs() >= 0.05 {
        return None;
    }
    let rgba = jpeg_or_image(thumb, None).ok()?;
    if (rgba.width, rgba.height) != (tw, th) {
        return None;
    }
    let (pixels, width, height) = header
        .orientation
        .apply(rgba.pixels, rgba.width, rgba.height);
    Some(Rgba {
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
/// smaller), upright. JPEG decodes DCT-scaled; RAW returns its embedded preview (when ≥ 640 px)
/// or falls back to a full develop; other formats decode whole and are halved down.
pub fn screen(src: &Source, header: &Header, room: (u32, u32)) -> Result<Rgba, Error> {
    if src.format == Format::Raw {
        return match raw::preview(src, header, room)? {
            Some(px) => Ok(px),
            None => raw::develop(src, header),
        };
    }
    let fit = fit_size(header.width, header.height, room);
    level(src, header, Some(fit))
}

/// The embedded preview of a RAW file at `room` size (`Ok(None)` when absent or < 640 px).
/// Used by neighbour preloading (AC-RAW-5: never full-develop a neighbour).
pub fn raw_preview(src: &Source, header: &Header, room: (u32, u32)) -> Result<Option<Rgba>, Error> {
    raw::preview(src, header, room)
}

/// The full level (at most `MAX_SIDE` on its long side), upright.
pub fn full(src: &Source, header: &Header) -> Result<Rgba, Error> {
    if src.format == Format::Raw {
        return raw::develop(src, header);
    }
    level(src, header, None)
}

/// The size an SVG is drawn at for `want` (`None`: the full level).
fn svg_size(header: &Header, want: Option<(u32, u32)>) -> (u32, u32) {
    want.unwrap_or_else(|| {
        // vector: the full level is drawn large enough for a 4× zoom of a typical icon
        let long = header.width.max(header.height).max(1) as f64;
        let z = (4096.0 / long).max(1.0).min(MAX_SIDE as f64 / long);
        (
            (header.width as f64 * z).round() as u32,
            (header.height as f64 * z).round() as u32,
        )
    })
}

/// The stored (not turned) size the decoders see for a shown `want`.
fn stored(header: &Header, want: (u32, u32)) -> (u32, u32) {
    match header.orientation.swaps() {
        true => (want.1, want.0),
        false => want,
    }
}

/// What decoding `src` to `want` holds at its peak, from the header alone (the decode budget's
/// estimate: the decoder's buffer, the RGBA copy, the halving and the turn).
pub fn cost(src: &Source, header: &Header, want: Option<(u32, u32)>) -> u64 {
    let px = |w: u32, h: u32| u64::from(w) * u64::from(h);
    let (sw, sh) = stored(header, (header.width, header.height));
    match src.format {
        Format::Svg => {
            let (w, h) = svg_size(header, want);
            px(w.min(MAX_SIDE), h.min(MAX_SIDE)) * 4 * 2
        }
        Format::Jxl => px(sw, sh) * JXL_BYTES_PER_PX,
        Format::Raw => raw::develop_cost(sw, sh),
        #[cfg(feature = "turbo")]
        Format::Jpeg => {
            let n = dct_eighths(sw, sh, want.map(|w| stored(header, w))) as u64;
            px(sw, sh) * n * n / 64 * 4 * 2 + px(sw, sh) / 16
        }
        _ => image_cost(src).unwrap_or(px(sw, sh) * 9),
    }
}

/// `image`'s decode of `src`: its own buffer in the file's pixel type, the RGBA8 copy, a halving.
fn image_cost(src: &Source) -> Option<u64> {
    use image::ImageDecoder;
    let d = reader(&src.bytes, src.format).ok()?.into_decoder().ok()?;
    let (w, h) = d.dimensions();
    let bpp = u64::from(d.color_type().bytes_per_pixel());
    Some(u64::from(w) * u64::from(h) * (bpp + 4 + 1))
}

/// The full level's long side for `header` (what [`full`] returns; the Viewer skips a full
/// decode that would give no more pixels than the screen level it has).
pub fn full_long_side(header: &Header) -> u32 {
    let long = header.width.max(header.height);
    match header.format {
        #[cfg(feature = "turbo")]
        Format::Jpeg => {
            let n = dct_eighths(header.width, header.height, None) as u32;
            (long as u64 * u64::from(n)).div_ceil(8) as u32
        }
        Format::Svg => {
            let (w, h) = svg_size(header, None);
            w.max(h).min(MAX_SIDE)
        }
        _ => long.min(MAX_SIDE),
    }
}

/// Decodes `src` to at least `want` (shown px; `None`: as large as allowed), upright.
fn level(src: &Source, header: &Header, want: Option<(u32, u32)>) -> Result<Rgba, Error> {
    // the decoders see the stored (not turned) image
    let stored_want = want.map(|w| stored(header, w));
    src.need(cost(src, header, want));
    let rgba = match src.format {
        Format::Svg => return svg(&src.bytes, svg_size(header, want)),
        Format::Jxl => jxl_rgba(&src.bytes)?,
        Format::Jpeg => jpeg(src, stored_want)?,
        _ => decode_image(&src.bytes, src.format)?,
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

/// Halves `rgba` (2 × 2 box) while both sides stay ≥ `min` (`None`: no such step) or while the
/// halved long side still reaches `max_side`; a long side still above `max_side` is then
/// resampled to exactly `max_side` (never halved below it: breaker 4's 20000 px gave 5000).
pub fn halve_to(mut rgba: Rgba, min: Option<(u32, u32)>, max_side: u32) -> Rgba {
    let max_side = max_side.max(1);
    loop {
        let (w, h) = (rgba.width, rgba.height);
        let roomy = min.is_some_and(|(mw, mh)| w / 2 >= mw.max(1) && h / 2 >= mh.max(1));
        let huge = w.max(h) / 2 >= max_side;
        if !(roomy || huge) {
            break;
        }
        rgba = halve(&rgba);
    }
    if rgba.width.max(rgba.height) > max_side {
        let (w, h) = fit_size(rgba.width, rgba.height, (max_side, max_side));
        rgba = shrink(&rgba, w, h);
    }
    rgba
}

/// For each of `n_out` cells, the first of `n_in` source pixels it covers and their weights (the
/// overlap, summing to 1): an area average.
fn area_weights(n_in: u32, n_out: u32) -> Vec<(usize, Vec<f32>)> {
    let scale = f64::from(n_in) / f64::from(n_out);
    (0..n_out)
        .map(|o| {
            let (a, b) = (f64::from(o) * scale, (f64::from(o) + 1.0) * scale);
            let first = a.floor() as usize;
            let last = (b.ceil() as usize).min(n_in as usize);
            let weights = (first..last)
                .map(|i| ((b.min(i as f64 + 1.0) - a.max(i as f64)) / scale) as f32)
                .collect();
            (first, weights)
        })
        .collect()
}

/// `src` area-averaged down to `w × h`, one output row at a time (two rows of f32 beside the
/// output: `image`'s resize held an f32 copy of the whole picture, 2 GB for a 16000² PNG).
fn shrink(src: &Rgba, w: u32, h: u32) -> Rgba {
    let (sw, ow) = (src.width as usize, w as usize);
    let across = area_weights(src.width, w);
    let down = area_weights(src.height, h);
    let mut out = Vec::with_capacity(ow * h as usize * 4);
    let mut row = vec![0f32; ow * 4];
    let mut acc = vec![0f32; ow * 4];
    for (y0, wy) in &down {
        acc.fill(0.0);
        for (k, &weight_y) in wy.iter().enumerate() {
            let line = &src.pixels[(y0 + k) * sw * 4..][..sw * 4];
            for (x, (x0, wx)) in across.iter().enumerate() {
                let mut px = [0f32; 4];
                for (j, &weight_x) in wx.iter().enumerate() {
                    let p = &line[(x0 + j) * 4..][..4];
                    for c in 0..4 {
                        px[c] += f32::from(p[c]) * weight_x;
                    }
                }
                row[x * 4..][..4].copy_from_slice(&px);
            }
            for (a, r) in acc.iter_mut().zip(&row) {
                *a += r * weight_y;
            }
        }
        out.extend(acc.iter().map(|v| v.round().clamp(0.0, 255.0) as u8));
    }
    Rgba {
        width: w,
        height: h,
        pixels: out,
    }
}

/// One 2 × 2 box step (an odd last row / column is dropped; a side of 1 stays 1).
fn halve(src: &Rgba) -> Rgba {
    let (sw, sh) = (src.width as usize, src.height as usize);
    let (w, h) = ((sw / 2).max(1), (sh / 2).max(1));
    let stride = sw * 4;
    // (the second column / row of each 2 × 2 box: the same one on a side of 1)
    let dx = if sw >= 2 { 4 } else { 0 };
    let dy = if sh >= 2 { stride } else { 0 };
    let mut out = Vec::with_capacity(w * h * 4);
    for y in 0..h {
        let r0 = &src.pixels[2 * y * stride..][..stride];
        let r1 = &src.pixels[2 * y * stride + dy..][..stride];
        for x in 0..w {
            let a = 8 * x;
            for c in 0..4 {
                let s = u16::from(r0[a + c])
                    + u16::from(r0[a + dx + c])
                    + u16::from(r1[a + c])
                    + u16::from(r1[a + dx + c]);
                out.push(((s + 2) / 4) as u8);
            }
        }
    }
    Rgba {
        width: w as u32,
        height: h as u32,
        pixels: out,
    }
}

/// A small JPEG (the EXIF thumbnail) through libjpeg-turbo, else `image`.
pub(super) fn jpeg_or_image(bytes: &[u8], want: Option<(u32, u32)>) -> Result<Rgba, Error> {
    #[cfg(feature = "turbo")]
    if let Ok(rgba) = turbo(bytes, want) {
        return Ok(rgba);
    }
    let _ = want;
    decode_image(bytes, Format::Jpeg)
}

/// A JPEG through libjpeg-turbo, DCT-scaled to the smallest of 1/8 … 8/8 that still covers
/// `want` (stored px; `None`: full, within `MAX_SIDE`), RGBA straight out of the decoder. What
/// turbo cannot decode (CMYK, an odd marker) falls back to `image` (zune-jpeg, whole: the level
/// halves it after), with its decode held from the budget first.
fn jpeg(src: &Source, want: Option<(u32, u32)>) -> Result<Rgba, Error> {
    #[cfg(feature = "turbo")]
    match turbo(&src.bytes, want) {
        Ok(rgba) => return Ok(rgba),
        Err(Error::TooLarge) => return Err(Error::TooLarge),
        Err(_) => {}
    }
    let _ = want;
    if let Some(bytes) = image_cost(src) {
        src.need(bytes);
    }
    decode_image(&src.bytes, Format::Jpeg)
}

/// Progressive scans libjpeg-turbo decodes before it gives up (review should-fix 3: thousands of
/// tiny scans are a known CPU denial of service; cameras write ≤ 12).
#[cfg(feature = "turbo")]
const JPEG_SCAN_LIMIT: u32 = 500;

/// libjpeg's warnings (TurboJPEG 3 reports them as errors, with every row it could decode in the
/// buffer: the rest is grey). A truncated photo is shown as far as it goes, DCT-scaled, instead of
/// falling back to a whole-image decode (breaker 5: 1144 ms and 696 MB for a truncated 100 MP).
// ponytail: matched by libjpeg's message (turbojpeg 1.5 does not expose tj3GetErrorCode); use the
// error code once the crate does.
#[cfg(feature = "turbo")]
fn is_warning(e: &turbojpeg::Error) -> bool {
    match e {
        turbojpeg::Error::TurboJpegError(m) => {
            m.starts_with("Premature end of JPEG file")
                || m.starts_with("Corrupt JPEG data")
                || m.starts_with("Invalid SOS parameters for sequential JPEG")
        }
        _ => false,
    }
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
    d.set_scan_limit(JPEG_SCAN_LIMIT).map_err(damaged)?;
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
    let decoded = d.decompress(
        bytes,
        turbojpeg::Image {
            pixels: pixels.as_mut_slice(),
            width: s.width,
            pitch: s.width * 4,
            height: s.height,
            format: turbojpeg::PixelFormat::RGBA,
        },
    );
    match decoded {
        Ok(()) => {}
        Err(e) if is_warning(&e) => {}
        Err(e) => return Err(damaged(e)),
    }
    Ok(Rgba {
        width: s.width as u32,
        height: s.height as u32,
        pixels,
    })
}

/// `image`'s reader for `bytes` as `format` with the allocation limit.
pub(super) fn reader(
    bytes: &[u8],
    format: Format,
) -> Result<image::ImageReader<Cursor<&[u8]>>, Error> {
    let image_format = match format {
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
        Format::Jxl | Format::Svg | Format::Raw => {
            return Err(Error::Unsupported(format.extensions()[0].into()));
        }
    };
    let mut r = image::ImageReader::with_format(Cursor::new(bytes), image_format);
    let mut limits = image::Limits::default();
    limits.max_alloc = Some(MAX_ALLOC);
    r.limits(limits);
    Ok(r)
}

/// A whole image through `image` (GIF: its first frame), as RGBA8 (an RGBA8 file is not copied).
fn decode_image(bytes: &[u8], format: Format) -> Result<Rgba, Error> {
    use image::ImageDecoder;
    let decoder = reader(bytes, format)?.into_decoder().map_err(image_error)?;
    // the RGBA8 copy is past `image`'s limit too (breaker 4: an 18000² RGB PNG peaked at 2.2 GB)
    let (w, h) = decoder.dimensions();
    if u64::from(w) * u64::from(h) * 4 > MAX_ALLOC {
        return Err(Error::TooLarge);
    }
    let img = image::DynamicImage::from_decoder(decoder).map_err(image_error)?;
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

/// A JPEG XL this large would hold more than the whole decode budget while jxl-oxide renders it
/// (about 50 MP).
fn jxl_too_large(w: u32, h: u32) -> bool {
    u64::from(w) * u64::from(h) * JXL_BYTES_PER_PX > budget::DECODE_BUDGET as u64
}

/// A JPEG XL's first frame, upright (jxl-oxide applies its orientation), as RGBA8.
fn jxl_rgba(bytes: &[u8]) -> Result<Rgba, Error> {
    let image = jxl(bytes)?;
    let (w, h) = (image.width(), image.height());
    // (f32 planes: a 12000² bomb is refused here in a millisecond, not rendered for 31 s)
    if jxl_too_large(w, h) {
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
            .as_chunks::<3>()
            .0
            .iter()
            .flat_map(|p| [p[0], p[1], p[2], 255])
            .collect(),
        2 => buf
            .as_chunks::<2>()
            .0
            .iter()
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

/// What [`svg_scan`] learnt of an SVG's markup.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct SvgScan {
    /// The deepest element nesting.
    depth: usize,
    /// It has a `<text>` element (any namespace prefix: `<svg:text>` too).
    text: bool,
}

/// One pass over an SVG's markup before the XML parser sees it (breaker 1): the nesting depth
/// (refused past [`MAX_SVG_DEPTH`], early) and whether it has text. Comments, CDATA, processing
/// instructions and quoted attribute values are skipped. Entities whose values hold markup are
/// refused (they would nest elements the scan cannot see).
fn svg_scan(b: &[u8]) -> Result<SvgScan, Error> {
    let find = |from: usize, pat: &[u8]| {
        b.get(from..)
            .and_then(|rest| rest.windows(pat.len()).position(|w| w == pat))
            .map(|p| from + p)
    };
    let too_deep = || Error::TooLarge;
    let (mut depth, mut scan) = (
        0usize,
        SvgScan {
            depth: 0,
            text: false,
        },
    );
    let mut i = 0;
    while let Some(p) = b.get(i..).and_then(|r| r.iter().position(|&c| c == b'<')) {
        let at = i + p;
        let rest = &b[at..];
        i = if rest.starts_with(b"<!--") {
            find(at + 4, b"-->").map_or(b.len(), |e| e + 3)
        } else if rest.starts_with(b"<![CDATA[") {
            find(at + 9, b"]]>").map_or(b.len(), |e| e + 3)
        } else if rest.starts_with(b"<?") {
            find(at + 2, b"?>").map_or(b.len(), |e| e + 2)
        } else if rest.starts_with(b"<!") {
            // <!DOCTYPE …>, with an internal subset in [ … ]
            let end = doctype_end(b, at);
            let decl = &b[at..end];
            if quoted(decl).any(|q| q.contains(&b'<') || has_lt_reference(q)) {
                return Err(Error::Damaged("entities with markup in an SVG".into()));
            }
            end
        } else if rest.starts_with(b"</") {
            depth = depth.saturating_sub(1);
            find(at, b">").map_or(b.len(), |e| e + 1)
        } else {
            // an open tag: its name, then its end (outside quotes)
            let name_end = rest[1..]
                .iter()
                .position(|c| c.is_ascii_whitespace() || *c == b'/' || *c == b'>')
                .map_or(rest.len(), |n| n + 1);
            let name = &rest[1..name_end];
            let local = name.rsplit(|&c| c == b':').next().unwrap_or(name);
            scan.text |= local == b"text";
            let end = tag_end(b, at + name_end);
            if end == 0 || b[end - 1] != b'/' {
                depth += 1;
                scan.depth = scan.depth.max(depth);
                if depth > MAX_SVG_DEPTH {
                    return Err(too_deep());
                }
            }
            end + 1
        };
    }
    Ok(scan)
}

/// The index of the `>` that ends the tag whose attributes start at `from` (quotes skipped;
/// the input's length when it never ends).
fn tag_end(b: &[u8], from: usize) -> usize {
    let mut quote = None;
    for (k, &c) in b.iter().enumerate().skip(from) {
        match (quote, c) {
            (None, b'"' | b'\'') => quote = Some(c),
            (Some(q), _) if c == q => quote = None,
            (None, b'>') => return k,
            _ => {}
        }
    }
    b.len()
}

/// The end (one past `>`) of the `<!…>` declaration at `at`, its `[ … ]` subset included.
fn doctype_end(b: &[u8], at: usize) -> usize {
    let mut quote = None;
    let mut subset = 0usize;
    for (k, &c) in b.iter().enumerate().skip(at + 2) {
        match (quote, c) {
            (None, b'"' | b'\'') => quote = Some(c),
            (Some(q), _) if c == q => quote = None,
            (None, b'[') => subset += 1,
            (None, b']') => subset = subset.saturating_sub(1),
            (None, b'>') if subset == 0 => return k + 1,
            _ => {}
        }
    }
    b.len()
}

/// The quoted strings of a declaration.
fn quoted(decl: &[u8]) -> impl Iterator<Item = &[u8]> {
    let mut rest = decl;
    std::iter::from_fn(move || {
        let open = rest.iter().position(|c| *c == b'"' || *c == b'\'')?;
        let q = rest[open];
        let body = &rest[open + 1..];
        let close = body.iter().position(|c| *c == q).unwrap_or(body.len());
        let s = &body[..close];
        rest = body.get(close + 1..).unwrap_or(&[]);
        Some(s)
    })
}

/// `&#60;` / `&#x3c;` (a `<` once the entity is expanded).
fn has_lt_reference(s: &[u8]) -> bool {
    let lower = s.to_ascii_lowercase();
    lower.windows(5).any(|w| w == b"&#60;") || lower.windows(6).any(|w| w == b"&#x3c;")
}

/// `data:` URL images in an SVG: rasters of a size the decoders allow; nothing from the disk
/// (breaker 2: usvg's default reads any `href` path, `/dev/zero` included).
// ponytail: an SVG embedded in an SVG is not drawn (it would need its own depth scan); draw it
// through `svg_scan` + `Tree::from_str` if real files need it.
fn image_resolver() -> resvg::usvg::ImageHrefResolver<'static> {
    use resvg::usvg::ImageKind;
    resvg::usvg::ImageHrefResolver {
        resolve_data: Box::new(|_mime, data, _| {
            let format = image::guess_format(&data).ok()?;
            let kind: fn(_) -> ImageKind = match format {
                image::ImageFormat::Png => ImageKind::PNG,
                image::ImageFormat::Jpeg => ImageKind::JPEG,
                image::ImageFormat::Gif => ImageKind::GIF,
                image::ImageFormat::WebP => ImageKind::WEBP,
                _ => return None,
            };
            let (w, h) = image::ImageReader::with_format(Cursor::new(data.as_slice()), format)
                .into_dimensions()
                .ok()?;
            (u64::from(w) * u64::from(h) * 4 <= MAX_EMBEDDED_BYTES).then(|| kind(data))
        }),
        resolve_string: Box::new(|_, _| None),
    }
}

/// The SVG document (system fonts are loaded once, and only when the file has text). Gzip
/// (`.svgz` named `.svg`) is refused: usvg would inflate it without a limit (review B2).
fn svg_tree(bytes: &[u8]) -> Result<resvg::usvg::Tree, Error> {
    use std::sync::{Arc, OnceLock};
    static FONTS: OnceLock<Arc<resvg::usvg::fontdb::Database>> = OnceLock::new();
    if bytes.starts_with(&[0x1f, 0x8b]) {
        return Err(Error::Unsupported("svgz".into()));
    }
    let scan = svg_scan(bytes)?;
    let mut options = resvg::usvg::Options {
        image_href_resolver: image_resolver(),
        ..resvg::usvg::Options::default()
    };
    if scan.text {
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
    for p in pixels.as_chunks_mut::<4>().0 {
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
    rgba.pixels.as_chunks::<4>().0.iter().any(|p| p[3] != 255)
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

    // ---- review and breaker findings (docs/reviews/2026-12-06-image-viewer.md) ----

    fn temp(tag: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "lucidra-decode-{tag}-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// Runs `f` on a thread with the default 2 MiB stack (what the pool had when the breaker
    /// crashed it) and waits at most 20 s.
    fn on_small_stack<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> T {
        let (to, from) = std::sync::mpsc::channel();
        std::thread::Builder::new()
            .stack_size(2 << 20)
            .spawn(move || to.send(f()).unwrap())
            .unwrap();
        from.recv_timeout(std::time::Duration::from_secs(20))
            .expect("finished in time")
    }

    #[cfg(unix)]
    #[test]
    fn b1_fifo_is_refused_without_blocking() {
        let dir = temp("fifo");
        let fifo = dir.join("pipe.jpg");
        if !std::process::Command::new("mkfifo")
            .arg(&fifo)
            .status()
            .is_ok_and(|s| s.success())
        {
            eprintln!("SKIP: no mkfifo here");
            return;
        }
        let p = fifo.clone();
        let r = on_small_stack(move || read(&p).err());
        assert_eq!(r, Some(Error::Io("not a regular file".into())));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    #[test]
    fn b1_a_device_is_refused_unread() {
        let r = on_small_stack(|| read(Path::new("/dev/zero")).err());
        assert_eq!(r, Some(Error::Io("not a regular file".into())));
    }

    #[test]
    fn b1_a_file_over_the_cap_is_refused_before_it_is_read() {
        let dir = temp("huge");
        let big = dir.join("huge.jpg");
        // (sparse: no disk is used)
        std::fs::File::create(&big)
            .unwrap()
            .set_len(MAX_FILE_BYTES + 1)
            .unwrap();
        let started = std::time::Instant::now();
        assert_eq!(read(&big).err(), Some(Error::TooLarge));
        assert!(started.elapsed().as_millis() < 500, "not read");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn b2_a_gzip_svg_is_refused_not_inflated() {
        // gzip's magic and a deflate stream: usvg would inflate it with no limit
        let gz = vec![
            0x1f, 0x8b, 8, 0, 0, 0, 0, 0, 0, 3, 0x4b, 0x4c, 0x04, 0, 0, 0, 0, 0,
        ];
        let s = Source::new(gz, Format::Svg);
        assert_eq!(header(&s).err(), Some(Error::Unsupported("svgz".into())));
    }

    #[test]
    fn b2_an_svg_image_reads_no_file_from_the_disk() {
        let dir = temp("href");
        let red = dir.join("red.png");
        let png = testing::encode(&[255, 0, 0, 255].repeat(16), 4, 4, F::Png);
        std::fs::write(&red, &png).unwrap();
        let options = resvg::usvg::Options::default();
        let href = red.to_string_lossy();
        // usvg's own resolver reads the path (and `/dev/zero` until memory runs out)
        let default = resvg::usvg::ImageHrefResolver::default();
        assert!((default.resolve_string)(&href, &options).is_some());
        let ours = image_resolver();
        assert!((ours.resolve_string)(&href, &options).is_none());
        // a raster in a data: URL still draws; one decoding past the cap does not
        let data = std::sync::Arc::new(png);
        assert!((ours.resolve_data)("image/png", data, &options).is_some());
        let bomb = std::sync::Arc::new(claim(
            testing::encode(&halves(16, 16, false), 16, 16, F::Jpeg),
            8_000,
            8_000,
        ));
        assert!((ours.resolve_data)("image/jpeg", bomb, &options).is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn nested(depth: usize) -> Vec<u8> {
        let mut svg =
            String::from(r#"<svg xmlns="http://www.w3.org/2000/svg" width="8" height="8">"#);
        svg.push_str(&"<g>".repeat(depth));
        svg.push_str(r#"<rect width="8" height="8" fill="red"/>"#);
        svg.push_str(&"</g>".repeat(depth));
        svg.push_str("</svg>");
        svg.into_bytes()
    }

    #[test]
    fn breaker1_a_deep_svg_is_an_error_not_a_stack_overflow() {
        for depth in [4_000, 30_000] {
            let r = on_small_stack(move || header(&src(nested(depth))).err());
            assert_eq!(r, Some(Error::TooLarge), "depth {depth}");
        }
        // the deepest allowed still draws on a 2 MiB stack
        let ok = on_small_stack(|| {
            let s = src(nested(MAX_SVG_DEPTH - 2));
            let head = header(&s)?;
            screen(&s, &head, (8, 8))
        });
        assert!(ok.is_ok(), "{ok:?}");
    }

    #[test]
    fn breaker1_the_scan_sees_through_comments_cdata_and_quotes() {
        let svg = br#"<?xml version="1.0"?><!-- <g><g> --><svg a="x>y" b='<'><![CDATA[<g>]]><g/><g></g></svg>"#;
        assert_eq!(
            svg_scan(svg).unwrap(),
            SvgScan {
                depth: 2,
                text: false
            }
        );
        let entity = br#"<!DOCTYPE svg [<!ENTITY e "<g>&e;</g>">]><svg>&e;</svg>"#;
        assert!(svg_scan(entity).is_err(), "entities with markup");
        let plain = br#"<!DOCTYPE svg [<!ENTITY ns "http://www.w3.org/2000/svg">]><svg/>"#;
        assert!(svg_scan(plain).is_ok(), "Illustrator's namespace entities");
    }

    #[test]
    fn nit_svg_text_with_a_namespace_prefix_is_seen() {
        let svg =
            br#"<svg:svg xmlns:svg="http://www.w3.org/2000/svg"><svg:text>hi</svg:text></svg:svg>"#;
        assert!(svg_scan(svg).unwrap().text);
        assert!(!svg_scan(b"<svg><textPath/></svg>").unwrap().text);
    }

    #[test]
    fn breaker9_an_absurd_svg_size_is_clamped() {
        let svg =
            br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 4000000000 2000000000"/>"#;
        let head = header(&src(svg.to_vec())).unwrap();
        assert_eq!((head.width, head.height), (65_535, 32_768));
    }

    #[test]
    fn breaker4_an_image_whose_rgba_copy_passes_the_limit_is_refused() {
        // a 1 × 1 PNG whose header claims 18000 × 18000: refused from the header, at once
        let png = testing::encode(&[1, 2, 3, 255], 1, 1, F::Png);
        let mut big = png.clone();
        // IHDR's width and height (big-endian) right after the signature and the chunk head
        big[16..20].copy_from_slice(&18_000u32.to_be_bytes());
        big[20..24].copy_from_slice(&18_000u32.to_be_bytes());
        // (the chunk's CRC-32 over its type and data)
        let crc = big[12..29].iter().fold(!0u32, |mut c, &byte| {
            c ^= u32::from(byte);
            for _ in 0..8 {
                c = if c & 1 == 1 {
                    (c >> 1) ^ 0xedb8_8320
                } else {
                    c >> 1
                };
            }
            c
        });
        big[29..33].copy_from_slice(&(!crc).to_be_bytes());
        let started = std::time::Instant::now();
        assert_eq!(decode_image(&big, Format::Png).err(), Some(Error::TooLarge));
        assert!(started.elapsed().as_millis() < 100);
        assert!(decode_image(&png, Format::Png).is_ok());
    }

    #[test]
    fn s2_a_jpeg_xl_bomb_is_refused_by_its_header() {
        // f32 planes: 12000² would hold ~4.6 GB; 24 MP (a camera) still decodes
        assert!(jxl_too_large(12_000, 12_000));
        assert!(!jxl_too_large(6_000, 4_000));
    }

    #[test]
    fn breaker4_halving_never_goes_below_max_side() {
        // 200 → 100 (still ≥ 80) → resampled to 80, not halved to 50
        let img = Rgba {
            width: 200,
            height: 100,
            pixels: halves(200, 100, false),
        };
        let out = halve_to(img, None, 80);
        assert_eq!((out.width, out.height), (80, 40));
        assert!(near(mean(&out.pixels, 80, (2, 2, 30, 30)), LEFT, 2));
        // a side of 1 halves too (1 × 65535 gave a 1 × 65535 level)
        let tall = Rgba {
            width: 1,
            height: 300,
            pixels: [9, 9, 9, 255].repeat(300),
        };
        let out = halve_to(tall, None, 80);
        assert_eq!((out.width, out.height), (1, 80));
        assert!(
            out.pixels
                .as_chunks::<4>()
                .0
                .iter()
                .all(|p| *p == [9, 9, 9, 255])
        );
    }

    #[test]
    fn breaker4_the_full_level_size_is_known_from_the_header() {
        let h = |format, width, height| Header {
            format,
            width,
            height,
            orientation: Orientation::UPRIGHT,
            file_bytes: 1,
        };
        assert_eq!(full_long_side(&h(Format::Png, 20_000, 10_000)), MAX_SIDE);
        assert_eq!(full_long_side(&h(Format::Png, 640, 480)), 640);
        #[cfg(feature = "turbo")]
        assert_eq!(full_long_side(&h(Format::Jpeg, 12_000, 8_000)), 7_500);
    }

    #[cfg(feature = "turbo")]
    #[test]
    fn breaker5_a_truncated_jpeg_is_decoded_dct_scaled() {
        let (w, h) = (640, 480);
        let whole = testing::encode(&halves(w, h, false), w, h, F::Jpeg);
        let cut = &whole[..whole.len() * 2 / 3];
        let px = turbo(cut, Some((100, 75))).expect("a warning, not a failure");
        assert_eq!((px.width, px.height), (160, 120), "1/4 scale");
        // the rows it had are the picture
        assert!(near(mean(&px.pixels, 160, (4, 4, 30, 20)), LEFT, 12));
    }

    /// `jpeg` with its SOF0 size patched to `w × h` (what a crafted file claims).
    fn claim(mut jpeg: Vec<u8>, w: u16, h: u16) -> Vec<u8> {
        let at = jpeg
            .windows(2)
            .position(|m| m == [0xff, 0xc0])
            .expect("baseline SOF0");
        jpeg[at + 5..at + 7].copy_from_slice(&h.to_be_bytes());
        jpeg[at + 7..at + 9].copy_from_slice(&w.to_be_bytes());
        jpeg
    }

    #[test]
    fn breaker6_an_exif_thumbnail_claiming_a_huge_size_is_not_decoded() {
        let main = testing::encode(&quarters(64, 48), 64, 48, F::Jpeg);
        let thumb = testing::encode(&quarters(16, 12), 16, 12, F::Jpeg);
        for (w, h) in [(18_000, 13_500), (16, 9)] {
            let jpeg = testing::jpeg_with_exif(
                &main,
                &[],
                &[],
                &[],
                None,
                Some(&claim(thumb.clone(), w, h)),
            );
            let s = src(jpeg);
            let head = header(&s).unwrap();
            let started = std::time::Instant::now();
            assert!(preview(&s, &head).is_none(), "{w} × {h}");
            assert!(
                started.elapsed().as_millis() < 100,
                "refused before decoding"
            );
        }
    }
}
