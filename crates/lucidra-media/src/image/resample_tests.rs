// SPDX-License-Identifier: GPL-3.0-or-later
use super::*;

/// A zone plate (frequency rising from the middle: the worst case for aliasing), `w x h`.
pub(crate) fn zone_plate(w: u32, h: u32) -> Rgba {
    let mut pixels = Vec::with_capacity((w * h * 4) as usize);
    let (cx, cy) = (w as f32 / 2.0, h as f32 / 2.0);
    for y in 0..h {
        for x in 0..w {
            let r2 = (x as f32 - cx).powi(2) + (y as f32 - cy).powi(2);
            let v = (127.5 + 127.5 * (r2 * 0.004).cos()).round() as u8;
            pixels.extend([v, v, v, 255]);
        }
    }
    Rgba {
        width: w,
        height: h,
        pixels,
    }
}

fn psnr(a: &Rgba, b: &[u8]) -> f64 {
    let se: f64 = a
        .pixels
        .iter()
        .zip(b)
        .map(|(x, y)| (f64::from(*x) - f64::from(*y)).powi(2))
        .sum();
    10.0 * (255.0f64 * 255.0 / (se / a.pixels.len() as f64)).log10()
}

#[test]
fn review_wp_5_a_flat_picture_stays_flat_and_the_size_is_exact() {
    let flat = Rgba {
        width: 90,
        height: 70,
        pixels: [10, 120, 230, 255].repeat(90 * 70),
    };
    let r = reduce(&flat, 77, 53);
    assert_eq!((r.width, r.height, r.pixels.len()), (77, 53, 77 * 53 * 4));
    assert!(r.pixels.chunks(4).all(|p| p == [10, 120, 230, 255]));
}

/// Review (quality): on a zone plate the streaming Lanczos matches the `image` crate's Lanczos3
/// (same filter) and is clearly better than the area average the first fix used.
#[test]
fn review_wp_5_the_cut_keeps_the_detail_the_area_average_aliases() {
    let src = zone_plate(600, 400);
    let (w, h) = (512, 341);
    let mine = reduce(&src, w, h);
    let buf = image::RgbaImage::from_raw(600, 400, src.pixels.clone()).unwrap();
    let theirs = image::imageops::resize(&buf, w, h, image::imageops::FilterType::Lanczos3);
    let same = psnr(&mine, theirs.as_raw());
    assert!(same > 40.0, "same filter as image's Lanczos3: {same:.1} dB");
    let boxed = super::super::decode::halve_to(src.clone(), Some((w, h)), w.max(h));
    // (the reference: image's Lanczos3 at the same size; the box result is up to a pixel off in size)
    assert_eq!((boxed.width, boxed.height), (512, 341));
    let area = psnr(&boxed, theirs.as_raw());
    assert!(
        same > area + 10.0,
        "streaming {same:.1} dB vs area {area:.1} dB"
    );
}

#[test]
fn review_wp_5_a_one_pixel_step_keeps_its_place() {
    // a vertical step in the middle stays in the middle after a reduction
    let mut pixels = Vec::new();
    for _ in 0..40 {
        for x in 0..100 {
            let v = if x < 50 { 0 } else { 255 };
            pixels.extend([v, v, v, 255]);
        }
    }
    let r = reduce(
        &Rgba {
            width: 100,
            height: 40,
            pixels,
        },
        60,
        24,
    );
    let row = &r.pixels[..60 * 4];
    assert!(row[10 * 4] < 5 && row[50 * 4] > 250);
    assert!(
        row[29 * 4] < 128 && row[30 * 4] > 128,
        "{} {}",
        row[29 * 4],
        row[30 * 4]
    );
}
