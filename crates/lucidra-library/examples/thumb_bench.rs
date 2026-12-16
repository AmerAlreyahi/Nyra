// SPDX-License-Identifier: GPL-3.0-or-later
//! AC-LIB-6 measurements (docs/perf.md "Library — thumbnails"): 24 MP camera-like JPEGs (noise
//! and gradients, ~6 MB) turned into 320 px thumbnails through the Viewer's pipeline, on 1 and on
//! 3 threads; the cache's bytes per thumbnail for JPEG q80 (chosen), QOI, PNG and lossless WebP
//! (the only WebP `image` writes); a cached thumbnail's decode time.
//!
//! `cargo run --release -p lucidra-library --example thumb_bench -- <scratch dir> [photos]`
use std::path::PathBuf;
use std::time::Instant;

use image::ImageEncoder;
use lucidra_media::image::{Ticket, thumb};

fn photo(w: u32, h: u32, seed: u32) -> Vec<u8> {
    let mut px = Vec::with_capacity((w * h * 3) as usize);
    let mut x = seed.wrapping_mul(2_654_435_761);
    for y in 0..h {
        for i in 0..w {
            x ^= x << 13;
            x ^= x >> 17;
            x ^= x << 5;
            let n = (x & 127) as u8;
            let g = ((i * 255 / w) as u8).wrapping_add((seed * 40) as u8);
            let b = (y * 255 / h) as u8;
            px.extend_from_slice(&[
                g.saturating_add(n),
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

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let dir = PathBuf::from(
        args.get(1)
            .cloned()
            .unwrap_or_else(|| "/tmp/lucidra-thumbs".into()),
    );
    let n: usize = args.get(2).and_then(|a| a.parse().ok()).unwrap_or(24);
    std::fs::create_dir_all(&dir).unwrap();
    let paths: Vec<PathBuf> = (0..n.min(6))
        .map(|i| {
            let p = dir.join(format!("p{i}.jpg"));
            if !p.exists() {
                std::fs::write(&p, photo(6000, 4000, i as u32)).unwrap();
            }
            p
        })
        .collect();
    let bytes = std::fs::metadata(&paths[0]).unwrap().len();
    println!("source: 6000 x 4000 JPEG q90, {:.1} MB", bytes as f64 / 1e6);
    // one thread
    let t = Instant::now();
    let mut thumbs = Vec::new();
    for i in 0..n {
        thumbs.push(thumb::make(&paths[i % paths.len()], &Ticket::new(), |_| {}).unwrap());
    }
    let one = t.elapsed().as_secs_f64() / n as f64 * 1e3;
    println!("PERF thumb_make_ms_per_photo threads=1 ms={one:.1}");
    // three threads
    let t = Instant::now();
    std::thread::scope(|s| {
        for k in 0..3 {
            let paths = &paths;
            s.spawn(move || {
                for i in (k..n).step_by(3) {
                    thumb::make(&paths[i % paths.len()], &Ticket::new(), |_| {}).unwrap();
                }
            });
        }
    });
    let three = n as f64 / t.elapsed().as_secs_f64();
    println!("PERF thumb_throughput threads=3 per_s={three:.1}");
    let t0 = &thumbs[0];
    println!("thumbnail: {} x {}", t0.width, t0.height);
    let t = Instant::now();
    let jpeg = thumb::encode(t0).unwrap();
    let enc_ms = t.elapsed().as_secs_f64() * 1e3;
    let mut qoi = Vec::new();
    image::codecs::qoi::QoiEncoder::new(&mut qoi)
        .write_image(
            &t0.pixels,
            t0.width,
            t0.height,
            image::ExtendedColorType::Rgba8,
        )
        .unwrap();
    let mut png = Vec::new();
    image::codecs::png::PngEncoder::new(&mut png)
        .write_image(
            &t0.pixels,
            t0.width,
            t0.height,
            image::ExtendedColorType::Rgba8,
        )
        .unwrap();
    let mut webp = Vec::new();
    image::codecs::webp::WebPEncoder::new_lossless(&mut webp)
        .write_image(
            &t0.pixels,
            t0.width,
            t0.height,
            image::ExtendedColorType::Rgba8,
        )
        .unwrap();
    println!(
        "PERF thumb_bytes jpeg_q80={} qoi={} png={} webp_lossless={} (jpeg encode {enc_ms:.2} ms)",
        jpeg.len(),
        qoi.len(),
        png.len(),
        webp.len()
    );
    let t = Instant::now();
    for _ in 0..200 {
        thumb::decode_cached(&jpeg).unwrap();
    }
    println!(
        "PERF thumb_cached_decode_ms ms={:.2}",
        t.elapsed().as_secs_f64() / 200.0 * 1e3
    );
    let _ = std::fs::remove_dir_all(&dir);
}
