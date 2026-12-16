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
use super::heic;
use super::orient::Orientation;
use super::raw;
pub use crate::cover::Rgba;

/// The full level's longest side (ADR 0011 §6: no tiles yet; every GPU and iced's atlas take it).
pub const MAX_SIDE: u32 = 8192;
/// What `image` may allocate for one decode (a 100 MP RGBA16 TIFF is 800 MB: refused, not an OOM).
pub(crate) const MAX_ALLOC: u64 = 1 << 30;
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
    /// The OS cannot decode this HEIC: what to install (AC-HC-5).
    NoDecoder(heic::Missing),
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
            Error::NoDecoder(_) => write!(f, "this system has no HEIC decoder"),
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
            Format::Jpeg
            | Format::Tiff
            | Format::Png
            | Format::WebP
            | Format::Avif
            | Format::Heic => exif::Reader::new()
                .read_from_container(&mut Cursor::new(&bytes))
                .ok(),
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

    /// Transfers this source's bytes, format, and decode-budget reservation (shrunk to the file
    /// bytes alone, round-2 review item 1) into a [`SharedSource`] so an [`super::anim::AnimDecoder`]
    /// can stream frames without re-reading disk or parking working-set reservations.
    pub fn into_shared(self) -> SharedSource {
        let mut memory = self.memory.into_inner();
        if let Some(r) = memory.as_mut() {
            r.shrink_to(self.bytes.len() as u64);
        }
        SharedSource {
            bytes: self.bytes,
            format: self.format,
            _memory: memory.map(Arc::new),
        }
    }
}

/// Shared file bytes plus their decode-budget [`Reservation`], kept alive while an animation
/// decoder streams frames (review item 15).
#[derive(Debug, Clone)]
pub struct SharedSource {
    pub bytes: Arc<Vec<u8>>,
    pub format: Format,
    _memory: Option<Arc<Reservation>>,
}

#[cfg(test)]
impl SharedSource {
    /// Bytes currently held by this source's decode-budget reservation (for unit tests).
    pub(crate) fn reserved_bytes(&self) -> usize {
        self._memory.as_ref().map_or(0, |r| r.bytes())
    }
}

fn io_error(e: std::io::Error) -> Error {
    match e.kind() {
        std::io::ErrorKind::NotFound => Error::Missing,
        std::io::ErrorKind::PermissionDenied => Error::Denied,
        _ => Error::Io(e.to_string()),
    }
}

/// How many image files this process has opened to read them (tests count the opens a photo
/// costs: re-review 6).
#[cfg(any(test, feature = "testing"))]
pub static SOURCE_OPENS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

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
    #[cfg(any(test, feature = "testing"))]
    SOURCE_OPENS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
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
        // (JXL carries its own and jxl-oxide applies it; the OS's HEIC decoders turn by `irot`)
        Format::Jxl | Format::Svg | Format::Heic => Orientation::UPRIGHT,
        _ => exif_orientation(src),
    };
    let (w, h) = match src.format {
        Format::Jxl => {
            let image = jxl(&src.bytes)?;
            (image.width(), image.height())
        }
        Format::Heic => {
            let i = heic::info(&src.bytes)
                .ok_or_else(|| Error::Damaged("unreadable HEIF container".into()))?;
            (i.width, i.height)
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
    if src.format == Format::Heic {
        // the HEIF `thmb` item through the OS decoder (small, upright, of the image's aspect)
        return heic::thumbnail(&src.bytes, heic::info(&src.bytes));
    }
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
    let mut rgba = jpeg_or_image(thumb, None).ok()?;
    if (rgba.width, rgba.height) != (tw, th) {
        return None;
    }
    // the thumbnail is in the photo's colours (the EXIF thumbnail has no profile of its own)
    super::icc::to_srgb(src, &mut rgba, None);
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
        // the decoder's RGBA, then the copy out of it and the halving
        Format::Heic => px(sw, sh) * 4 * 3,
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
    // the profile the image decoder read (PNG, WebP): its decoder is already open, no second parse
    let mut icc = None;
    let rgba = match src.format {
        Format::Svg => return svg(&src.bytes, svg_size(header, want)),
        Format::Jxl => jxl_rgba(&src.bytes)?,
        Format::Jpeg => jpeg(src, stored_want)?,
        Format::Heic => {
            let (rgba, profile) = heic_rgba(src, header, want)?;
            icc = profile;
            rgba
        }
        _ => {
            let (rgba, profile) = decode_image_icc(&src.bytes, src.format)?;
            icc = profile;
            rgba
        }
    };
    let mut rgba = halve_to(rgba, stored_want, MAX_SIDE);
    // after the halving: the screen level has a quarter of the pixels to convert
    super::icc::to_srgb(src, &mut rgba, icc);
    let (pixels, width, height) = header
        .orientation
        .apply(rgba.pixels, rgba.width, rgba.height);
    Ok(Rgba {
        width,
        height,
        pixels,
    })
}

/// A HEIC through the OS decoder (upright, so no turn follows), at least `want` where it scales,
/// and the profile its pixels still need (`level` converts after the halving).
fn heic_rgba(
    src: &Source,
    header: &Header,
    want: Option<(u32, u32)>,
) -> Result<(Rgba, Option<Vec<u8>>), Error> {
    if u64::from(header.width) * u64::from(header.height) * 4 > MAX_ALLOC {
        return Err(Error::TooLarge);
    }
    let side = want.map_or(MAX_SIDE, |(w, h)| w.max(h)).min(MAX_SIDE);
    heic::decode_icc(&src.bytes, heic::info(&src.bytes), side).map_err(|f| match f {
        heic::Failure::Missing(m) => Error::NoDecoder(m),
        heic::Failure::Damaged(e) => Error::Damaged(e),
        heic::Failure::TooLarge => Error::TooLarge,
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
        Format::Jxl | Format::Svg | Format::Raw | Format::Heic => {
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
    decode_image_icc(bytes, format).map(|(rgba, _)| rgba)
}

/// [`decode_image`] and the ICC profile its decoder found (PNG iCCP, WebP ICCP; ADR 0021).
fn decode_image_icc(bytes: &[u8], format: Format) -> Result<(Rgba, Option<Vec<u8>>), Error> {
    use image::ImageDecoder;
    let mut decoder = reader(bytes, format)?.into_decoder().map_err(image_error)?;
    // the RGBA8 copy is past `image`'s limit too (breaker 4: an 18000² RGB PNG peaked at 2.2 GB)
    let (w, h) = decoder.dimensions();
    if u64::from(w) * u64::from(h) * 4 > MAX_ALLOC {
        return Err(Error::TooLarge);
    }
    // (a damaged profile is no profile: the image still opens)
    let icc = decoder.icc_profile().ok().flatten();
    let img = image::DynamicImage::from_decoder(decoder).map_err(image_error)?;
    let rgba = img.into_rgba8();
    let rgba = Rgba {
        width: rgba.width(),
        height: rgba.height(),
        pixels: rgba.into_raw(),
    };
    Ok((rgba, icc))
}

pub(super) fn image_error(e: image::ImageError) -> Error {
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
#[path = "decode_tests.rs"]
mod tests;
