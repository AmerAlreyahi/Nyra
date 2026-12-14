// SPDX-License-Identifier: GPL-3.0-or-later
//! A Lanczos-3 reducer that streams (the wallpaper copy's last step, docs/specs/wallpaper.md): the
//! `image` crate's resize keeps a whole f32 intermediate (245 MB for 24 MP -> 4K), the library's
//! `halve_to` is an area average that aliases near 1:1 (a zone plate lost 2.8 dB against Lanczos,
//! moire on fabric and grilles). This one holds a few rows at a time and splits the output rows over
//! the machine's cores; the scratch is a few hundred KB per thread.
use super::decode::Rgba;

const SUPPORT: f32 = 3.0;

fn lanczos(x: f32) -> f32 {
    if x.abs() >= SUPPORT {
        return 0.0;
    }
    if x.abs() < 1e-6 {
        return 1.0;
    }
    let p = std::f32::consts::PI * x;
    SUPPORT * p.sin() * (p / SUPPORT).sin() / (p * p)
}

/// For each of `out` samples: the first source index and its weights (they sum to 1).
fn weights(src: u32, out: u32) -> Vec<(usize, Vec<f32>)> {
    let scale = src as f32 / out as f32;
    let spread = scale.max(1.0);
    (0..out)
        .map(|i| {
            let centre = (i as f32 + 0.5) * scale;
            let first = ((centre - SUPPORT * spread).floor().max(0.0)) as usize;
            let last = (((centre + SUPPORT * spread).ceil()) as usize).min(src as usize);
            let mut w: Vec<f32> = (first..last)
                .map(|j| lanczos((j as f32 + 0.5 - centre) / spread))
                .collect();
            let sum: f32 = w.iter().sum();
            w.iter_mut().for_each(|v| *v /= sum);
            (first, w)
        })
        .collect()
}

/// `src` (opaque or not: all four channels are filtered alike) reduced to `w x h`.
pub fn reduce(src: &Rgba, w: u32, h: u32) -> Rgba {
    let across = weights(src.width, w);
    let down = weights(src.height, h);
    let (sw, ow) = (src.width as usize, w as usize);
    let mut pixels = vec![0u8; ow * h as usize * 4];
    let threads = std::thread::available_parallelism().map_or(1, |n| n.get().min(8));
    let band = (h as usize).div_ceil(threads).max(1);
    std::thread::scope(|s| {
        for (k, chunk) in pixels.chunks_mut(band * ow * 4).enumerate() {
            let (across, down) = (&across, &down);
            s.spawn(move || {
                // the source rows already filtered across, oldest first
                let mut rows: std::collections::VecDeque<(usize, Vec<f32>)> = Default::default();
                for (r, line) in chunk.chunks_mut(ow * 4).enumerate() {
                    let (first, wy) = &down[k * band + r];
                    while rows.front().is_some_and(|(y, _)| y < first) {
                        rows.pop_front();
                    }
                    let mut next = rows.back().map_or(*first, |(y, _)| y + 1);
                    while next < first + wy.len() {
                        let src_row = &src.pixels[next * sw * 4..][..sw * 4];
                        let mut row = vec![0f32; ow * 4];
                        for (x, (x0, wx)) in across.iter().enumerate() {
                            let mut acc = [0f32; 4];
                            for (j, wj) in wx.iter().enumerate() {
                                let p = &src_row[(x0 + j) * 4..][..4];
                                for c in 0..4 {
                                    acc[c] += f32::from(p[c]) * wj;
                                }
                            }
                            row[x * 4..][..4].copy_from_slice(&acc);
                        }
                        rows.push_back((next, row));
                        next += 1;
                    }
                    let mut acc = vec![0f32; ow * 4];
                    for (j, wj) in wy.iter().enumerate() {
                        let (_, row) = &rows[first + j - rows[0].0];
                        for (a, v) in acc.iter_mut().zip(row) {
                            *a += v * wj;
                        }
                    }
                    for (o, a) in line.iter_mut().zip(&acc) {
                        *o = a.round().clamp(0.0, 255.0) as u8;
                    }
                }
            });
        }
    });
    Rgba {
        width: w,
        height: h,
        pixels,
    }
}

#[cfg(test)]
#[path = "resample_tests.rs"]
pub(crate) mod tests;
