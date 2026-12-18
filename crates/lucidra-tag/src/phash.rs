// SPDX-License-Identifier: GPL-3.0-or-later
//! The 64-bit perceptual hash of a picture (DCT of a 32 × 32 grey version, the 8 × 8 lowest
//! frequencies against their median), and the distance between two. A re-saved photo with new
//! EXIF hashes the same; a crop does not (ADR 0024 §10, AC-TAG-6d).
use std::sync::OnceLock;

const N: usize = 32;
const LOW: usize = 8;

/// Hashes within this many differing bits are the same picture.
pub const SAME_WITHIN: u32 = 4;

/// Differing bits between two hashes.
pub fn distance(a: u64, b: u64) -> u32 {
    (a ^ b).count_ones()
}

fn cos_table() -> &'static [[f32; N]; LOW] {
    static T: OnceLock<[[f32; N]; LOW]> = OnceLock::new();
    T.get_or_init(|| {
        let mut t = [[0.0; N]; LOW];
        for (k, row) in t.iter_mut().enumerate() {
            for (n, v) in row.iter_mut().enumerate() {
                *v = (std::f32::consts::PI * (2 * n + 1) as f32 * k as f32 / (2 * N) as f32).cos();
            }
        }
        t
    })
}

/// The grey 32 × 32 version of an RGBA picture, each cell the mean of the pixels it covers.
fn grey32(rgba: &[u8], w: usize, h: usize) -> [[f32; N]; N] {
    let mut out = [[0.0; N]; N];
    if w == 0 || h == 0 || rgba.len() < w * h * 4 {
        return out;
    }
    for (y, row) in out.iter_mut().enumerate() {
        let (y0, y1) = (y * h / N, ((y + 1) * h / N).max(y * h / N + 1).min(h));
        for (x, cell) in row.iter_mut().enumerate() {
            let (x0, x1) = (x * w / N, ((x + 1) * w / N).max(x * w / N + 1).min(w));
            let mut sum = 0.0f32;
            for yy in y0..y1 {
                for px in rgba[(yy * w + x0) * 4..(yy * w + x1) * 4]
                    .as_chunks::<4>()
                    .0
                {
                    sum += 0.299 * f32::from(px[0])
                        + 0.587 * f32::from(px[1])
                        + 0.114 * f32::from(px[2]);
                }
            }
            *cell = sum / ((y1 - y0) * (x1 - x0)) as f32;
        }
    }
    out
}

/// The hash of an RGBA picture of `w` × `h`.
pub fn hash(rgba: &[u8], w: u32, h: u32) -> u64 {
    let g = grey32(rgba, w as usize, h as usize);
    let c = cos_table();
    // rows: DCT along x for the low columns
    let mut tmp = [[0.0f32; LOW]; N];
    for (y, row) in g.iter().enumerate() {
        for (k, ck) in c.iter().enumerate() {
            tmp[y][k] = row.iter().zip(ck).map(|(v, c)| v * c).sum();
        }
    }
    let mut low = [0.0f32; LOW * LOW];
    for k in 0..LOW {
        for (l, cl) in c.iter().enumerate() {
            low[l * LOW + k] = (0..N).map(|y| tmp[y][k] * cl[y]).sum();
        }
    }
    // the median without the DC term
    let mut sorted: Vec<f32> = low[1..].to_vec();
    sorted.sort_by(f32::total_cmp);
    let median = sorted[sorted.len() / 2];
    low.iter()
        .enumerate()
        .fold(0u64, |h, (i, v)| h | (u64::from(*v > median) << i))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn picture(w: u32, h: u32, f: impl Fn(u32, u32) -> u8) -> Vec<u8> {
        let mut v = Vec::new();
        for y in 0..h {
            for x in 0..w {
                let g = f(x, y);
                v.extend_from_slice(&[g, g, g, 255]);
            }
        }
        v
    }

    #[test]
    fn the_same_picture_hashes_the_same_and_a_different_one_does_not() {
        let a = picture(64, 48, |x, y| ((x * 4 + y) % 256) as u8);
        let again = picture(64, 48, |x, y| ((x * 4 + y) % 256) as u8);
        assert_eq!(hash(&a, 64, 48), hash(&again, 64, 48));
        // a slight brightness shift stays within the same-picture distance
        let lit = picture(64, 48, |x, y| (((x * 4 + y) % 256) as u8).saturating_add(3));
        assert!(distance(hash(&a, 64, 48), hash(&lit, 64, 48)) <= SAME_WITHIN);
        let other = picture(
            64,
            48,
            |x, y| if (x / 8 + y / 8) % 2 == 0 { 0 } else { 255 },
        );
        assert!(distance(hash(&a, 64, 48), hash(&other, 64, 48)) > SAME_WITHIN);
        // junk and empty input never panic
        let _ = hash(&[], 0, 0);
        let _ = hash(&[1, 2, 3], 10, 10);
    }
}
