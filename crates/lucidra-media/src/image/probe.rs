// SPDX-License-Identifier: GPL-3.0-or-later
//! What the library indexer needs of an image (docs/specs/library-1.md AC-LIB-3), read from the
//! first bytes of the file only (the indexer reads 64 KiB once and hashes the same bytes; on to
//! 1 MiB when the header is not in them): the format by content, the shown size (EXIF
//! orientation applied), the orientation, when it was taken and the camera. No pixel is
//! decoded. Blocking: call from an indexer worker.
use std::io::Cursor;
use std::path::Path;

use super::decode;
use super::format::Format;
use super::meta::{self, Meta};
use super::orient::Orientation;

/// An image's facts (`None` fields: not in the header, or not readable from the prefix).
#[derive(Debug, Clone, PartialEq)]
pub struct Probe {
    pub format: Format,
    /// The shown size (orientation applied); `None` when the header is past the prefix or the
    /// format needs the whole file (SVG, JPEG XL).
    pub size: Option<(u32, u32)>,
    /// The EXIF orientation tag (1–8; 1 without EXIF).
    pub orientation: u8,
    /// `DateTimeOriginal` (else `DateTime`) as written: `YYYY-MM-DD HH:MM`.
    pub taken: Option<String>,
    /// Exact `DateTimeOriginal` (else `DateTime`) in seconds since 1970-01-01 00:00.
    pub taken_secs: Option<i64>,
    /// EXIF `SubSecTimeOriginal` in milliseconds (`0..=999`).
    pub taken_sub_ms: Option<u16>,
    pub camera: Option<String>,
    pub lens: Option<String>,
    /// EXIF `UserComment` (used at index time for screenshot rules; not stored).
    pub user_comment: Option<String>,
}

/// The facts of an image whose first bytes are `prefix` (all of it when the file is smaller).
/// `None`: not an image this build decodes (by content, else by extension).
pub fn probe(prefix: &[u8], path: &Path) -> Option<Probe> {
    let format = Format::detect(prefix, path).filter(|f| f.supported())?;
    let exif = match format {
        Format::Jpeg | Format::Tiff | Format::Png | Format::WebP | Format::Avif => {
            exif::Reader::new()
                .read_from_container(&mut Cursor::new(prefix))
                .ok()
        }
        _ => None,
    };
    let orientation = exif
        .as_ref()
        .and_then(|e| e.get_field(exif::Tag::Orientation, exif::In::PRIMARY))
        .and_then(|f| f.value.get_uint(0))
        .map_or(Orientation::UPRIGHT, Orientation::new);
    let stored = stored_size(prefix, format);
    let meta = exif.as_ref().map(Meta::from_exif).unwrap_or_default();
    Some(Probe {
        format,
        size: stored
            .filter(|&(w, h)| w > 0 && h > 0)
            .map(|(w, h)| orientation.shown(w, h)),
        orientation: orientation.tag(),
        taken: meta.taken,
        taken_secs: exif.as_ref().and_then(meta::exif_seconds),
        taken_sub_ms: exif.as_ref().and_then(meta::exif_sub_ms),
        camera: meta.camera,
        lens: meta.lens,
        user_comment: exif.as_ref().and_then(meta::exif_user_comment),
    })
}

/// The stored size from the header in `prefix` (`None`: SVG / JXL, or a header past the prefix).
fn stored_size(prefix: &[u8], format: Format) -> Option<(u32, u32)> {
    #[cfg(feature = "turbo")]
    if format == Format::Jpeg
        && let Ok(h) = turbojpeg::read_header(prefix)
    {
        return Some((h.width as u32, h.height as u32));
    }
    match format {
        // ponytail: SVG, JPEG XL and RAW sizes need the whole document / container; they are
        // indexed without a size (square tile) until opened or thumbnailed; read them there if it
        // matters.
        Format::Svg | Format::Jxl | Format::Raw => None,
        _ => decode::reader(prefix, format).ok()?.into_dimensions().ok(),
    }
}

/// `YYYY-MM-DD HH:MM` (as [`Probe::taken`] and the Viewer's `Meta::taken` write it) as seconds
/// since 1970-01-01 00:00 of the same wall clock (EXIF has no zone: the time is kept as written).
pub fn wall_seconds(taken: &str) -> Option<i64> {
    let b = taken.as_bytes();
    if b.len() < 16 {
        return None;
    }
    let num = |r: std::ops::Range<usize>| taken.get(r)?.parse::<i64>().ok();
    let (y, m, d, hh, mm) = (
        num(0..4)?,
        num(5..7)?,
        num(8..10)?,
        num(11..13)?,
        num(14..16)?,
    );
    let ss = if b.len() >= 19 && b[16] == b':' {
        num(17..19).filter(|&s| s <= 59)?
    } else {
        0
    };
    if !(1..=12).contains(&m) || !(1..=31).contains(&d) || hh > 23 || mm > 59 || y < 1 {
        return None;
    }
    Some(days_from_civil(y, m, d) * 86_400 + hh * 3600 + mm * 60 + ss)
}

/// Days since 1970-01-01 of a proleptic Gregorian date (H. Hinnant's `days_from_civil`).
pub fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

#[cfg(test)]
#[path = "probe_tests.rs"]
mod tests;
