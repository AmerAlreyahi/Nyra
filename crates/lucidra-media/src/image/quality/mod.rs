// SPDX-License-Identifier: GPL-3.0-or-later
//! How much picture there is in a picture (docs/specs/sorting.md, AC-SO-11): 3840 × 2160 pixels
//! say nothing of it when they were enlarged from 960 × 540, or when a hard compression threw the
//! detail away. [`share`] looks at the pixels and says what part of the width is really there.
//!
//! Three things are read from it:
//! * **Detail.** The light in 8 × 8 blocks, as the frequencies it is made of. In a sharp picture
//!   the finest ones carry about as much as the coarse ones (each weighed by its frequency);
//!   enlarging leaves them empty, and a hard compression rounds them to nothing.
//! * **The same at half size**, where a picture enlarged only twice is sharp again and one
//!   enlarged four times is not.
//! * **The grid** of 8 × 8 blocks a hard compression leaves, in the light and in the color.
//!
//! How much there was to keep, and how many bytes the file kept it in, go with them.
//!
//! Only the tiles with something in them count, and the sharpest tenth of them counts on its
//! own: a blurred background, fog or a plain sky says nothing against a picture. Where nearly
//! nothing is textured there is nothing to go by, and the answer is `None`.
//!
//! What the numbers are worth was learned from photos saved well and badly in known ways
//! (`scripts/train-quality.py`, which reads a picture exactly as this does).
// (written by a script, and no number in it is a constant of mathematics)
#[rustfmt::skip]
#[allow(clippy::approx_constant)]
mod model;

use std::path::Path;

use super::{Error, Format, Rgba, decode};

/// Goes up when the same picture may get another answer (what was measured before is forgotten).
pub const VERSION: u32 = 1;

/// Bands of the 8 × 8 transform: 1 (coarse) to 7 (the finest).
const BANDS: usize = 7;
/// A tile is 8 × 8 blocks of 8 × 8 pixels.
const TILE: usize = 64;
/// A tile whose coarse detail is under this is flat: it says nothing.
const TEXTURE: f32 = 40.0;
/// Fewer textured tiles than this say nothing of the whole.
const LEAST_TILES: usize = 20;
/// What the noise of a good picture puts into band `b`, by `b²`.
const NOISE: f32 = 0.15;
/// The numbers read from a picture ([`read`]).
const READ: usize = 19;
/// The pixels looked at each way, in the middle of a larger picture (16 megapixels say enough, and
/// a plane of more would take as much memory as the picture).
const MOST: usize = 4096;
/// The least share told.
const LEAST: f32 = 0.05;
/// The doubt is the picture's: what was learned is off by a half now and then, and a good photo
/// called poor is worse than a poor one let through. Up to the first share the answer stands; from
/// there it rises faster, and from the second on the picture is whole.
const POOR: f32 = 0.3;
const WHOLE: f32 = 0.6;

/// One plane of a picture (light, or a color), in levels.
struct Plane {
    w: usize,
    h: usize,
    px: Vec<f32>,
}

impl Plane {
    /// Half the size, each pixel the mean of four.
    fn half(&self) -> Plane {
        let (w, h) = (self.w / 2, self.h / 2);
        let mut px = Vec::with_capacity(w * h);
        for y in 0..h {
            let top = &self.px[2 * y * self.w..][..2 * w];
            let low = &self.px[(2 * y + 1) * self.w..][..2 * w];
            px.extend(
                top.as_chunks::<2>()
                    .0
                    .iter()
                    .zip(low.as_chunks::<2>().0)
                    .map(|(a, b)| (a[0] + a[1] + b[0] + b[1]) * 0.25),
            );
        }
        Plane { w, h, px }
    }
}

/// [`share`] of the picture in the file `path`, of the width the file claims. `Ok(None)` too for
/// what has no pixels of its own to judge: a drawing (SVG), a camera's RAW, and a GIF, whose 256
/// colors make a texture that is not in the picture. Blocking, and it decodes the whole picture.
pub fn of_file(path: &Path) -> Result<Option<f32>, Error> {
    let told = Format::of_path(path);
    let none = |f| matches!(f, Format::Svg | Format::Raw | Format::Gif);
    if told.is_some_and(none) {
        return Ok(None);
    }
    let src = decode::read(path)?;
    if none(src.format) {
        return Ok(None);
    }
    let header = decode::header(&src)?;
    let claimed = f64::from(header.width) * f64::from(header.height);
    // (what it would have taken as a JPEG: these keep the same picture in fewer bytes)
    let as_jpeg = match src.format {
        Format::WebP => 1.3,
        Format::Heic | Format::Avif | Format::Jxl => 1.5,
        _ => 1.0,
    };
    let bytes = header.file_bytes as f64 * as_jpeg;
    let img = decode::full(&src, &header)?;
    // (a picture too large for one texture is decoded smaller: that much of it is there)
    let shown = img.width.max(img.height) as f32 / header.width.max(header.height).max(1) as f32;
    Ok(share(&img, (bytes / claimed.max(1.0)) as f32).map(|s| s * shown.min(1.0)))
}

/// The part of its width `img` really holds: 1.0 is all of it, 0.25 is a picture enlarged four
/// times (or one that lost as much to its compression). `None`: nearly nothing in it is
/// textured, so there is nothing to tell it by. `bytes`: what its file took for a pixel.
pub fn share(img: &Rgba, bytes: f32) -> Option<f32> {
    read(img, bytes).map(|x| judge(&x))
}

/// The learned answer to the numbers of [`read`].
fn judge(x: &[f32; READ]) -> f32 {
    let dot = |w: &[f32], x: &[f32]| w.iter().zip(x).map(|(w, x)| w * x).sum::<f32>();
    let mut cells = [0.0; model::CELLS.len()];
    for ((cell, w), at) in cells.iter_mut().zip(&model::CELLS).zip(&model::CELL_AT) {
        *cell = (dot(w, x) + at).tanh();
    }
    let share = (dot(&model::OUT, &cells) + model::OUT_AT).exp2();
    doubt(share).clamp(LEAST, 1.0)
}

fn doubt(share: f32) -> f32 {
    if share <= POOR {
        return share;
    }
    POOR * (share / POOR).powf(POOR.recip().log2() / (WHOLE / POOR).log2())
}

/// What is read from a picture: bands 3 to 7 of its sharpest tenth, of its middle, of its
/// sharpest tenth at half size; then the grid in the light and in the color, how much its
/// textured tiles have in them, and the bytes of a pixel.
fn read(img: &Rgba, bytes: f32) -> Option<[f32; READ]> {
    let light = plane(img, |[r, g, b]| 0.299 * r + 0.587 * g + 0.114 * b);
    let Detail {
        tiles,
        sharpest,
        middle,
        much,
    } = detail(&light)?;
    if tiles < LEAST_TILES {
        return None;
    }
    // (too little left to read at half size: it passes for sharp)
    let small = detail(&light.half()).map_or([(1.0f32 + 0.003).log10(); 5], |d| d.sharpest);
    let mut out = [0.0; READ];
    let fine = sharpest.iter().chain(&middle).chain(&small);
    for (to, from) in out.iter_mut().zip(fine) {
        *to = *from;
    }
    out[15] = grid(&light);
    drop(light);
    let blue = plane(img, |[r, g, b]| {
        0.564 * (b - (0.299 * r + 0.587 * g + 0.114 * b))
    })
    .half();
    let red = plane(img, |[r, g, b]| {
        0.713 * (r - (0.299 * r + 0.587 * g + 0.114 * b))
    })
    .half();
    out[16] = grid(&blue).max(grid(&red));
    out[17] = much;
    out[18] = bytes.clamp(0.005, 0.5).log2();
    Some(out)
}

/// One number for each pixel of `img` (of its middle, when it is larger than [`MOST`]).
fn plane(img: &Rgba, of: impl Fn([f32; 3]) -> f32) -> Plane {
    let (width, height) = (img.width as usize, img.height as usize);
    let (w, h) = (width.min(MOST), height.min(MOST));
    // (whole blocks left out, so those of the file stay where they are)
    let (left, top) = ((width - w) / 16 * 8, (height - h) / 16 * 8);
    let mut px = Vec::with_capacity(w * h);
    for row in img.pixels.chunks_exact(width.max(1) * 4).skip(top).take(h) {
        px.extend(
            row[left * 4..][..w * 4]
                .as_chunks::<4>()
                .0
                .iter()
                .map(|p| of([f32::from(p[0]), f32::from(p[1]), f32::from(p[2])])),
        );
    }
    Plane { w, h, px }
}

/// The 8 × 8 cosine transform's rows.
fn cosines() -> [[f32; 8]; 8] {
    std::array::from_fn(|k| {
        std::array::from_fn(|n| {
            let c = ((2 * n + 1) as f32 * k as f32 * std::f32::consts::PI / 16.0).cos();
            c * if k == 0 { 0.125f32.sqrt() } else { 0.5 }
        })
    })
}

/// What the textured tiles of a plane say (logarithms, but for their number).
struct Detail {
    tiles: usize,
    /// Bands 3 to 7 against the coarse detail, at the sharpest tenth of the tiles.
    sharpest: [f32; 5],
    /// The same at their middle.
    middle: [f32; 5],
    /// The coarse detail of the middle tile.
    much: f32,
}

/// `None`: too few tiles are textured.
fn detail(p: &Plane) -> Option<Detail> {
    let cos = cosines();
    let (across, down) = (p.w / TILE, p.h / TILE);
    let mut kept: [Vec<f32>; 5] = Default::default();
    let mut coarse_ones = Vec::new();
    for ty in 0..down {
        for tx in 0..across {
            let mut power = [0.0f32; BANDS];
            for by in 0..8 {
                for bx in 0..8 {
                    let at = (ty * TILE + by * 8) * p.w + tx * TILE + bx * 8;
                    block(&cos, &p.px[at..], p.w, &mut power);
                }
            }
            for (b, e) in (1u8..).zip(power.iter_mut()) {
                let b = f32::from(b);
                // (the mean of its 2b + 1 cells over the tile's 64 blocks)
                *e = (*e / (64.0 * (2.0 * b + 1.0)) - NOISE) * b * b;
            }
            let coarse = (power[0] + power[1]) / 2.0;
            if coarse > TEXTURE {
                coarse_ones.push(coarse);
                for (to, e) in kept.iter_mut().zip(&power[2..]) {
                    to.push((e / coarse).max(0.0));
                }
            }
        }
    }
    let tiles = coarse_ones.len();
    if tiles < LEAST_TILES / 2 {
        return None;
    }
    let (mut sharpest, mut middle) = ([0.0; 5], [0.0; 5]);
    for ((values, sharp), mid) in kept.iter_mut().zip(&mut sharpest).zip(&mut middle) {
        values.sort_unstable_by(f32::total_cmp);
        *sharp = (at_share(values, 0.9) + 0.003).log10();
        *mid = (at_share(values, 0.5) + 0.003).log10();
    }
    coarse_ones.sort_unstable_by(f32::total_cmp);
    Some(Detail {
        tiles,
        sharpest,
        middle,
        much: at_share(&coarse_ones, 0.5).log10(),
    })
}

/// Adds one block's power to its bands: the squares of the cells whose higher frequency is the
/// band's.
fn block(cos: &[[f32; 8]; 8], px: &[f32], stride: usize, power: &mut [f32; BANDS]) {
    // columns first: each row of `half` is one frequency down the block
    let mut half = [[0.0f32; 8]; 8];
    for (y, c) in (0..8).map(|y| (y, &px[y * stride..][..8])) {
        for (row, cos) in half.iter_mut().zip(cos) {
            for (to, v) in row.iter_mut().zip(c) {
                *to += cos[y] * v;
            }
        }
    }
    for (v, row) in half.iter().enumerate() {
        let mut cells = [0.0f32; 8];
        for (x, value) in row.iter().enumerate() {
            for (cell, cos) in cells.iter_mut().zip(cos) {
                *cell += cos[x] * value;
            }
        }
        for (u, cell) in cells.iter().enumerate() {
            if let Some(band) = u.max(v).checked_sub(1) {
                power[band] += cell * cell;
            }
        }
    }
}

/// The value `share` of the way through `sorted`, between two where it falls between them.
fn at_share(sorted: &[f32], share: f32) -> f32 {
    let at = share * (sorted.len().saturating_sub(1)) as f32;
    let (low, part) = (at as usize, at.fract());
    let a = sorted.get(low).copied().unwrap_or_default();
    let b = sorted.get(low + 1).copied().unwrap_or(a);
    a + (b - a) * part
}

/// How high the steps of an 8-pixel grid stand out (the root of it, in levels), in the
/// direction that shows them less: a fence or a page of text makes one in one direction only.
fn grid(p: &Plane) -> f32 {
    if p.w < TILE || p.h < TILE {
        return 0.0;
    }
    // each boundary between two pixels: its step beyond its neighbours', capped so that a real
    // edge counts no more than a block's
    let over =
        |before: f32, step: f32, after: f32| (step - (before + after) / 2.0).clamp(-4.0, 4.0);
    let mut across = vec![0.0f32; p.w - 3];
    for row in p.px.chunks_exact(p.w) {
        for (to, v) in across.iter_mut().zip(row.windows(4)) {
            *to += over(
                (v[1] - v[0]).abs(),
                (v[2] - v[1]).abs(),
                (v[3] - v[2]).abs(),
            );
        }
    }
    let row = |y: usize| &p.px[y * p.w..][..p.w];
    let down: Vec<f32> = (0..p.h - 3)
        .map(|y| {
            let rows = row(y)
                .iter()
                .zip(row(y + 1))
                .zip(row(y + 2))
                .zip(row(y + 3));
            rows.map(|(((a, b), c), d)| over((b - a).abs(), (c - b).abs(), (d - c).abs()))
                .sum()
        })
        .collect();
    let (across, down) = (comb(&across, p.h), comb(&down, p.w));
    across.min(down).sqrt()
}

/// The height of a step that comes back every 8 places in `sums` (each the sum of `of` values).
/// Such a comb holds the frequency 1/8 and its third alike; a picture enlarged twice or four
/// times makes patterns of its own, which hold only one of them.
fn comb(sums: &[f32], of: usize) -> f32 {
    let n = sums.len() as f64;
    let mean = sums.iter().map(|s| f64::from(*s)).sum::<f64>() / n;
    let at = |f: f64| {
        let (mut re, mut im) = (0.0, 0.0);
        for (x, s) in (0u32..).zip(sums) {
            let (sin, cos) = (std::f64::consts::TAU * f * f64::from(x)).sin_cos();
            re += (f64::from(*s) - mean) * cos;
            im += (f64::from(*s) - mean) * sin;
        }
        2.0 * re.hypot(im) / n / of as f64
    };
    let mut around = [-12.0, -9.0, -6.0, 6.0, 9.0, 12.0].map(|d| at(0.125 + d / n));
    around.sort_unstable_by(f64::total_cmp);
    let floor = (around[2] + around[3]) / 2.0;
    ((at(0.125).min(at(0.375)) - floor).max(0.0) * 4.0) as f32
}

#[cfg(test)]
#[path = "tests.rs"]
mod tests;
