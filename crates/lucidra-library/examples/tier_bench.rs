// SPDX-License-Identifier: GPL-3.0-or-later
//! AC-TT-5 measurements (docs/perf.md "Library — thumbnail tiers"): the time to make each tier of
//! a 24 MP JPEG (read + decode + fit + encode), what the app's side of a 1080p film's grab costs
//! at each tier (the grab's own time, libmpv, does not depend on the tier), a cached tier's decode
//! time, and the cache's bytes per 1,000 items per tier.
//!
//! `cargo run --release -p lucidra-library --example tier_bench -- <scratch dir>`
use std::path::PathBuf;
use std::time::Instant;

use image::ImageEncoder;
use lucidra_media::image::{Ticket, thumb};

/// A camera-like JPEG: gradients with grain (the same generator as `thumb_bench`).
fn photo(w: u32, h: u32, seed: u32) -> Vec<u8> {
    let mut px = Vec::with_capacity((w * h * 3) as usize);
    let mut x = seed.wrapping_mul(2_654_435_761);
    for y in 0..h {
        for i in 0..w {
            x ^= x << 13;
            x ^= x >> 17;
            x ^= x << 5;
            let n = (x & 31) as u8;
            let g = ((i * 255 / w) as u8).wrapping_add((seed * 40) as u8);
            let b = (y * 255 / h) as u8;
            // (a coarse checker gives edges at every scale, as real detail does)
            let edge = if (i / 48 + y / 48) % 2 == 0 { 24 } else { 0 };
            px.extend_from_slice(&[
                g.saturating_add(n).saturating_add(edge),
                b.saturating_add(n / 2),
                128u8.saturating_add(n),
            ]);
        }
    }
    let mut out = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 90)
        .write_image(&px, w, h, image::ExtendedColorType::Rgb8)
        .unwrap();
    out
}

/// The median of `n` runs of `f`, in ms.
fn median(n: usize, mut f: impl FnMut()) -> f64 {
    let mut t: Vec<f64> = (0..n)
        .map(|_| {
            let s = Instant::now();
            f();
            s.elapsed().as_secs_f64() * 1e3
        })
        .collect();
    t.sort_by(f64::total_cmp);
    t[n / 2]
}

fn main() {
    let dir = PathBuf::from(
        std::env::args()
            .nth(1)
            .unwrap_or_else(|| "/tmp/lucidra-tiers".into()),
    );
    std::fs::create_dir_all(&dir).unwrap();
    let jpg = dir.join("p.jpg");
    std::fs::write(&jpg, photo(6000, 4000, 1)).unwrap();
    let frame = photo(1920, 1080, 2);
    println!(
        "source: 6000 x 4000 JPEG q90 ({:.1} MB); film frame 1920 x 1080 JPEG ({:.0} KB)",
        std::fs::metadata(&jpg).unwrap().len() as f64 / 1e6,
        frame.len() as f64 / 1e3
    );
    for side in thumb::TIERS {
        let mut made = None;
        let photo_ms = median(7, || {
            let t = thumb::make_at(&jpg, &Ticket::new(), side, |_| {}).unwrap();
            made = Some((thumb::encode(&t).unwrap(), t.width, t.height));
        });
        let (bytes, w, h) = made.unwrap();
        let decode_ms = median(50, || {
            thumb::decode_cached_at(&bytes, side).unwrap();
        });
        let mut film = None;
        let film_ms = median(7, || {
            let t = thumb::from_bytes_fit(frame.clone(), side).unwrap();
            film = Some(thumb::encode(&t).unwrap());
        });
        let film_bytes = film.unwrap().len();
        println!(
            "PERF tier={side} photo={w}x{h} make_ms={photo_ms:.1} cached_decode_ms={decode_ms:.2} \
             photo_bytes={} per_1000_MB={:.1} film_app_side_ms={film_ms:.1} film_bytes={film_bytes} \
             film_per_1000_MB={:.1} texture_MB={:.2}",
            bytes.len(),
            bytes.len() as f64 * 1000.0 / 1e6,
            film_bytes as f64 * 1000.0 / 1e6,
            (w * h * 4) as f64 / 1e6,
        );
    }
    let _ = std::fs::remove_dir_all(&dir);
}
