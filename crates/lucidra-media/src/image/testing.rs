// SPDX-License-Identifier: GPL-3.0-or-later
//! Tiny test images generated in the test (never committed media, AGENTS.md): encoders for every
//! format `image` writes, an EXIF writer (orientation, the embedded thumbnail, camera, GPS) and
//! two fixed byte strings for the formats nothing here encodes (JXL, AVIF; made once with `cjxl`
//! and ffmpeg's libaom from the same 8 × 6 two-colour picture). Only with the `testing` feature or
//! in tests.
use std::io::Cursor;

/// The 8 × 6 fixture: the left half `LEFT`, the right half `RIGHT`.
pub const LEFT: [u8; 3] = [0xc8, 0x64, 0x32];
pub const RIGHT: [u8; 3] = [0x32, 0x64, 0xc8];

/// `cjxl q.png q.jxl -d 0` of the 8 × 6 fixture (lossless).
pub const JXL_8X6: [u8; 42] = [
    0xff, 0x0a, 0x28, 0x30, 0x10, 0x50, 0x5c, 0x08, 0x08, 0x02, 0x01, 0x00, 0x70, 0x00, 0x4b, 0x18,
    0x8b, 0x15, 0xc2, 0x09, 0x32, 0x6f, 0x1d, 0xea, 0x17, 0x08, 0x01, 0xa0, 0xe4, 0xb3, 0x74, 0xd8,
    0x71, 0xfa, 0x5d, 0x0f, 0x02, 0x00, 0x00, 0x00, 0x00, 0x00,
];

/// `ffmpeg -i q.png -c:v libaom-av1 -still-picture 1 -pix_fmt yuv444p -crf 0 q.avif`.
pub const AVIF_8X6: [u8; 328] = [
    0x00, 0x00, 0x00, 0x20, 0x66, 0x74, 0x79, 0x70, 0x61, 0x76, 0x69, 0x66, 0x00, 0x00, 0x00, 0x00,
    0x61, 0x76, 0x69, 0x66, 0x6d, 0x69, 0x66, 0x31, 0x6d, 0x69, 0x61, 0x66, 0x4d, 0x41, 0x31, 0x41,
    0x00, 0x00, 0x00, 0xf9, 0x6d, 0x65, 0x74, 0x61, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x2f,
    0x68, 0x64, 0x6c, 0x72, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x70, 0x69, 0x63, 0x74,
    0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x50, 0x69, 0x63, 0x74,
    0x75, 0x72, 0x65, 0x48, 0x61, 0x6e, 0x64, 0x6c, 0x65, 0x72, 0x00, 0x00, 0x00, 0x00, 0x0e, 0x70,
    0x69, 0x74, 0x6d, 0x00, 0x00, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x1e, 0x69, 0x6c, 0x6f,
    0x63, 0x00, 0x00, 0x00, 0x00, 0x44, 0x00, 0x00, 0x01, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x00,
    0x00, 0x01, 0x21, 0x00, 0x00, 0x00, 0x27, 0x00, 0x00, 0x00, 0x28, 0x69, 0x69, 0x6e, 0x66, 0x00,
    0x00, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x1a, 0x69, 0x6e, 0x66, 0x65, 0x02, 0x00, 0x00,
    0x00, 0x00, 0x01, 0x00, 0x00, 0x61, 0x76, 0x30, 0x31, 0x43, 0x6f, 0x6c, 0x6f, 0x72, 0x00, 0x00,
    0x00, 0x00, 0x6a, 0x69, 0x70, 0x72, 0x70, 0x00, 0x00, 0x00, 0x4b, 0x69, 0x70, 0x63, 0x6f, 0x00,
    0x00, 0x00, 0x14, 0x69, 0x73, 0x70, 0x65, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x08, 0x00,
    0x00, 0x00, 0x06, 0x00, 0x00, 0x00, 0x10, 0x70, 0x69, 0x78, 0x69, 0x00, 0x00, 0x00, 0x00, 0x03,
    0x08, 0x08, 0x08, 0x00, 0x00, 0x00, 0x0c, 0x61, 0x76, 0x31, 0x43, 0x81, 0x20, 0x00, 0x00, 0x00,
    0x00, 0x00, 0x13, 0x63, 0x6f, 0x6c, 0x72, 0x6e, 0x63, 0x6c, 0x78, 0x00, 0x01, 0x00, 0x02, 0x00,
    0x02, 0x00, 0x00, 0x00, 0x00, 0x17, 0x69, 0x70, 0x6d, 0x61, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x00, 0x01, 0x00, 0x01, 0x04, 0x01, 0x02, 0x83, 0x04, 0x00, 0x00, 0x00, 0x2f, 0x6d, 0x64, 0x61,
    0x74, 0x0a, 0x08, 0x38, 0x08, 0xbd, 0x6d, 0x01, 0x02, 0x02, 0x10, 0x32, 0x1b, 0x10, 0x00, 0x00,
    0x47, 0xa4, 0x45, 0xa9, 0xed, 0xe0, 0x32, 0xa4, 0xb9, 0xb3, 0x89, 0x0b, 0xc3, 0x1d, 0x00, 0xa0,
    0x7e, 0xd9, 0xf8, 0x8a, 0xbc, 0xfa, 0x20, 0x85,
];

/// A `w × h` RGBA picture: the left half `LEFT`, the right half `RIGHT`, the bottom-right
/// quarter half-transparent when `alpha`.
pub fn halves(w: u32, h: u32, alpha: bool) -> Vec<u8> {
    let mut px = Vec::with_capacity((w * h * 4) as usize);
    for y in 0..h {
        for x in 0..w {
            let c = if x < w / 2 { LEFT } else { RIGHT };
            let a = if alpha && x >= w / 2 && y >= h / 2 {
                128
            } else {
                255
            };
            px.extend_from_slice(&[c[0], c[1], c[2], a]);
        }
    }
    px
}

/// A picture with four coloured quarters (top-left red, top-right green, bottom-left blue,
/// bottom-right white): what the orientation tests turn.
pub fn quarters(w: u32, h: u32) -> Vec<u8> {
    let mut px = Vec::with_capacity((w * h * 4) as usize);
    for y in 0..h {
        for x in 0..w {
            let c = match (x < w / 2, y < h / 2) {
                (true, true) => [255, 0, 0],
                (false, true) => [0, 255, 0],
                (true, false) => [0, 0, 255],
                (false, false) => [255, 255, 255],
            };
            px.extend_from_slice(&[c[0], c[1], c[2], 255]);
        }
    }
    px
}

/// `rgba` (`w × h`) encoded as `format` by `image`'s own encoders (lossless where it can).
pub fn encode(rgba: &[u8], w: u32, h: u32, format: image::ImageFormat) -> Vec<u8> {
    let img = image::RgbaImage::from_raw(w, h, rgba.to_vec()).expect("size");
    let mut out = Cursor::new(Vec::new());
    match format {
        // JPEG and the formats without alpha get RGB
        image::ImageFormat::Jpeg => image::DynamicImage::ImageRgba8(img)
            .into_rgb8()
            .write_to(&mut out, format),
        _ => img.write_to(&mut out, format),
    }
    .expect("encode");
    out.into_inner()
}

/// `rgba` (`w × h`) as a JPEG (a photo-like picture makes a realistic decode, unlike a flat one).
pub fn jpeg_of(rgba: &[u8], w: u32, h: u32) -> Vec<u8> {
    encode(rgba, w, h, image::ImageFormat::Jpeg)
}

/// A JPEG of one colour.
pub fn solid_jpeg(w: u32, h: u32, rgb: [u8; 3]) -> Vec<u8> {
    let px: Vec<u8> = (0..w * h)
        .flat_map(|_| [rgb[0], rgb[1], rgb[2], 255])
        .collect();
    encode(&px, w, h, image::ImageFormat::Jpeg)
}

/// One EXIF field to write.
#[derive(Debug, Clone, Copy)]
pub enum ExifEntry<'a> {
    Ascii(u16, &'a str),
    Short(u16, u16),
    Long(u16, u32),
    Rational(u16, &'a [(u32, u32)]),
}

impl ExifEntry<'_> {
    fn tag(&self) -> u16 {
        match *self {
            ExifEntry::Ascii(t, _)
            | ExifEntry::Short(t, _)
            | ExifEntry::Long(t, _)
            | ExifEntry::Rational(t, _) => t,
        }
    }

    /// (type, count, value bytes little-endian)
    fn encoded(&self) -> (u16, u32, Vec<u8>) {
        match *self {
            ExifEntry::Ascii(_, s) => {
                let mut b = s.as_bytes().to_vec();
                b.push(0);
                (2, b.len() as u32, b)
            }
            ExifEntry::Short(_, v) => (3, 1, v.to_le_bytes().to_vec()),
            ExifEntry::Long(_, v) => (4, 1, v.to_le_bytes().to_vec()),
            ExifEntry::Rational(_, r) => (
                5,
                r.len() as u32,
                r.iter()
                    .flat_map(|(n, d)| n.to_le_bytes().into_iter().chain(d.to_le_bytes()))
                    .collect(),
            ),
        }
    }
}

/// An IFD's size in bytes (table + its out-of-line values).
fn ifd_len(entries: &[ExifEntry]) -> usize {
    2 + 12 * entries.len()
        + 4
        + entries
            .iter()
            .map(|e| e.encoded().2.len())
            .filter(|&n| n > 4)
            .map(|n| n + n % 2)
            .sum::<usize>()
}

/// Writes the IFD that starts at TIFF offset `at`.
fn write_ifd(out: &mut Vec<u8>, entries: &[ExifEntry], at: usize, next: u32) {
    let mut entries = entries.to_vec();
    entries.sort_by_key(ExifEntry::tag);
    let mut data = Vec::new();
    let data_at = at + 2 + 12 * entries.len() + 4;
    out.extend_from_slice(&(entries.len() as u16).to_le_bytes());
    for e in &entries {
        let (ty, count, bytes) = e.encoded();
        out.extend_from_slice(&e.tag().to_le_bytes());
        out.extend_from_slice(&ty.to_le_bytes());
        out.extend_from_slice(&count.to_le_bytes());
        if bytes.len() <= 4 {
            let mut v = bytes.clone();
            v.resize(4, 0);
            out.extend_from_slice(&v);
        } else {
            out.extend_from_slice(&((data_at + data.len()) as u32).to_le_bytes());
            data.extend_from_slice(&bytes);
            if data.len() % 2 == 1 {
                data.push(0);
            }
        }
    }
    out.extend_from_slice(&next.to_le_bytes());
    out.extend_from_slice(&data);
}

/// `jpeg` with an EXIF APP1 segment right after SOI: IFD0 `ifd0` (+ `orientation`), the Exif
/// sub-IFD `exif`, the GPS IFD `gps`, and IFD1 with `thumbnail` (a JPEG) when given.
pub fn jpeg_with_exif(
    jpeg: &[u8],
    ifd0: &[ExifEntry],
    exif: &[ExifEntry],
    gps: &[ExifEntry],
    orientation: Option<u16>,
    thumbnail: Option<&[u8]>,
) -> Vec<u8> {
    let mut zero: Vec<ExifEntry> = ifd0.to_vec();
    if let Some(o) = orientation {
        zero.push(ExifEntry::Short(0x0112, o));
    }
    // pointers get their values once the layout is known (same size either way)
    let with_pointers = |zero: &mut Vec<ExifEntry>, exif_at: u32, gps_at: u32| {
        zero.retain(|e| e.tag() != 0x8769 && e.tag() != 0x8825);
        if !exif.is_empty() {
            zero.push(ExifEntry::Long(0x8769, exif_at));
        }
        if !gps.is_empty() {
            zero.push(ExifEntry::Long(0x8825, gps_at));
        }
    };
    with_pointers(&mut zero, 0, 0);
    let zero_at = 8;
    let exif_at = zero_at + ifd_len(&zero);
    let gps_at = exif_at + if exif.is_empty() { 0 } else { ifd_len(exif) };
    let one_at = gps_at + if gps.is_empty() { 0 } else { ifd_len(gps) };
    with_pointers(&mut zero, exif_at as u32, gps_at as u32);
    let one: Vec<ExifEntry> = match thumbnail {
        Some(t) => {
            let thumb_at = one_at + ifd_len(&[ExifEntry::Short(0x0103, 6); 3]);
            vec![
                ExifEntry::Short(0x0103, 6),
                ExifEntry::Long(0x0201, thumb_at as u32),
                ExifEntry::Long(0x0202, t.len() as u32),
            ]
        }
        None => Vec::new(),
    };
    let mut tiff = b"II\x2a\x00\x08\x00\x00\x00".to_vec();
    let next = if one.is_empty() { 0 } else { one_at as u32 };
    write_ifd(&mut tiff, &zero, zero_at, next);
    if !exif.is_empty() {
        write_ifd(&mut tiff, exif, exif_at, 0);
    }
    if !gps.is_empty() {
        write_ifd(&mut tiff, gps, gps_at, 0);
    }
    if let Some(t) = thumbnail {
        write_ifd(&mut tiff, &one, one_at, 0);
        tiff.extend_from_slice(t);
    }
    let mut payload = b"Exif\0\0".to_vec();
    payload.extend_from_slice(&tiff);
    let len = u16::try_from(payload.len() + 2).expect("APP1 fits in 64 KB");
    let mut out = jpeg[..2].to_vec(); // SOI
    out.extend_from_slice(&[0xFF, 0xE1]);
    out.extend_from_slice(&len.to_be_bytes());
    out.extend_from_slice(&payload);
    out.extend_from_slice(&jpeg[2..]);
    out
}

/// The mean RGB of the pixels in `rect` (x, y, w, h) of an RGBA image `w` wide.
pub fn mean(px: &[u8], width: u32, rect: (u32, u32, u32, u32)) -> [u8; 3] {
    let (x0, y0, rw, rh) = rect;
    let mut sum = [0u64; 3];
    for y in y0..y0 + rh {
        for x in x0..x0 + rw {
            let at = ((y * width + x) * 4) as usize;
            for c in 0..3 {
                sum[c] += u64::from(px[at + c]);
            }
        }
    }
    let n = u64::from(rw * rh).max(1);
    sum.map(|s| (s / n) as u8)
}

/// `a` and `b` are within `tolerance` per channel (lossy formats).
pub fn near(a: [u8; 3], b: [u8; 3], tolerance: u8) -> bool {
    a.iter().zip(b).all(|(x, y)| x.abs_diff(y) <= tolerance)
}
