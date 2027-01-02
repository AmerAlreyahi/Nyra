// SPDX-License-Identifier: GPL-3.0-or-later
//! AC-SO-11: the measure on pictures made here (real photos are not ours to keep in the source:
//! `examples/picture_quality.rs` shows what it says of any).
use super::*;
use crate::image::testing::{encode, jpeg_at, leaves, resized};

const W: u32 = 1280;
const H: u32 = 768;

fn told(name: &str, bytes: &[u8]) -> Option<f32> {
    let dir = std::env::temp_dir().join(format!("nyra-quality-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(name);
    std::fs::write(&path, bytes).unwrap();
    let got = of_file(&path).unwrap();
    std::fs::remove_file(&path).unwrap();
    got
}

fn enlarged(times: u32) -> Vec<u8> {
    let (w, h) = (W / times, H / times);
    resized(&leaves(w, h, 7), (w, h), (W, H))
}

#[test]
fn ac_so_11_an_enlarged_picture_holds_what_it_was_made_from() {
    let good = told("good.jpg", &jpeg_at(&leaves(W, H, 7), W, H, 90)).unwrap();
    let twice = told("twice.jpg", &jpeg_at(&enlarged(2), W, H, 90)).unwrap();
    let four = told("four.jpg", &jpeg_at(&enlarged(4), W, H, 90)).unwrap();
    assert!(good > 0.9, "a sharp, well saved picture is whole: {good}");
    assert!(twice < 0.6, "twice as wide as its detail: {twice}");
    assert!(four < 0.35, "four times as wide as its detail: {four}");
}

#[test]
fn ac_so_11_a_hard_compression_takes_its_share() {
    let scene = leaves(W, H, 9);
    let at = |q: u8| told(&format!("q{q}.jpg"), &jpeg_at(&scene, W, H, q)).unwrap();
    let (fine, poor, worst) = (at(92), at(15), at(4));
    assert!(poor < 0.75 * fine, "{poor} of {fine}");
    assert!(worst < poor, "{worst} {poor}");
    // (saved again in a format that loses nothing, what was lost stays lost)
    let worst = image::load_from_memory(&jpeg_at(&scene, W, H, 4)).unwrap();
    let again = encode(&worst.into_rgba8(), W, H, image::ImageFormat::Png);
    let again = told("again.png", &again).unwrap();
    assert!(again < 0.5 * fine, "{again} of {fine}");
}

/// A sharp subject before a blurred background, and before a plain sky: as good as if all of it
/// were sharp.
#[test]
fn ac_so_11_a_blurred_background_is_no_fault() {
    let scene = leaves(W, H, 7);
    let sharp = told("sharp.jpg", &jpeg_at(&scene, W, H, 90)).unwrap();
    for (name, behind) in [
        ("blur.jpg", enlarged(16)),
        ("sky.jpg", vec![200; scene.len()]),
    ] {
        let mut px = behind;
        for y in H / 4..H * 3 / 4 {
            let row = ((y * W + W / 4) * 4) as usize..((y * W + W * 3 / 4) * 4) as usize;
            px[row.clone()].copy_from_slice(&scene[row]);
        }
        let got = told(name, &jpeg_at(&px, W, H, 90)).unwrap();
        assert!(got > 0.9 * sharp, "{name}: {got} of {sharp}");
    }
}

#[test]
fn ac_so_11_nothing_is_said_of_what_has_nothing_to_tell_it_by() {
    let sky: Vec<u8> = (0..H)
        .flat_map(|y| [(90 + y / 8) as u8, 150, 220, 255].repeat(W as usize))
        .collect();
    assert_eq!(told("sky.jpg", &jpeg_at(&sky, W, H, 90)), None);
    let small = jpeg_at(&leaves(200, 120, 3), 200, 120, 90);
    assert_eq!(told("small.jpg", &small), None, "too few tiles");
    assert_eq!(
        told("1.png", &encode(&[9; 4], 1, 1, image::ImageFormat::Png)),
        None
    );
    // (drawn, or kept as the camera saw it: not opened at all)
    assert_eq!(told("a.svg", b"not even one"), None);
    assert_eq!(told("a.dng", b"not even one"), None);
    assert!(of_file(Path::new("/nowhere/a.jpg")).is_err());
}

/// What `scripts/train-quality.py` learned from is what this reads: the same picture, read by
/// both (`python3 scripts/train-quality.py see`).
#[test]
fn ac_so_11_reads_what_the_model_learned_from() {
    let (w, h) = (640u32, 384u32);
    let px: Vec<u8> = (0..h)
        .flat_map(|y| (0..w).flat_map(move |x| made(x, y)))
        .collect();
    let img = Rgba {
        width: w,
        height: h,
        pixels: px,
    };
    let got = read(&img, 0.125).unwrap();
    for (i, (got, want)) in got.iter().zip(SEEN).enumerate() {
        assert!((got - want).abs() < 0.01, "number {i}: {got}, not {want}");
    }
}

/// A picture that is quick to make in both languages: patches of stripes of every fineness.
fn made(x: u32, y: u32) -> [u8; 4] {
    let patch = x / 40 * 7 + y / 40 * 13;
    let fine = 2 + patch % 9;
    let up = |on: bool, by: u32| if on { by } else { 0 };
    let light = 60 + up(((x + 2 * y) / fine).is_multiple_of(2), 20 + patch % 50) + patch * 11 % 80;
    let red = light + up((x / 16 + y / 16).is_multiple_of(2), 24);
    [red as u8, light as u8, (light + patch % 30) as u8, 255]
}

const SEEN: [f32; READ] = [
    0.4629, 0.4661, 0.6295, 0.3904, 0.9829, 0.2429, 0.0695, 0.2182, 0.1186, 0.4610, 0.8646, 1.0819,
    1.1224, 0.9446, 0.8799, 0.3396, 1.3055, 3.6327, -3.0000,
];
