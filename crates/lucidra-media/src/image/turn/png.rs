// SPDX-License-Identifier: GPL-3.0-or-later
//! A PNG with its pixels turned: the same colours at the same depth (a palette stays a palette),
//! and every other chunk of the file (colour profile, text, dates) as it was.
use std::io::Cursor;

use super::{MAX_PIXELS, Refused};

const SIGNATURE: &[u8] = b"\x89PNG\r\n\x1a\n";

/// The decoded rows as the file packs them.
#[derive(PartialEq)]
struct Pixels {
    w: usize,
    h: usize,
    /// Bits a pixel takes: 1, 2, 4, or whole bytes.
    bits: usize,
    bytes: Vec<u8>,
}

impl Pixels {
    fn line(w: usize, bits: usize) -> usize {
        (w * bits).div_ceil(8)
    }

    fn turned(&self, quarters: u8) -> Pixels {
        let (w, h) = match quarters % 2 {
            1 => (self.h, self.w),
            _ => (self.w, self.h),
        };
        let (from, to) = (Self::line(self.w, self.bits), Self::line(w, self.bits));
        let mut bytes = vec![0u8; to * h];
        for y in 0..h {
            for x in 0..w {
                // the old pixel seen at (x, y)
                let (sx, sy) = match quarters {
                    1 => (y, self.h - 1 - x),
                    2 => (self.w - 1 - x, self.h - 1 - y),
                    3 => (self.w - 1 - y, x),
                    _ => (x, y),
                };
                if self.bits >= 8 {
                    let n = self.bits / 8;
                    let (a, b) = (sy * from + sx * n, y * to + x * n);
                    bytes[b..b + n].copy_from_slice(&self.bytes[a..a + n]);
                } else {
                    // (several pixels in a byte, the first in its highest bits)
                    let mask = (1u8 << self.bits) - 1;
                    let shift = |x: usize| 8 - self.bits - (x * self.bits) % 8;
                    let v = self.bytes[sy * from + sx * self.bits / 8] >> shift(sx) & mask;
                    bytes[y * to + x * self.bits / 8] |= v << shift(x);
                }
            }
        }
        Pixels {
            w,
            h,
            bits: self.bits,
            bytes,
        }
    }
}

struct Read {
    pixels: Pixels,
    color: png::ColorType,
    depth: png::BitDepth,
    palette: Option<Vec<u8>>,
}

fn read(file: &[u8]) -> Result<Read, Refused> {
    let damaged = |_| Refused::Damaged("a PNG that does not decode");
    let limits = png::Limits { bytes: MAX_PIXELS };
    let mut decoder = png::Decoder::new_with_limits(Cursor::new(file), limits);
    decoder.set_transformations(png::Transformations::IDENTITY);
    let mut reader = decoder.read_info().map_err(damaged)?;
    let info = reader.info();
    // (an animation's frames would each need turning)
    if info.animation_control.is_some() {
        return Err(Refused::Unsupported);
    }
    let (w, h) = (info.width as usize, info.height as usize);
    let (color, depth) = (info.color_type, info.bit_depth);
    let palette = info.palette.as_ref().map(|p| p.to_vec());
    let size = reader.output_buffer_size().filter(|n| *n <= MAX_PIXELS);
    let mut bytes = vec![0; size.ok_or(Refused::Unsupported)?];
    reader.next_frame(&mut bytes).map_err(damaged)?;
    let bits = color.samples() * depth as usize;
    bytes.truncate(Pixels::line(w, bits) * h);
    let pixels = Pixels { w, h, bits, bytes };
    Ok(Read {
        pixels,
        color,
        depth,
        palette,
    })
}

/// A chunk's kind, and the whole of it (length, kind, data, check).
type Chunk<'a> = ([u8; 4], &'a [u8]);

fn chunks(file: &[u8]) -> Result<Vec<Chunk<'_>>, Refused> {
    let damaged = Refused::Damaged("a PNG with broken chunks");
    let mut rest = file.strip_prefix(SIGNATURE).ok_or(damaged.clone())?;
    let mut out = Vec::new();
    loop {
        let len = rest
            .first_chunk::<4>()
            .map(|b| u32::from_be_bytes(*b) as usize);
        let whole = len.and_then(|n| rest.get(..n.checked_add(12)?));
        let whole = whole.ok_or(damaged.clone())?;
        let kind = [whole[4], whole[5], whole[6], whole[7]];
        out.push((kind, whole));
        rest = &rest[whole.len()..];
        if &kind == b"IEND" {
            return Ok(out);
        }
    }
}

pub fn turned(file: &[u8], quarters: u8) -> Result<Vec<u8>, Refused> {
    let failed = |_| Refused::Damaged("a PNG that could not be written");
    let old = read(file)?;
    let new = old.pixels.turned(quarters);
    let mut made = Vec::new();
    {
        let mut e = png::Encoder::new(&mut made, new.w as u32, new.h as u32);
        e.set_color(old.color);
        e.set_depth(old.depth);
        if let Some(p) = old.palette {
            e.set_palette(p);
        }
        let mut writer = e.write_header().map_err(failed)?;
        writer.write_image_data(&new.bytes).map_err(failed)?;
        writer.finish().map_err(failed)?;
    }
    // the new header and pixels between the old file's own chunks
    let made = chunks(&made)?;
    let mut out = SIGNATURE.to_vec();
    let mut placed = false;
    for (kind, whole) in chunks(file)? {
        match &kind {
            b"IDAT" if placed => {}
            b"IHDR" | b"IDAT" => {
                placed = &kind == b"IDAT";
                for (_, c) in made.iter().filter(|(k, _)| *k == kind) {
                    out.extend_from_slice(c);
                }
            }
            _ => out.extend_from_slice(whole),
        }
    }
    // (read back: the only copy of someone's picture is about to be replaced)
    match read(&out)?.pixels == new {
        true => Ok(out),
        false => Err(Refused::Damaged("the turned PNG does not match")),
    }
}
