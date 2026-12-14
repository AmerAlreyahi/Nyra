// SPDX-License-Identifier: GPL-3.0-or-later
//! AC-CM-3 measurements (docs/perf.md "Colour profiles"): the same 24 MP (6000 × 4000) camera-like
//! JPEG with and without an embedded Display P3 profile, decoded to the screen level (2560 × 1440
//! stage) and to the full level through the Viewer's decoders; and the converter alone on 24 MP
//! and on the screen level's pixels. Median of N runs (default 9), single thread.
//!
//! `cargo run --release -p lucidra-media --example icc_bench -- <scratch dir> [runs]`
use std::path::PathBuf;
use std::time::Instant;

use image::ImageEncoder;
use lucidra_media::colour;
use lucidra_media::image::decode;

fn photo(w: u32, h: u32, icc: Option<&[u8]>) -> Vec<u8> {
    let mut px = Vec::with_capacity((w * h * 3) as usize);
    let mut x = 2_463_534_242u32;
    for y in 0..h {
        for i in 0..w {
            x ^= x << 13;
            x ^= x >> 17;
            x ^= x << 5;
            let n = (x & 127) as u8;
            let g = ((i * 255 / w) as u8).saturating_add(n);
            let b = ((y * 255 / h) as u8).saturating_add(n / 2);
            px.extend_from_slice(&[g, b, 128u8.saturating_add(n)]);
        }
    }
    let mut out = Vec::new();
    let mut e = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 90);
    if let Some(icc) = icc {
        e.set_icc_profile(icc.to_vec()).unwrap();
    }
    e.write_image(&px, w, h, image::ExtendedColorType::Rgb8)
        .unwrap();
    out
}

fn median_ms(runs: usize, mut f: impl FnMut()) -> f64 {
    f(); // warm: the transform cache, the page cache
    let mut t: Vec<f64> = (0..runs)
        .map(|_| {
            let at = Instant::now();
            f();
            at.elapsed().as_secs_f64() * 1e3
        })
        .collect();
    t.sort_by(f64::total_cmp);
    t[runs / 2]
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let dir = PathBuf::from(args.get(1).expect("a scratch dir"));
    let runs: usize = args.get(2).and_then(|a| a.parse().ok()).unwrap_or(9);
    std::fs::create_dir_all(&dir).unwrap();
    let p3 = moxcms::ColorProfile::new_display_p3().encode().unwrap();
    let (plain, tagged) = (dir.join("plain.jpg"), dir.join("p3.jpg"));
    std::fs::write(&plain, photo(6000, 4000, None)).unwrap();
    std::fs::write(&tagged, photo(6000, 4000, Some(&p3))).unwrap();

    let level = |path: &PathBuf, screen: bool| {
        median_ms(runs, || {
            let src = decode::read(path).unwrap();
            let head = decode::header(&src).unwrap();
            if screen {
                decode::screen(&src, &head, (2560, 1440)).unwrap();
            } else {
                decode::full(&src, &head).unwrap();
            }
        })
    };
    for (name, screen) in [
        ("screen level (2560 x 1440)", true),
        ("full level (24 MP)", false),
    ] {
        let (a, b) = (level(&plain, screen), level(&tagged, screen));
        println!(
            "{name}: no profile {a:.1} ms, Display P3 {b:.1} ms, added {:.1} ms = {:.1} % of the decode",
            b - a,
            (b - a) / a * 100.0
        );
    }
    for (w, h) in [(6000u32, 4000u32), (2560, 1707)] {
        let mut img = lucidra_media::cover::Rgba {
            width: w,
            height: h,
            pixels: (0..w * h * 4).map(|i| (i * 7 % 251) as u8).collect(),
        };
        let ms = median_ms(runs, || {
            colour::to_srgb(&mut img, &p3);
        });
        println!(
            "converter alone, {w} x {h}: {ms:.1} ms ({:.0} MP/s)",
            f64::from(w * h) / 1e6 / (ms / 1e3)
        );
    }
}
