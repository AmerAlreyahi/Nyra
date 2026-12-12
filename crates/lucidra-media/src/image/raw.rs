// SPDX-License-Identifier: GPL-3.0-or-later
//! Camera RAW decoding via `rawler` (ADR 0005, docs/specs/raw-photos.md): embedded JPEG preview
//! first (AC-RAW-1), full develop on demand when zoomed past the preview (AC-RAW-2) or when no
//! usable preview exists (AC-RAW-3), EXIF metadata for the info panel (AC-RAW-6), bounded memory
//! through the Viewer's shared budget (AC-RAW-4).
//!
//! Nothing in this module runs until a [`Format::Raw`] file is opened (AC-RAW-7: `rawler`'s
//! camera table is `lazy_static!` inside `rawler::get_decoder`).
use std::sync::{Arc, Once};

use rawler::decoders::{Decoder, RawDecodeParams, RawMetadata, WellKnownIFD};
use rawler::formats::tiff::Rational;
use rawler::imgop::develop::{Intermediate, RawDevelop};
use rawler::rawsource::RawSource;
use rawler::tags::TiffCommonTag;

use super::budget;
use super::decode::{self, Error, Header, MAX_SIDE, Rgba, Source};
use super::format::Format;
use super::meta::{self, Meta};
use super::orient::Orientation;
use super::pool::Pool;

/// Shortest acceptable embedded preview long side (AC-RAW-3: a preview smaller than 640 px is
/// treated as absent and triggers direct full develop for the current image).
pub const MIN_PREVIEW_SIDE: u32 = 640;

/// Peak bytes per sensor pixel during `rawler` full develop (u16 raw + f32 RGB demosaic + RGBA8
/// output). At 36 B/px, a 24 MP develop reserves 864 MB so `budget::MEMORY` (1.5 GiB) serialises
/// concurrent 24 MP+ develops and refuses dimension bombs before allocating (review blocker 1).
const DEVELOP_BYTES_PER_PX: u64 = 36;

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

/// Estimated peak memory for a full RAW develop of a stored `sw × sh` sensor.
pub(super) fn develop_cost(sw: u32, sh: u32) -> u64 {
    u64::from(sw)
        .saturating_mul(u64::from(sh))
        .saturating_mul(DEVELOP_BYTES_PER_PX)
}

/// True when a full develop of `sw × sh` would exceed the shared decode budget.
pub(super) fn too_large(sw: u32, sh: u32) -> bool {
    develop_cost(sw, sh) > budget::DECODE_BUDGET as u64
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

/// Optional `DefaultCropSize` (DNG tag `0xC620`) on the raw IFD (or root IFD).
fn declared_crop_size(dec: &dyn Decoder) -> Option<(u32, u32)> {
    const DEFAULT_CROP_SIZE: u16 = 0xC620;
    for wk in [WellKnownIFD::Raw, WellKnownIFD::Root] {
        if let Ok(Some(ifd)) = dec.ifd(wk)
            && let Some(entry) = ifd.get_entry(DEFAULT_CROP_SIZE)
        {
            let w = entry.force_u32(0);
            let h = entry.force_u32(1);
            if w > 0 && h > 0 {
                return Some((w, h));
            }
        }
    }
    None
}

/// Reads the RAW header (full sensor dimensions after crop + EXIF orientation) without decoding
/// sensor pixels (uses `WellKnownIFD::Raw` when available, else `dummy = true`).
pub(super) fn header(src: &Source) -> Result<Header, Error> {
    let (raw_src, dec) = open_decoder(src)?;
    let params = RawDecodeParams::default();
    if let Some((raw_w, raw_h)) = declared_raw_size(dec.as_ref()) {
        if raw_w == 0 || raw_h == 0 {
            return Err(Error::Damaged("zero RAW dimensions".into()));
        }
        let (sw, sh) = declared_crop_size(dec.as_ref()).unwrap_or((raw_w, raw_h));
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
    let (raw_w, raw_h) = match dummy.crop_area {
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

/// Extracts the embedded JPEG preview if the file has one with long side ≥ [`MIN_PREVIEW_SIDE`],
/// halved down to fit `room` and oriented by `header.orientation` (AC-RAW-1, AC-RAW-3).
/// Declared `(width, height)` of the embedded preview IFD when the decoder exposes TIFF IFDs,
/// read before any preview pixel is decoded (review blocker 3).
fn declared_preview_size(dec: &dyn Decoder) -> Option<(u32, u32)> {
    let dims = |ifd: &rawler::formats::tiff::IFD| -> Option<(u32, u32)> {
        let w = ifd.get_entry(TiffCommonTag::ImageWidth)?.force_u32(0);
        let h = ifd.get_entry(TiffCommonTag::ImageLength)?.force_u32(0);
        Some((w, h))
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
/// Checks declared preview dimensions and reserves from `budget::MEMORY` *before* decoding any
/// preview pixel (review blocker 3). Returns `Ok(None)` when no usable preview is present.
pub(super) fn preview(
    src: &Source,
    header: &Header,
    room: (u32, u32),
) -> Result<Option<Rgba>, Error> {
    let (raw_src, dec) = open_decoder(src)?;
    let estimated_bytes = match declared_preview_size(dec.as_ref()) {
        Some((pw, ph)) => {
            if pw == 0 || ph == 0 || pw.max(ph) < MIN_PREVIEW_SIDE {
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
        None => u64::from(header.width)
            .saturating_mul(u64::from(header.height))
            .saturating_mul(8)
            .min(MAX_PREVIEW_BYTES),
    };
    // Reserve BEFORE decoding the embedded JPEG so concurrent neighbours stay within budget::MEMORY.
    src.need(estimated_bytes);
    let params = RawDecodeParams::default();
    let img = dec
        .preview_image(&raw_src, &params)
        .ok()
        .flatten()
        .filter(|i| i.width().max(i.height()) >= MIN_PREVIEW_SIDE)
        .or_else(|| {
            dec.full_image(&raw_src, &params)
                .ok()
                .flatten()
                .filter(|i| i.width().max(i.height()) >= MIN_PREVIEW_SIDE)
        })
        .or_else(|| {
            dec.thumbnail_image(&raw_src, &params)
                .ok()
                .flatten()
                .filter(|i| i.width().max(i.height()) >= MIN_PREVIEW_SIDE)
        });
    let Some(img) = img else {
        return Ok(None);
    };
    let (pw, ph) = (img.width(), img.height());
    if pw == 0 || ph == 0 {
        return Ok(None);
    }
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

/// Full RAW develop (demosaic, white balance, colour calibration, sRGB), capped at [`MAX_SIDE`]
/// and oriented by `header.orientation` (AC-RAW-2, AC-RAW-3). Checks the uncropped sensor size
/// before allocating (review blocker 2) and converts `Intermediate` directly to RGBA8 after
/// dropping the raw sensor buffer (review blocker 1).
pub(super) fn develop(src: &Source, header: &Header) -> Result<Rgba, Error> {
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
    src.need(develop_cost(check_w, check_h));
    cap_rayon_pool();
    let raw = dec
        .raw_image(&raw_src, &params, false)
        .map_err(|e| Error::Damaged(e.to_string()))?;
    drop(dec);
    drop(raw_src);
    let dev = RawDevelop::default();
    let intermediate = dev
        .develop_intermediate(&raw)
        .map_err(|e| Error::Damaged(e.to_string()))?;
    drop(raw);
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
    let (raw_src, dec) = open_decoder(src).ok()?;
    let md = dec
        .raw_metadata(&raw_src, &RawDecodeParams::default())
        .ok()?;
    Some(from_raw_metadata(&md))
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
mod tests {
    use std::path::PathBuf;

    use super::*;
    use crate::image::testing::{ExifEntry as E, dng, mean, near, quarters, solid_jpeg};
    use crate::image::{self as media, Step, Ticket};

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "lucidra-raw-{tag}-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// A 128×96 synthetic Bayer DNG (green sensor) with an 800×600 embedded JPEG preview (red/blue
    /// quarters) so tests can tell preview pixels apart from full-develop pixels.
    fn dng_with_preview(orientation: Option<u16>) -> Vec<u8> {
        let prev_px = quarters(800, 600);
        let prev_jpeg = crate::image::testing::encode(&prev_px, 800, 600, image::ImageFormat::Jpeg);
        dng(
            128,
            96,
            |_, _| [10_000, 55_000, 10_000],
            Some((800, 600, &prev_jpeg)),
            orientation,
            &[E::Ascii(0x010F, "Nikon"), E::Ascii(0x0110, "Nikon Z8")],
            &[
                E::Ascii(0x9003, "2026:12:12 10:15:00"),
                E::Rational(0x829D, &[(28, 10)]),
                E::Rational(0x829A, &[(1, 500)]),
                E::Short(0x8827, 400),
                E::Rational(0x920A, &[(50, 1)]),
                E::Ascii(0xA434, "NIKKOR Z 50mm f/1.8 S"),
            ],
            &[
                E::Ascii(0x0001, "N"),
                E::Rational(0x0002, &[(31, 1), (57, 1), (14, 1)]),
                E::Ascii(0x0003, "E"),
                E::Rational(0x0004, &[(35, 1), (54, 1), (38, 1)]),
            ],
        )
    }

    #[test]
    fn ac_raw_1_opens_embedded_preview_with_exif_orientation() {
        let dir = temp_dir("ac1");
        let path = dir.join("DSC_0192.dng");
        // Orientation 6 = 90° clockwise: 128×96 stored becomes 96×128 shown, 800×600 preview
        // becomes 600×800 shown, and stored top-left (red) moves to top-right.
        std::fs::write(&path, dng_with_preview(Some(6))).unwrap();
        let mut hdr = None;
        let mut screen = None;
        let mut full = None;
        media::open(&path, (1920, 1080), &Ticket::new(), |step| match step {
            Ok(Step::Header(h)) => hdr = Some(h),
            Ok(Step::Screen(px)) => screen = Some(px),
            Ok(Step::Full(px)) => full = Some(px),
            Ok(_) => {}
            Err(e) => panic!("unexpected error: {e}"),
        });
        let h = hdr.expect("header");
        assert_eq!(h.format, Format::Raw);
        assert_eq!((h.width, h.height), (96, 128), "oriented full sensor size");
        assert_eq!(h.orientation.tag(), 6);
        let px = screen.expect("embedded preview delivered as Screen");
        assert!(full.is_none(), "full develop must not run on open");
        assert_eq!((px.width, px.height), (600, 800), "oriented preview size");
        // Stored top-left was red; rotated 90° CW it is now top-right.
        let top_right = mean(&px.pixels, px.width, (px.width - 40, 10, 30, 30));
        assert!(
            near(top_right, [255, 0, 0], 25),
            "expected red at top-right after orientation 6, got {top_right:?}"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn ac_raw_2_full_develop_replaces_preview_with_sensor_pixels() {
        let dir = temp_dir("ac2");
        let path = dir.join("shot.dng");
        std::fs::write(&path, dng_with_preview(Some(1))).unwrap();
        let src = decode::read(&path).unwrap();
        let h = decode::header(&src).unwrap();
        let developed = decode::full(&src, &h).unwrap();
        assert_eq!((developed.width, developed.height), (128, 96));
        // The sensor was filled with green-dominant Bayer values (distinct from the red/green/blue
        // preview quarters).
        let centre = mean(&developed.pixels, developed.width, (48, 36, 32, 24));
        assert!(
            centre[1] > centre[0] && centre[1] > centre[2],
            "expected green-dominant developed sensor, got {centre:?}"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn ac_raw_3_no_preview_and_tiny_preview_develop_directly() {
        let dir = temp_dir("ac3");
        // Case 1: no embedded preview at all
        let no_prev = dir.join("no_preview.dng");
        let bytes = dng(
            64,
            48,
            |_, _| [10_000, 50_000, 10_000],
            None,
            Some(1),
            &[],
            &[],
            &[],
        );
        std::fs::write(&no_prev, &bytes).unwrap();
        let mut stages = Vec::new();
        media::open(&no_prev, (1920, 1080), &Ticket::new(), |step| match step {
            Ok(Step::Header(_)) => stages.push("header"),
            Ok(Step::Meta(_)) => stages.push("meta"),
            Ok(Step::Screen(_)) => stages.push("screen"),
            Ok(Step::Full(px)) => {
                assert_eq!((px.width, px.height), (64, 48));
                stages.push("full");
            }
            Ok(Step::Preview(_)) => stages.push("preview"),
            Err(e) => panic!("unexpected error: {e}"),
        });
        assert_eq!(stages, ["header", "meta", "full"]);

        // Case 2: tiny preview (< 640 px) -> ignored, develops directly
        let tiny_jpeg = solid_jpeg(160, 120, [255, 0, 0]);
        let tiny_prev = dir.join("tiny_preview.dng");
        let bytes = dng(
            64,
            48,
            |_, _| [10_000, 50_000, 10_000],
            Some((160, 120, &tiny_jpeg)),
            Some(1),
            &[],
            &[],
            &[],
        );
        std::fs::write(&tiny_prev, &bytes).unwrap();
        let src = decode::read(&tiny_prev).unwrap();
        let h = decode::header(&src).unwrap();
        assert!(
            decode::raw_preview(&src, &h, (1920, 1080))
                .unwrap()
                .is_none(),
            "preview < 640 px must be skipped"
        );
        let mut got_full = false;
        media::open(&tiny_prev, (1920, 1080), &Ticket::new(), |step| {
            if let Ok(Step::Full(_)) = step {
                got_full = true;
            }
        });
        assert!(got_full, "tiny preview falls back to direct full develop");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn ac_raw_4_damaged_truncated_and_empty_raw_files_never_panic() {
        let dir = temp_dir("ac4");
        // Empty file -> Error::Empty
        let empty = dir.join("empty.dng");
        std::fs::write(&empty, b"").unwrap();
        assert_eq!(decode::read(&empty).err(), Some(Error::Empty));

        // Corrupt junk -> Error::Damaged
        let junk = dir.join("junk.nef");
        std::fs::write(&junk, b"II*\0not a valid raw file at all").unwrap();
        let src = decode::read(&junk).unwrap();
        assert!(matches!(decode::header(&src), Err(Error::Damaged(_))));

        // Dimension bomb refused before allocating
        assert!(too_large(12_000, 12_000));
        assert!(!too_large(6_000, 4_000));

        // Truncation corpus over both a preview-bearing DNG and a no-preview DNG
        let fixtures = [
            dng_with_preview(Some(1)),
            dng(
                64,
                48,
                |_, _| [30_000, 30_000, 30_000],
                None,
                Some(1),
                &[],
                &[],
                &[],
            ),
        ];
        for bytes in &fixtures {
            let len = bytes.len();
            // Sample ~32 truncation offsets across header, IFDs, strips, and tail
            let mut cuts: Vec<usize> = vec![1, 2, 4, 8, 12, 16, 32, 64, 128, 256, 512];
            for i in 1..=20 {
                cuts.push(len * i / 21);
            }
            cuts.push(len - 1);
            cuts.retain(|&c| c < len);
            cuts.sort_unstable();
            cuts.dedup();
            for cut in cuts {
                let src = Source::new(bytes[..cut].to_vec(), Format::Raw);
                let _ = Meta::of(&src);
                if let Ok(h) = decode::header(&src) {
                    let _ = decode::raw_preview(&src, &h, (1280, 800));
                    let _ = decode::full(&src, &h);
                }
            }
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn ac_raw_5_browse_natural_order_and_neighbour_previews_only() {
        let dir = temp_dir("ac5");
        // Natural order mixing RAWs and standard images
        for name in [
            "IMG_10.dng",
            "IMG_2.CR3",
            "IMG_1.jpg",
            "IMG_3.NEF",
            "notes.txt",
        ] {
            std::fs::write(dir.join(name), b"x").unwrap();
        }
        let sibs = crate::image::folder::siblings(&dir.join("IMG_2.CR3")).unwrap();
        let names: Vec<_> = sibs
            .files
            .iter()
            .map(|p| p.file_name().unwrap().to_string_lossy().into_owned())
            .collect();
        assert_eq!(names, ["IMG_1.jpg", "IMG_2.CR3", "IMG_3.NEF", "IMG_10.dng"]);
        assert_eq!(sibs.index, 1);

        // Neighbour open (allow_raw_develop = false) on a preview-less RAW never runs full develop
        let no_prev = dir.join("neighbour_no_prev.dng");
        let bytes = dng(
            64,
            48,
            |_, _| [10_000, 50_000, 10_000],
            None,
            Some(1),
            &[],
            &[],
            &[],
        );
        std::fs::write(&no_prev, &bytes).unwrap();
        let mut got_header = false;
        let mut got_pixels = false;
        media::open_with(
            &no_prev,
            (1280, 800),
            false,
            &Ticket::new(),
            |step| match step {
                Ok(Step::Header(_)) => got_header = true,
                Ok(Step::Screen(_) | Step::Full(_)) => got_pixels = true,
                Ok(_) => {}
                Err(e) => panic!("unexpected error: {e}"),
            },
        );
        assert!(got_header, "header still read for neighbour");
        assert!(!got_pixels, "neighbour must never full-develop");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn ac_raw_6_exif_metadata_reads_camera_lens_exposure_iso_date_gps() {
        let src = Source::new(dng_with_preview(Some(1)), Format::Raw);
        let m = Meta::of(&src);
        assert_eq!(m.taken.as_deref(), Some("2026-12-12 10:15"));
        assert_eq!(m.camera.as_deref(), Some("Nikon Z8"));
        assert_eq!(m.lens.as_deref(), Some("NIKKOR Z 50mm f/1.8 S"));
        assert_eq!(
            m.exposure_line().as_deref(),
            Some("f/2.8 · 1/500 s · ISO 400")
        );
        assert_eq!(m.focal_line().as_deref(), Some("50 mm"));
        assert_eq!(m.gps_line().as_deref(), Some("31.9539, 35.9106"));
    }

    #[test]
    fn review_1_develop_cost_serialises_24mp_develops() {
        // Two concurrent 24 MP develops must exceed DECODE_BUDGET so budget::MEMORY serialises them.
        let one = develop_cost(6_000, 4_000);
        assert!(
            one * 2 > budget::DECODE_BUDGET as u64,
            "24 MP cost {one} must serialise two concurrent develops"
        );
        assert!(!too_large(6_000, 4_000));
        assert!(too_large(12_000, 12_000));
    }

    /// Patches the inline u32 value of the first IFD entry with `tag` and current value `from`
    /// inside a little-endian TIFF/DNG buffer.
    fn patch_ifd_long(buf: &mut [u8], tag: u16, from: u32, to: u32) {
        let mut needle = [0u8; 12];
        needle[0..2].copy_from_slice(&tag.to_le_bytes());
        needle[2..4].copy_from_slice(&4u16.to_le_bytes()); // LONG
        needle[4..8].copy_from_slice(&1u32.to_le_bytes()); // count = 1
        needle[8..12].copy_from_slice(&from.to_le_bytes());
        let pos = buf
            .windows(12)
            .position(|w| w == needle)
            .expect("IFD LONG entry");
        buf[pos + 8..pos + 12].copy_from_slice(&to.to_le_bytes());
    }

    #[test]
    fn review_2_crop_area_bomb_is_refused_before_allocating() {
        // A hostile DNG whose uncropped sensor claims 20_000 × 20_000 while DefaultCropSize is
        // 32 × 24 (header reports 32 × 24, bypassing a header-only check).
        let mut bytes = dng(
            64,
            48,
            |_, _| [30_000, 30_000, 30_000],
            None,
            Some(1),
            &[E::Longs(0xC620, &[32, 24])], // DefaultCropSize on root/raw
            &[],
            &[],
        );
        patch_ifd_long(&mut bytes, 0x0100, 64, 20_000);
        patch_ifd_long(&mut bytes, 0x0101, 48, 20_000);
        let src = Source::new(bytes, Format::Raw);
        let h = decode::header(&src).expect("header parses");
        let t = std::time::Instant::now();
        assert_eq!(
            decode::full(&src, &h).err(),
            Some(Error::TooLarge),
            "uncropped 20000×20000 sensor must be refused before allocating"
        );
        assert!(t.elapsed() < std::time::Duration::from_millis(200));
    }

    #[test]
    fn review_3_oversized_embedded_preview_is_refused_before_decoding() {
        // A hostile DNG whose embedded preview SubIFD claims 18_000 × 12_000.
        let mut bytes = dng_with_preview(Some(1));
        patch_ifd_long(&mut bytes, 0x0100, 800, 18_000);
        patch_ifd_long(&mut bytes, 0x0101, 600, 12_000);
        let src = Source::new(bytes, Format::Raw);
        let h = decode::header(&src).expect("header parses");
        let t = std::time::Instant::now();
        assert_eq!(
            decode::raw_preview(&src, &h, (1280, 800)).err(),
            Some(Error::TooLarge),
            "18000×12000 preview bomb must be refused before decoding"
        );
        assert!(t.elapsed() < std::time::Duration::from_millis(200));
    }

    #[test]
    fn review_minor_exif_camera_and_lens_are_capped_and_nul_stripped() {
        let long_model = "A".repeat(500);
        let long_lens = format!("NIKKOR\0Z\0{}", "X".repeat(500));
        let bytes = dng(
            64,
            48,
            |_, _| [30_000, 30_000, 30_000],
            None,
            Some(1),
            &[E::Ascii(0x0110, &long_model)],
            &[E::Ascii(0xA434, &long_lens)],
            &[],
        );
        let m = Meta::of(&Source::new(bytes, Format::Raw));
        let cam = m.camera.expect("camera");
        assert!(cam.chars().count() <= meta::MAX_EXIF_TEXT);
        assert!(!cam.contains('\0'));
        let lens = m.lens.expect("lens");
        assert!(lens.chars().count() <= meta::MAX_EXIF_TEXT);
        assert!(!lens.contains('\0'));
    }
}
