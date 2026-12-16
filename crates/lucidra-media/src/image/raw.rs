// SPDX-License-Identifier: GPL-3.0-or-later
//! Camera RAW decoding via `rawler` (ADR 0005, docs/specs/raw-photos.md): embedded JPEG preview
//! first (AC-RAW-1), full develop on demand when zoomed past the preview (AC-RAW-2) or when no
//! usable preview exists (AC-RAW-3), EXIF metadata for the info panel (AC-RAW-6), bounded memory
//! through the Viewer's shared budget (AC-RAW-4).
//!
//! Nothing in this module runs until a [`Format::Raw`] file is opened (AC-RAW-7: `rawler`'s
//! camera table is `lazy_static!` inside `rawler::get_decoder`).
use std::io::Cursor;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::{Arc, Once};

use rawler::decoders::{Decoder, RawDecodeParams, RawMetadata, WellKnownIFD};
use rawler::formats::tiff::Rational;
use rawler::imgop::develop::{Intermediate, ProcessingStep, RawDevelop};
use rawler::imgop::sensor::bayer::superpixel::Superpixel3Channel;
use rawler::imgop::sensor::{Demosaic, SensorType};
use rawler::imgop::{Point, Rect};
use rawler::pixarray::PixF32;
use rawler::rawimage::{RawImage, RawImageData, RawPhotometricInterpretation};
use rawler::rawsource::RawSource;
use rawler::tags::{DngTag, TiffCommonTag};

use super::budget;
use super::decode::{self, Error, Header, MAX_SIDE, Rgba, Source};
use super::format::Format;
use super::meta::{self, Meta};
use super::orient::Orientation;
use super::pool::Pool;

/// Shortest acceptable embedded preview long side (AC-RAW-3: a preview smaller than 640 px is
/// treated as absent and triggers direct full develop for the current image).
pub const MIN_PREVIEW_SIDE: u32 = 640;

/// Peak bytes per sensor pixel during full PPG demosaic (`rawler` full develop: u16 raw + f32 RGB
/// demosaic + RGBA8 output). At 36 B/px, a 24 MP develop reserves 864 MB so `budget::MEMORY`
/// (1.5 GiB) serialises concurrent 24 MP+ develops (review blocker 1).
const DEVELOP_BYTES_PER_PX: u64 = 36;

/// Peak bytes per sensor pixel during half-size 2×2 Bayer superpixel develop (u16 raw 2 B/px +
/// quarter-pixel RGB f32 3 B/px + WB/calibrate/sRGB ~7 B/px ≈ 12 B/px). Allows 45–100 MP cameras
/// (Canon R5, Nikon Z8/Z9, Sony A7R IV/V, Fuji GFX) inside `budget::DECODE_BUDGET` while refusing
/// 144 MP+ dimension bombs (re-review HIGH).
const HALF_DEVELOP_BYTES_PER_PX: u64 = 12;

/// Largest embedded preview decoded (512 MiB at 8 B/px ≈ 64 MP; refuses preview bombs before
/// decoding, review blocker 3).
const MAX_PREVIEW_BYTES: u64 = 512 << 20;

/// Caps `rawler`'s global rayon pool lazily on the first full RAW develop so a 20-core machine
/// does not spawn 20 persistent rayon threads alongside the decode pool.
static RAYON_INIT: Once = Once::new();

fn cap_rayon_pool() {
    RAYON_INIT.call_once(|| {
        let threads = Pool::threads_for_this_machine().min(4);
        let _ = rayon::ThreadPoolBuilder::new()
            .num_threads(threads)
            .thread_name(|i| format!("lucidra-raw-{i}"))
            .build_global();
    });
}

/// Zero-copy [`RawSource`] over `src`'s already-read bytes.
fn raw_source(src: &Source) -> RawSource {
    RawSource::new_from_shared_vec(Arc::clone(&src.bytes))
}

// ponytail: opening a RAW calls `open_decoder` up to three times (`header`, `meta`, `preview`),
// re-parsing the container header each time; cache the parsed decoder on `Source` if profiling
// ever shows container parsing is measurable.
fn open_decoder(src: &Source) -> Result<(RawSource, Box<dyn Decoder>), Error> {
    let raw_src = raw_source(src);
    let dec = rawler::get_decoder(&raw_src).map_err(|e| Error::Damaged(e.to_string()))?;
    Ok((raw_src, dec))
}

fn map_orientation(o: rawler::Orientation) -> Orientation {
    match o {
        rawler::Orientation::Normal | rawler::Orientation::Unknown => Orientation::UPRIGHT,
        rawler::Orientation::HorizontalFlip => Orientation::new(2),
        rawler::Orientation::Rotate180 => Orientation::new(3),
        rawler::Orientation::VerticalFlip => Orientation::new(4),
        rawler::Orientation::Transpose => Orientation::new(5),
        rawler::Orientation::Rotate90 => Orientation::new(6),
        rawler::Orientation::Transverse => Orientation::new(7),
        rawler::Orientation::Rotate270 => Orientation::new(8),
    }
}

/// Runs a `rawler` operation inside `catch_unwind`, mapping any panic on corrupt input to
/// `Error::Damaged` so the viewer shows the friendly "damaged" card instead of `Error::Crashed`
/// (break LOW 8, `brk_03`).
fn catch_rawler<T>(f: impl FnOnce() -> Result<T, Error>) -> Result<T, Error> {
    match catch_unwind(AssertUnwindSafe(f)) {
        Ok(res) => res,
        Err(_) => Err(Error::Damaged("corrupt RAW data".into())),
    }
}

/// Full PPG demosaic peak memory estimate for `sw × sh`.
fn full_develop_cost(sw: u32, sh: u32) -> u64 {
    u64::from(sw)
        .saturating_mul(u64::from(sh))
        .saturating_mul(DEVELOP_BYTES_PER_PX)
}

/// Half-size 2×2 Bayer superpixel peak memory estimate for `sw × sh`.
fn half_develop_cost(sw: u32, sh: u32) -> u64 {
    u64::from(sw)
        .saturating_mul(u64::from(sh))
        .saturating_mul(HALF_DEVELOP_BYTES_PER_PX)
}

/// True when `sw × sh` should use half-size 2×2 Bayer superpixel develop: either wider than
/// [`MAX_SIDE`] (would be halved anyway) or full PPG demosaic would exceed `budget::DECODE_BUDGET`
/// (e.g. 45 MP Canon R5 / Nikon Z8, 61 MP Sony A7R V; re-review HIGH).
pub(super) fn use_half_develop(sw: u32, sh: u32) -> bool {
    sw.max(sh) > MAX_SIDE || full_develop_cost(sw, sh) > budget::DECODE_BUDGET as u64
}

/// Estimated peak memory for developing a stored `sw × sh` sensor.
pub(super) fn develop_cost(sw: u32, sh: u32) -> u64 {
    if use_half_develop(sw, sh) {
        half_develop_cost(sw, sh)
    } else {
        full_develop_cost(sw, sh)
    }
}

/// True when even half-size develop of `sw × sh` would exceed the shared decode budget (> ~128 MP).
pub(super) fn too_large(sw: u32, sh: u32) -> bool {
    half_develop_cost(sw, sh) > budget::DECODE_BUDGET as u64
}

/// Declared uncropped `(width, height)` of the raw sensor IFD when the decoder exposes
/// `WellKnownIFD::Raw` (e.g. DNG), read without touching pixel strips (`DngDecoder::raw_image`
/// unpacks strips even when `dummy = true`, so reading the IFD avoids both a ~55 ms open delay
/// and allocating on a dimension bomb, review blocker 2).
fn declared_raw_size(dec: &dyn Decoder) -> Option<(u32, u32)> {
    let ifd = dec.ifd(WellKnownIFD::Raw).ok()??;
    let w = ifd.get_entry(TiffCommonTag::ImageWidth)?.force_u32(0);
    let h = ifd.get_entry(TiffCommonTag::ImageLength)?.force_u32(0);
    Some((w, h))
}

/// Shown sensor dimensions on a DNG raw IFD, matching `rawler`'s `dng.rs` (`get_crop` +
/// `get_active_area_borders`): uses `DefaultCropSize` ONLY when `DefaultCropOrigin` is also
/// present on the raw IFD; otherwise falls back to `ActiveArea` (`[top, left, bottom, right]`);
/// otherwise `(raw_w, raw_h)` (re-review MED).
fn declared_crop_size(dec: &dyn Decoder, raw_w: u32, raw_h: u32) -> (u32, u32) {
    let Ok(Some(ifd)) = dec.ifd(WellKnownIFD::Raw) else {
        return (raw_w, raw_h);
    };
    if ifd.get_entry(DngTag::DefaultCropOrigin).is_some()
        && let Some(size) = ifd.get_entry(DngTag::DefaultCropSize)
    {
        let w = size.force_u32(0);
        let h = size.force_u32(1);
        if w > 0 && h > 0 {
            return (w.min(raw_w), h.min(raw_h));
        }
    }
    if let Some(active) = ifd.get_entry(DngTag::ActiveArea) {
        let top = active.force_u32(0);
        let left = active.force_u32(1);
        let bottom = active.force_u32(2);
        let right = active.force_u32(3);
        if bottom > top && right > left {
            let w = (right - left).min(raw_w);
            let h = (bottom - top).min(raw_h);
            if w > 0 && h > 0 {
                return (w, h);
            }
        }
    }
    (raw_w, raw_h)
}

/// Reads the RAW header (full sensor dimensions after crop + EXIF orientation) without decoding
/// sensor pixels (uses `WellKnownIFD::Raw` when available, else `dummy = true`).
pub(super) fn header(src: &Source) -> Result<Header, Error> {
    catch_rawler(|| header_inner(src))
}

fn header_inner(src: &Source) -> Result<Header, Error> {
    let (raw_src, dec) = open_decoder(src)?;
    let params = RawDecodeParams::default();
    if let Some((raw_w, raw_h)) = declared_raw_size(dec.as_ref()) {
        if raw_w == 0 || raw_h == 0 {
            return Err(Error::Damaged("zero RAW dimensions".into()));
        }
        let (sw, sh) = declared_crop_size(dec.as_ref(), raw_w, raw_h);
        let mut orientation = Orientation::UPRIGHT;
        if let Ok(Some(root)) = dec.ifd(WellKnownIFD::Root)
            && let Some(entry) = root.get_entry(TiffCommonTag::Orientation)
        {
            orientation = Orientation::new(entry.force_u32(0));
        } else if let Ok(md) = dec.raw_metadata(&raw_src, &params)
            && let Some(tag) = md.exif.orientation
        {
            orientation = Orientation::new(u32::from(tag));
        }
        let (width, height) = orientation.shown(sw, sh);
        return Ok(Header {
            format: Format::Raw,
            width,
            height,
            orientation,
            file_bytes: src.bytes.len() as u64,
        });
    }
    let dummy = dec
        .raw_image(&raw_src, &params, true)
        .map_err(|e| Error::Damaged(e.to_string()))?;
    let (raw_w, raw_h) = match dummy.crop_area.or(dummy.active_area) {
        Some(r) if r.d.w > 0 && r.d.h > 0 => (r.d.w, r.d.h),
        _ => (dummy.width, dummy.height),
    };
    let (sw, sh) = (
        u32::try_from(raw_w).map_err(|_| Error::TooLarge)?,
        u32::try_from(raw_h).map_err(|_| Error::TooLarge)?,
    );
    if sw == 0 || sh == 0 {
        return Err(Error::Damaged("zero RAW dimensions".into()));
    }
    let mut orientation = map_orientation(dummy.orientation);
    if dummy.orientation == rawler::Orientation::Unknown
        && let Ok(md) = dec.raw_metadata(&raw_src, &params)
        && let Some(tag) = md.exif.orientation
    {
        orientation = Orientation::new(u32::from(tag));
    }
    let (width, height) = orientation.shown(sw, sh);
    Ok(Header {
        format: Format::Raw,
        width,
        height,
        orientation,
        file_bytes: src.bytes.len() as u64,
    })
}

/// Reads the JPEG SOF dimensions of a JPEG-compressed preview IFD's strip (if present in `buf`),
/// so a hostile DNG whose IFD claims 800×600 while the JPEG SOF claims 12000×12000 cannot bypass
/// the preview memory budget (break MED 7, `brk_08`).
fn preview_jpeg_sof_size(ifd: &rawler::formats::tiff::IFD, buf: &[u8]) -> Option<(u32, u32)> {
    const JPEG_INTERCHANGE_FORMAT: u16 = 0x0201;
    const JPEG_INTERCHANGE_LENGTH: u16 = 0x0202;
    let compression = ifd
        .get_entry(TiffCommonTag::Compression)
        .map(|e| e.force_u32(0));
    if !matches!(compression, Some(6 | 7)) {
        return None;
    }
    let (off, len) = if let (Some(o), Some(l)) = (
        ifd.get_entry(TiffCommonTag::StripOffsets),
        ifd.get_entry(TiffCommonTag::StripByteCounts),
    ) {
        (o.force_usize(0), l.force_usize(0))
    } else if let (Some(o), Some(l)) = (
        ifd.get_entry(JPEG_INTERCHANGE_FORMAT),
        ifd.get_entry(JPEG_INTERCHANGE_LENGTH),
    ) {
        (o.force_usize(0), l.force_usize(0))
    } else {
        return None;
    };
    let end = off.checked_add(len)?;
    let slice = buf.get(off..end)?;
    image::ImageReader::with_format(Cursor::new(slice), image::ImageFormat::Jpeg)
        .into_dimensions()
        .ok()
}

/// Declared `(width, height)` of the embedded preview IFD when the decoder exposes TIFF IFDs,
/// cross-checked against the embedded JPEG SOF header before any preview pixel is decoded
/// (review blocker 3, break MED 7).
fn declared_preview_size(dec: &dyn Decoder, buf: &[u8]) -> Option<(u32, u32)> {
    let dims = |ifd: &rawler::formats::tiff::IFD| -> Option<(u32, u32)> {
        let w = ifd.get_entry(TiffCommonTag::ImageWidth)?.force_u32(0);
        let h = ifd.get_entry(TiffCommonTag::ImageLength)?.force_u32(0);
        match preview_jpeg_sof_size(ifd, buf) {
            Some((sw, sh)) => Some((w.max(sw), h.max(sh))),
            None => Some((w, h)),
        }
    };
    if let Ok(Some(ifd)) = dec.ifd(WellKnownIFD::Preview)
        && let Some(d) = dims(&ifd)
    {
        return Some(d);
    }
    if let Ok(Some(root)) = dec.ifd(WellKnownIFD::Root) {
        if let Some(subs) = root.get_sub_ifd_all(TiffCommonTag::SubIFDs)
            && let Some(prev) = subs.iter().find(|ifd| {
                ifd.get_entry(TiffCommonTag::NewSubFileType)
                    .map(|e| e.force_u32(0))
                    == Some(1)
            })
            && let Some(d) = dims(prev)
        {
            return Some(d);
        }
        if root
            .get_entry(TiffCommonTag::NewSubFileType)
            .map(|e| e.force_u32(0))
            == Some(1)
            && let Some(d) = dims(&root)
        {
            return Some(d);
        }
    }
    None
}

/// Extracts the embedded JPEG preview if the file has one with long side ≥ [`MIN_PREVIEW_SIDE`],
/// halved down to fit `room` and oriented by `header.orientation` (AC-RAW-1, AC-RAW-3).
/// Checks declared preview dimensions (including JPEG SOF) and reserves from `budget::MEMORY`
/// *before* decoding any preview pixel (review blocker 3, break MED 7). Returns `Ok(None)` when
/// no usable preview is present.
pub(super) fn preview(
    src: &Source,
    header: &Header,
    room: (u32, u32),
) -> Result<Option<Rgba>, Error> {
    catch_rawler(|| preview_inner(src, header, room, Want::Screen))
}

/// A library tile's picture: the SMALLEST embedded preview whose long side is at least `side`
/// (thumbnail, then preview, then the large one), decoded and fitted to `side`. `Ok(None)` when
/// the file has none that big (the tile keeps its placeholder). Never develops the sensor data.
pub(super) fn thumb_preview(
    src: &Source,
    header: &Header,
    side: u32,
) -> Result<Option<Rgba>, Error> {
    catch_rawler(|| preview_inner(src, header, (side, side), Want::Tile(side)))
}

/// What a preview is for: the Viewer's stage (largest first, at least [`MIN_PREVIEW_SIDE`]) or a
/// library tile (smallest first, at least the tile's side).
#[derive(Clone, Copy)]
enum Want {
    Screen,
    Tile(u32),
}

impl Want {
    fn min_side(self) -> u32 {
        match self {
            Want::Screen => MIN_PREVIEW_SIDE,
            Want::Tile(side) => side,
        }
    }
}

fn preview_inner(
    src: &Source,
    header: &Header,
    room: (u32, u32),
    want: Want,
) -> Result<Option<Rgba>, Error> {
    let min_side = want.min_side();
    let (raw_src, dec) = open_decoder(src)?;
    let estimated_bytes = match declared_preview_size(dec.as_ref(), raw_src.buf()) {
        Some((pw, ph)) => {
            if pw == 0 || ph == 0 || pw.max(ph) < min_side {
                return Ok(None);
            }
            let b = u64::from(pw)
                .saturating_mul(u64::from(ph))
                .saturating_mul(8);
            if b > MAX_PREVIEW_BYTES || b > budget::DECODE_BUDGET as u64 {
                return Err(Error::TooLarge);
            }
            b
        }
        // ponytail: `rawler` 0.8 exposes `ifd()` only for DNG, so non-DNG preview sizes are
        // estimated from the RAW header dimensions (capped at MAX_PREVIEW_BYTES); inspect the
        // container's preview JPEG SOF directly once rawler exposes preview offsets.
        None => u64::from(header.width)
            .saturating_mul(u64::from(header.height))
            .saturating_mul(8)
            .min(MAX_PREVIEW_BYTES),
    };
    // Reserve BEFORE decoding the embedded JPEG so concurrent neighbours stay within budget::MEMORY.
    src.need(estimated_bytes);
    // Cap rayon before decoding previews too: a JXL-compressed DNG preview uses jxl-oxide/rayon
    // (re-review LOW).
    cap_rayon_pool();
    let params = RawDecodeParams::default();
    let big_enough = |i: &image::DynamicImage| i.width().max(i.height()) >= min_side;
    let preview = || dec.preview_image(&raw_src, &params).ok().flatten();
    let large = || dec.full_image(&raw_src, &params).ok().flatten();
    let small = || dec.thumbnail_image(&raw_src, &params).ok().flatten();
    let img = match want {
        Want::Screen => preview()
            .filter(big_enough)
            .or_else(|| large().filter(big_enough))
            .or_else(|| small().filter(big_enough)),
        Want::Tile(_) => small()
            .filter(big_enough)
            .or_else(|| preview().filter(big_enough))
            .or_else(|| large().filter(big_enough)),
    };
    let Some(img) = img else {
        return Ok(None);
    };
    let (pw, ph) = (img.width(), img.height());
    if pw == 0 || ph == 0 {
        return Ok(None);
    }
    // ponytail: the RAW's embedded preview is not colour converted: `rawler` hands back a decoded
    // image without the JPEG's ICC profile (ADR 0021 §5). Convert here with `colour::to_srgb` once
    // rawler exposes the preview bytes (read the profile with `colour::profile::from_jpeg`).
    let rgba = img.into_rgba8();
    let rgba = Rgba {
        width: rgba.width(),
        height: rgba.height(),
        pixels: rgba.into_raw(),
    };
    let (shown_pw, shown_ph) = header.orientation.shown(rgba.width, rgba.height);
    let fit = decode::fit_size(shown_pw, shown_ph, room);
    let stored_fit = match header.orientation.swaps() {
        true => (fit.1, fit.0),
        false => fit,
    };
    let rgba = decode::halve_to(rgba, Some(stored_fit), MAX_SIDE);
    let (pixels, width, height) = header
        .orientation
        .apply(rgba.pixels, rgba.width, rgba.height);
    Ok(Some(Rgba {
        width,
        height,
        pixels,
    }))
}

/// Converts `rawler`'s f32 [`Intermediate`] directly to RGBA8 (skipping `pixels.flatten()` +
/// `ImageRgb16` + `into_rgba8()`, saving ~22 B/px peak memory on full develop, review blocker 1).
fn intermediate_to_rgba(intermediate: Intermediate) -> Rgba {
    let f2u = |v: f32| (v.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
    match intermediate {
        Intermediate::Monochrome(p) => {
            let mut pixels = Vec::with_capacity(p.width * p.height * 4);
            for v in p.data {
                let b = f2u(v);
                pixels.extend_from_slice(&[b, b, b, 255]);
            }
            Rgba {
                width: p.width as u32,
                height: p.height as u32,
                pixels,
            }
        }
        Intermediate::ThreeColor(p) => {
            let mut pixels = Vec::with_capacity(p.width * p.height * 4);
            for [r, g, b] in p.data {
                pixels.extend_from_slice(&[f2u(r), f2u(g), f2u(b), 255]);
            }
            Rgba {
                width: p.width as u32,
                height: p.height as u32,
                pixels,
            }
        }
        Intermediate::FourColor(p) => {
            let mut pixels = Vec::with_capacity(p.width * p.height * 4);
            for [r, g, b, _] in p.data {
                pixels.extend_from_slice(&[f2u(r), f2u(g), f2u(b), 255]);
            }
            Rgba {
                width: p.width as u32,
                height: p.height as u32,
                pixels,
            }
        }
    }
}

/// Reduces a 1-channel Bayer RGB `RawImage` in place to a half-size (`w/2 × h/2`) 3-channel linear
/// RGB image through `rawler`'s own 2×2 superpixel demosaic (re-review HIGH: lets 45–100 MP sensors
/// develop well within `budget::DECODE_BUDGET` at ~12 B/px instead of 36 B/px). `rawler` scales the
/// black/white levels per CFA position from the frame origin and shifts the CFA to the active area's
/// origin, so an odd origin keeps R/G/B and the black levels right (round 3, finding 3).
/// Returns `false` (leaving `raw` unchanged) if the sensor is not a standard 2×2 Bayer RGB CFA.
fn superpixel_bayer_half(raw: &mut RawImage) -> bool {
    if raw.cpp != 1 || raw.fuji_rotation_width.is_some() {
        return false;
    }
    let (cfa, colors) = match &raw.photometric {
        RawPhotometricInterpretation::Cfa(cfg)
            if cfg.cfa.is_rgb()
                && cfg.sensor == SensorType::Bayer
                && cfg.colors.plane_count() == 3 =>
        {
            (cfg.cfa.clone(), cfg.colors.clone())
        }
        _ => return false,
    };
    let roi = raw
        .active_area
        .unwrap_or_else(|| Rect::new(Point::zero(), raw.dim()));
    let (ow, oh) = (roi.d.w / 2, roi.d.h / 2);
    if ow == 0 || oh == 0 || roi.p.x + ow * 2 > raw.width || roi.p.y + oh * 2 > raw.height {
        return false;
    }
    // Cannot fail for a CFA image; levels are reset to 0/1 afterwards, so a later rescale is a no-op.
    if raw.apply_scaling().is_err() {
        return false;
    }
    let RawImageData::Float(scaled) =
        std::mem::replace(&mut raw.data, RawImageData::Float(Vec::new()))
    else {
        return false;
    };
    let mosaic = PixF32::new_with(scaled, raw.width, raw.height);
    let rgb = Superpixel3Channel::new().demosaic(&mosaic, &cfa, &colors, roi);
    drop(mosaic);
    raw.width = rgb.width;
    raw.height = rgb.height;
    raw.cpp = 3;
    raw.data = RawImageData::Float(rgb.into_flatten());
    raw.photometric = RawPhotometricInterpretation::LinearRaw;
    if let Some(mut crop) = raw.crop_area {
        if let Some(active) = raw.active_area {
            crop = crop.adapt(&active);
        }
        crop.scale(0.5);
        raw.crop_area = Some(crop);
    }
    raw.active_area = None;
    true
}

/// Full RAW develop (demosaic, white balance, colour calibration, sRGB), capped at [`MAX_SIDE`]
/// and oriented by `header.orientation` (AC-RAW-2, AC-RAW-3). Checks the uncropped sensor size
/// before allocating (review blocker 2), uses half-size 2×2 Bayer superpixel develop when wider
/// than [`MAX_SIDE`] or over the full-develop budget (re-review HIGH: supports 45–100 MP cameras),
/// and converts `Intermediate` directly to RGBA8 after dropping the raw sensor buffer (blocker 1).
pub(super) fn develop(src: &Source, header: &Header) -> Result<Rgba, Error> {
    catch_rawler(|| develop_inner(src, header))
}

fn develop_inner(src: &Source, header: &Header) -> Result<Rgba, Error> {
    let (raw_src, dec) = open_decoder(src)?;
    let params = RawDecodeParams::default();
    // Check uncropped sensor dimensions before allocating pixels (review blocker 2: a hostile DNG
    // with huge ImageWidth/ImageLength and tiny DefaultCropSize cannot bypass). Prefer
    // `WellKnownIFD::Raw` so DNG does not unpack strips during the check.
    let (raw_w, raw_h) = match declared_raw_size(dec.as_ref()) {
        Some(dims) => dims,
        None => {
            let dummy = dec
                .raw_image(&raw_src, &params, true)
                .map_err(|e| Error::Damaged(e.to_string()))?;
            (
                u32::try_from(dummy.width).map_err(|_| Error::TooLarge)?,
                u32::try_from(dummy.height).map_err(|_| Error::TooLarge)?,
            )
        }
    };
    let (sw, sh) = match header.orientation.swaps() {
        true => (header.height, header.width),
        false => (header.width, header.height),
    };
    let (check_w, check_h) = (raw_w.max(sw), raw_h.max(sh));
    if check_w == 0 || check_h == 0 {
        return Err(Error::Damaged("zero RAW dimensions".into()));
    }
    if too_large(check_w, check_h) {
        return Err(Error::TooLarge);
    }
    let half = use_half_develop(check_w, check_h);
    src.need(develop_cost(check_w, check_h));
    cap_rayon_pool();
    let mut raw = dec
        .raw_image(&raw_src, &params, false)
        .map_err(|e| Error::Damaged(e.to_string()))?;
    drop(dec);
    drop(raw_src);
    let intermediate = if half && superpixel_bayer_half(&mut raw) {
        let dev = RawDevelop::new_with(&[
            ProcessingStep::WhiteBalance,
            ProcessingStep::Calibrate,
            ProcessingStep::CropDefault,
            ProcessingStep::SRgb,
        ]);
        let out = dev
            .develop_intermediate(&raw)
            .map_err(|e| Error::Damaged(e.to_string()))?;
        drop(raw);
        out
    } else {
        if half {
            if full_develop_cost(check_w, check_h) > budget::DECODE_BUDGET as u64 {
                return Err(Error::TooLarge);
            }
            src.need(full_develop_cost(check_w, check_h));
        }
        let out = RawDevelop::default()
            .develop_intermediate(&raw)
            .map_err(|e| Error::Damaged(e.to_string()))?;
        drop(raw);
        out
    };
    let rgba = intermediate_to_rgba(intermediate);
    let rgba = decode::halve_to(rgba, None, MAX_SIDE);
    let (pixels, width, height) = header
        .orientation
        .apply(rgba.pixels, rgba.width, rgba.height);
    Ok(Rgba {
        width,
        height,
        pixels,
    })
}

/// EXIF facts for a RAW file via `rawler`'s metadata reader (AC-RAW-6).
pub(super) fn meta(src: &Source) -> Option<Meta> {
    catch_unwind(AssertUnwindSafe(|| {
        let (raw_src, dec) = open_decoder(src).ok()?;
        let md = dec
            .raw_metadata(&raw_src, &RawDecodeParams::default())
            .ok()?;
        Some(from_raw_metadata(&md))
    }))
    .ok()
    .flatten()
}

fn rational(r: Option<Rational>) -> Option<f64> {
    let r = r?;
    if r.d == 0 {
        return None;
    }
    let v = f64::from(r.n) / f64::from(r.d);
    (v.is_finite() && v > 0.0).then_some(v)
}

fn from_raw_metadata(md: &RawMetadata) -> Meta {
    let e = &md.exif;
    let taken = e
        .date_time_original
        .as_deref()
        .or(e.create_date.as_deref())
        .or(e.modify_date.as_deref())
        .and_then(meta::exif_date);
    let camera = meta::format_camera(
        (!md.make.is_empty()).then(|| md.make.clone()),
        (!md.model.is_empty()).then(|| md.model.clone()),
    );
    let lens = md
        .lens
        .as_ref()
        .and_then(|l| meta::clean_exif_text(&l.lens_name))
        .or_else(|| e.lens_model.as_deref().and_then(meta::clean_exif_text));
    let iso = e
        .iso_speed_ratings
        .map(u32::from)
        .or(e.iso_speed)
        .or(e.recommended_exposure_index)
        .filter(|&v| v > 0);
    let gps = e.gps.as_ref().and_then(|g| {
        let dms = |vals: Option<[Rational; 3]>| -> Option<f64> {
            let r = vals?;
            if r.iter().any(|x| x.d == 0) {
                return None;
            }
            Some(
                f64::from(r[0].n) / f64::from(r[0].d)
                    + (f64::from(r[1].n) / f64::from(r[1].d)) / 60.0
                    + (f64::from(r[2].n) / f64::from(r[2].d)) / 3600.0,
            )
        };
        let mut lat = dms(g.gps_latitude)?;
        let mut lon = dms(g.gps_longitude)?;
        if g.gps_latitude_ref
            .as_deref()
            .is_some_and(|s| s.starts_with('S'))
        {
            lat = -lat;
        }
        if g.gps_longitude_ref
            .as_deref()
            .is_some_and(|s| s.starts_with('W'))
        {
            lon = -lon;
        }
        (lat.abs() <= 90.0 && lon.abs() <= 180.0).then_some((lat, lon))
    });
    Meta {
        taken,
        camera,
        lens,
        f_number: rational(e.fnumber),
        exposure: rational(e.exposure_time),
        iso,
        focal_mm: rational(e.focal_length),
        gps,
    }
}

#[cfg(test)]
mod tests;
