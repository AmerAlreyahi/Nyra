// SPDX-License-Identifier: GPL-3.0-or-later
//! AC-PEOPLE-2 on the real models (YuNet 320 + SFace). Needs the faces pack: set
//! `LUCIDRA_FACE_MODELS` to a folder holding it; without it the test says so and passes.
//! Fixtures: `astronaut-320.jpg` and a crop of it (NASA, public domain: skimage's `astronaut`).
#![cfg(feature = "infer")]
use std::path::PathBuf;

use lucidra_media::image::thumb;
use lucidra_tag::face::{Faces, MIN_FACE_PX};

fn load(name: &str) -> lucidra_media::image::Rgba {
    let p = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name);
    thumb::decode_cached_at(&std::fs::read(p).unwrap(), 320).unwrap()
}

fn models() -> Option<Faces> {
    let dir = PathBuf::from(std::env::var_os("LUCIDRA_FACE_MODELS")?);
    Some(Faces::load(&dir).expect("faces pack loads"))
}

fn cos(a: &[f32], b: &[f32]) -> f32 {
    a.iter().zip(b).map(|(x, y)| x * y).sum()
}

/// AC-PEOPLE-2a/2b/2c: one face found, big enough, unit length; the same face in another crop is
/// the same person (similarity above the match level).
#[test]
fn ac_people_2_faces_are_found_and_the_same_person_matches() {
    let Some(f) = models() else {
        eprintln!("LUCIDRA_FACE_MODELS not set: real-model test skipped");
        return;
    };
    let a = f.find(&load("astronaut-320.jpg"), None).unwrap();
    let b = f.find(&load("astronaut-crop-320.jpg"), None).unwrap();
    assert_eq!(a.len(), 1, "one face in the portrait");
    assert_eq!(b.len(), 1);
    assert!(a[0].px >= MIN_FACE_PX);
    let n = a[0].embedding.iter().map(|x| x * x).sum::<f32>();
    assert!((n - 1.0).abs() < 1e-3);
    let s = cos(&a[0].embedding, &b[0].embedding);
    assert!(s >= 0.56, "same person similarity {s}");
    // numbers for docs/perf.md: a picture with no face is the detector alone; the difference to a
    // picture with one face is the alignment and SFace
    let img = load("astronaut-320.jpg");
    let blank = lucidra_media::image::Rgba {
        width: 320,
        height: 320,
        pixels: vec![128; 320 * 320 * 4],
    };
    let time = |im: &lucidra_media::image::Rgba| {
        let t = std::time::Instant::now();
        for _ in 0..20 {
            f.find(im, None).unwrap();
        }
        t.elapsed().as_secs_f64() * 50.0
    };
    let (none, one) = (time(&blank), time(&img));
    let rss = std::fs::read_to_string("/proc/self/status")
        .ok()
        .and_then(|s| {
            s.lines()
                .find(|l| l.starts_with("VmHWM"))
                .map(str::to_string)
        });
    eprintln!(
        "faces: detect only {none:.2} ms/image; with 1 face {one:.2} ms; per face {:.2} ms; {rss:?}",
        one - none
    );
}
