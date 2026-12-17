// SPDX-License-Identifier: GPL-3.0-or-later
//! What the info panel shows from EXIF (AC-VIEW-8): when it was taken, the camera, the exposure,
//! the focal length and where. Read on the decode pool from the bytes the decoder already holds.
//! A value that is missing or unreadable is `None` (the panel omits the row).
use exif::{Exif, In, Tag, Value};

use super::decode::Source;
use super::format::Format;
use super::raw;

/// The EXIF facts the Viewer shows.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Meta {
    /// `DateTimeOriginal` (else `DateTime`) as written: `YYYY-MM-DD HH:MM`.
    pub taken: Option<String>,
    /// `Model`, prefixed by `Make` when the model does not already name it.
    pub camera: Option<String>,
    /// `LensModel` (AC-RAW-6: shown in the info panel when present).
    pub lens: Option<String>,
    pub f_number: Option<f64>,
    /// Exposure time in seconds.
    pub exposure: Option<f64>,
    pub iso: Option<u32>,
    pub focal_mm: Option<f64>,
    /// Latitude, longitude in degrees (south and west negative).
    pub gps: Option<(f64, f64)>,
}

impl Meta {
    /// The EXIF facts of `src` (all `None` without EXIF).
    pub fn of(src: &Source) -> Meta {
        if src.format == Format::Raw
            && let Some(m) = raw::meta(src)
        {
            return m;
        }
        match src.exif() {
            Some(e) => Meta::from_exif(e),
            None => Meta::default(),
        }
    }

    pub fn from_exif(e: &Exif) -> Meta {
        let real = |tag: Tag| -> Option<f64> {
            let f = e.get_field(tag, In::PRIMARY)?;
            let v = match &f.value {
                Value::Rational(r) => r.first().filter(|r| r.denom != 0)?.to_f64(),
                Value::SRational(r) => r.first().filter(|r| r.denom != 0)?.to_f64(),
                v => f64::from(v.get_uint(0)?),
            };
            (v.is_finite() && v > 0.0).then_some(v)
        };
        let taken = exif_text(e, Tag::DateTimeOriginal)
            .or_else(|| exif_text(e, Tag::DateTime))
            .and_then(|t| exif_date(&t));
        let camera = format_camera(exif_text(e, Tag::Make), exif_text(e, Tag::Model));
        let lens = exif_text(e, Tag::LensModel);
        let iso = e
            .get_field(Tag::PhotographicSensitivity, In::PRIMARY)
            .and_then(|f| f.value.get_uint(0))
            .filter(|&v| v > 0);
        Meta {
            taken,
            camera,
            lens,
            f_number: real(Tag::FNumber),
            exposure: real(Tag::ExposureTime),
            iso,
            focal_mm: real(Tag::FocalLength),
            gps: gps(e),
        }
    }

    /// `f/1.7 · 1/120 s · ISO 64` from what is known (`None`: nothing).
    pub fn exposure_line(&self) -> Option<String> {
        let mut parts = Vec::new();
        if let Some(f) = self.f_number {
            parts.push(format!("f/{}", trim(f, 1)));
        }
        if let Some(t) = self.exposure {
            parts.push(match t < 1.0 {
                true => format!("1/{} s", (1.0 / t).round()),
                false => format!("{} s", trim(t, 1)),
            });
        }
        if let Some(iso) = self.iso {
            parts.push(format!("ISO {iso}"));
        }
        (!parts.is_empty()).then(|| parts.join(" · "))
    }

    /// `6.9 mm`.
    pub fn focal_line(&self) -> Option<String> {
        self.focal_mm.map(|f| format!("{} mm", trim(f, 1)))
    }

    /// `31.9539, 35.9106` (4 decimals: ~10 m).
    pub fn gps_line(&self) -> Option<String> {
        self.gps.map(|(lat, lon)| format!("{lat:.4}, {lon:.4}"))
    }
}

/// `v` with at most `decimals` decimals and no trailing zeros (`1.7`, `2`).
fn trim(v: f64, decimals: usize) -> String {
    let s = format!("{v:.decimals$}");
    match s.contains('.') {
        true => s.trim_end_matches('0').trim_end_matches('.').to_string(),
        false => s,
    }
}

/// Longest EXIF text value kept for UI display (camera, lens): bounds pathological tags so
/// multi-megabyte strings never reach text layout (AC-RAW-4, AC-RAW-6).
pub(super) const MAX_EXIF_TEXT: usize = 128;

/// True for Unicode bidirectional override / isolate / mark characters that could spoof UI text
/// in the info panel (break LOW 10, `brk_09`).
fn is_bidi_control(c: char) -> bool {
    matches!(
        c,
        '\u{202A}'..='\u{202E}'
            | '\u{2066}'..='\u{2069}'
            | '\u{200E}'
            | '\u{200F}'
            | '\u{061C}'
    )
}

/// Strips NULs, bidi control characters, and surrounding whitespace, rejects `rawler`'s invalid
/// UTF-8 placeholder (`"!!!INVALID UTF8!!!"`) or U+FFFD replacement characters, and caps to
/// [`MAX_EXIF_TEXT`] Unicode scalar values (AC-RAW-4, AC-RAW-6, break LOW 10).
pub(super) fn clean_exif_text(s: &str) -> Option<String> {
    if s.contains("!!!INVALID UTF8!!!") || s.contains('\u{FFFD}') {
        return None;
    }
    let cleaned: String = s
        .chars()
        .filter(|&c| c != '\0' && !is_bidi_control(c))
        .collect::<String>()
        .trim()
        .chars()
        .take(MAX_EXIF_TEXT)
        .collect();
    let trimmed = cleaned.trim();
    (!trimmed.is_empty()).then(|| trimmed.to_string())
}

/// `Model`, prefixed by `Make` when the model does not already name it.
pub(super) fn format_camera(make: Option<String>, model: Option<String>) -> Option<String> {
    match (
        make.as_deref().and_then(clean_exif_text),
        model.as_deref().and_then(clean_exif_text),
    ) {
        (Some(make), Some(model)) => {
            let first = make.split_whitespace().next().unwrap_or("").to_lowercase();
            match model.to_lowercase().contains(&first) {
                true => Some(model),
                false => clean_exif_text(&format!("{make} {model}")),
            }
        }
        (None, Some(model)) => Some(model),
        (Some(make), None) => Some(make),
        (None, None) => None,
    }
}

/// Reads an ASCII EXIF tag and cleans it for UI/catalog use.
pub(super) fn exif_text(e: &Exif, tag: Tag) -> Option<String> {
    let f = e.get_field(tag, In::PRIMARY)?;
    match &f.value {
        Value::Ascii(parts) => {
            let s = parts
                .iter()
                .map(|p| String::from_utf8_lossy(p).into_owned())
                .collect::<Vec<_>>()
                .join(" ");
            clean_exif_text(&s)
        }
        _ => None,
    }
}

/// EXIF `DateTimeOriginal` (else `DateTime`) as wall-clock seconds since 1970-01-01 00:00.
pub(super) fn exif_seconds(e: &Exif) -> Option<i64> {
    let raw = exif_text(e, Tag::DateTimeOriginal).or_else(|| exif_text(e, Tag::DateTime))?;
    let b = raw.as_bytes();
    if b.len() < 16 || b[4] != b':' || b[7] != b':' || b[13] != b':' {
        return None;
    }
    let num = |r: std::ops::Range<usize>| raw.get(r)?.parse::<i64>().ok();
    let (y, m, d, hh, mm) = (
        num(0..4)?,
        num(5..7)?,
        num(8..10)?,
        num(11..13)?,
        num(14..16)?,
    );
    let ss = if b.len() >= 19 && b[16] == b':' {
        num(17..19).unwrap_or(0)
    } else {
        0
    };
    if y < 1 || !(1..=12).contains(&m) || !(1..=31).contains(&d) || hh > 23 || mm > 59 || ss > 59 {
        return None;
    }
    Some(super::probe::days_from_civil(y, m, d) * 86_400 + hh * 3600 + mm * 60 + ss)
}

/// EXIF `SubSecTimeOriginal` as milliseconds (`0..=999`).
pub(super) fn exif_sub_ms(e: &Exif) -> Option<u16> {
    let raw = exif_text(e, Tag::SubSecTimeOriginal)?;
    let digits: String = raw
        .chars()
        .take_while(|c| c.is_ascii_digit())
        .take(3)
        .collect();
    if digits.is_empty() {
        return None;
    }
    let mut val = digits.parse::<u16>().ok()?;
    for _ in digits.len()..3 {
        val *= 10;
    }
    Some(val)
}

/// EXIF `UserComment` (ASCII, UTF-16 `UNICODE`, or raw bytes).
pub(super) fn exif_user_comment(e: &Exif) -> Option<String> {
    let f = e.get_field(Tag::UserComment, In::PRIMARY)?;
    match &f.value {
        Value::Ascii(parts) => {
            let s = parts
                .iter()
                .map(|p| String::from_utf8_lossy(p).into_owned())
                .collect::<Vec<_>>()
                .join(" ");
            clean_exif_text(&s)
        }
        Value::Undefined(bytes, _) | Value::Byte(bytes) => {
            let text = if let Some(rest) = bytes.strip_prefix(b"UNICODE\0") {
                decode_utf16(rest, e.little_endian())
            } else if let Some(rest) = bytes
                .strip_prefix(b"ASCII\0\0\0")
                .or_else(|| bytes.strip_prefix(b"\0\0\0\0\0\0\0\0"))
                .or_else(|| bytes.strip_prefix(b"JIS\0\0\0\0\0"))
            {
                String::from_utf8_lossy(rest).into_owned()
            } else {
                String::from_utf8_lossy(bytes).into_owned()
            };
            clean_exif_text(&text)
        }
        _ => None,
    }
}

fn decode_utf16(bytes: &[u8], default_le: bool) -> String {
    let (le, body) = if let Some(rest) = bytes.strip_prefix(&[0xFE, 0xFF]) {
        (false, rest)
    } else if let Some(rest) = bytes.strip_prefix(&[0xFF, 0xFE]) {
        (true, rest)
    } else if bytes.len() >= 2 && bytes[0] == 0 && bytes[1] != 0 {
        (false, bytes)
    } else if bytes.len() >= 2 && bytes[0] != 0 && bytes[1] == 0 {
        (true, bytes)
    } else {
        (default_le, bytes)
    };
    let units: Vec<u16> = body
        .as_chunks::<2>()
        .0
        .iter()
        .map(|&[a, b]| {
            if le {
                u16::from_le_bytes([a, b])
            } else {
                u16::from_be_bytes([a, b])
            }
        })
        .collect();
    String::from_utf16_lossy(&units)
}

/// `2025:06:14 18:42:07` → `2025-06-14 18:42` (`None` for anything else, e.g. the all-zero date
/// some cameras write).
pub(super) fn exif_date(t: &str) -> Option<String> {
    let b = t.as_bytes();
    if b.len() < 16 || b[4] != b':' || b[7] != b':' || b[13] != b':' {
        return None;
    }
    let digits =
        |r: std::ops::Range<usize>| t.get(r).filter(|s| s.bytes().all(|c| c.is_ascii_digit()));
    let (y, m, d, hh, mm) = (
        digits(0..4)?,
        digits(5..7)?,
        digits(8..10)?,
        digits(11..13)?,
        digits(14..16)?,
    );
    (y != "0000").then(|| format!("{y}-{m}-{d} {hh}:{mm}"))
}

/// Latitude and longitude from the GPS IFD (degrees, minutes, seconds + N/S, E/W).
fn gps(e: &Exif) -> Option<(f64, f64)> {
    let dms = |tag: Tag| -> Option<f64> {
        match &e.get_field(tag, In::PRIMARY)?.value {
            Value::Rational(r) if r.len() >= 3 && r.iter().all(|x| x.denom != 0) => {
                Some(r[0].to_f64() + r[1].to_f64() / 60.0 + r[2].to_f64() / 3600.0)
            }
            _ => None,
        }
    };
    let negative = |tag: Tag, neg: u8| -> bool {
        e.get_field(tag, In::PRIMARY)
            .is_some_and(|f| matches!(&f.value, Value::Ascii(v) if v.first().and_then(|s| s.first()) == Some(&neg)))
    };
    let mut lat = dms(Tag::GPSLatitude)?;
    let mut lon = dms(Tag::GPSLongitude)?;
    if negative(Tag::GPSLatitudeRef, b'S') {
        lat = -lat;
    }
    if negative(Tag::GPSLongitudeRef, b'W') {
        lon = -lon;
    }
    (lat.abs() <= 90.0 && lon.abs() <= 180.0).then_some((lat, lon))
}

#[cfg(test)]
#[path = "meta_tests.rs"]
mod tests;
