// SPDX-License-Identifier: GPL-3.0-or-later
//! A turned photo on the GPU (owner 2027-01-01: "a different bug with rotating images, I tried it
//! on a 1:2 image, it goes wrong"). iced cuts a picture with a side over 2048 px into pieces, and
//! turned every piece about its own middle: a big photo turned came out scrambled. Here each shape
//! is drawn turned by the view and compared with the same pixels turned beforehand.
//!
//! `LUCIDRA_REQUIRE_GPU=1`: a missing adapter fails instead of skipping.
//! `LUCIDRA_TURN_PNG=<dir>`: writes the turned frames there.
use std::path::PathBuf;
use std::time::{Duration, Instant};

use iced::Size;
use lucidra_app::app::{Message, State};
use lucidra_app::viewer::{Msg, Stage};
use lucidra_core::settings::{Settings, ThemeMode};
use lucidra_kit::testing::{self, Direction, ThemeId, gpu};
use lucidra_media::image::orient::Orientation;
use lucidra_media::image::{Format, Header};

const SIZE: Size = Size::new(900.0, 700.0);

/// `w` × `h` of smooth colour that differs at every place and in every direction, with a bright
/// corner: a piece in the wrong place, turned wrong or missing shows.
fn picture(w: u32, h: u32) -> Vec<u8> {
    let mut px = Vec::with_capacity((w * h * 4) as usize);
    for y in 0..h {
        for x in 0..w {
            let (u, v) = (x as f32 / w as f32, y as f32 / h as f32);
            let corner = u < 0.25 && v < 0.25;
            px.extend([
                (40.0 + 200.0 * u) as u8,
                (40.0 + 200.0 * v) as u8,
                if corner {
                    250
                } else {
                    (160.0 * (1.0 - u) * v) as u8
                },
                255,
            ]);
        }
    }
    px
}

/// The pixels turned a quarter clockwise.
fn clockwise(w: u32, h: u32, px: &[u8]) -> (u32, u32, Vec<u8>) {
    let mut out = vec![0; px.len()];
    for y in 0..h {
        for x in 0..w {
            let from = ((y * w + x) * 4) as usize;
            let to = ((x * h + (h - 1 - y)) * 4) as usize;
            out[to..to + 4].copy_from_slice(&px[from..from + 4]);
        }
    }
    (h, w, out)
}

fn viewer(w: u32, h: u32, px: Vec<u8>, quarters: u8) -> State {
    let mut settings = Settings::default();
    settings.appearance.mode = ThemeMode::Dark;
    let mut s = State::new(settings);
    s.window_size = SIZE;
    s.viewer.viewport = SIZE;
    let path = PathBuf::from("/photos/tall.jpg");
    let header = Header {
        format: Format::Jpeg,
        width: w,
        height: h,
        orientation: Orientation::UPRIGHT,
        file_bytes: 3_100_000,
    };
    s.viewer
        .show_decoded_at(Stage::Full, vec![path], 0, header, (w, h, px), None);
    for _ in 0..quarters {
        let _ = s.update(Message::Viewer(Msg::Rotate(true)));
        let _ = s.update(Message::Tick(Instant::now() + Duration::from_secs(5)));
    }
    assert!(!s.viewer.spinning(s.now), "the turn has glided to its end");
    s.viewer.chrome = false;
    s
}

fn shot(r: &mut iced::Renderer, s: &State) -> (u32, u32, Vec<u8>) {
    gpu::settle(|| {
        gpu::frame(
            r,
            || lucidra_app::view::view(s),
            SIZE,
            1.0,
            ThemeId::Sapphire,
            Direction::Ltr,
        )
    })
}

/// The share of pixels that are clearly another colour.
fn wrong(a: &[u8], b: &[u8]) -> f64 {
    let (a, b) = (a.as_chunks::<4>().0, b.as_chunks::<4>().0);
    let off = (a.iter().zip(b))
        .filter(|(p, q)| (0..3).any(|k| p[k].abs_diff(q[k]) > 24))
        .count();
    off as f64 / a.len() as f64
}

/// The pixels well inside the picture `want` where `got` shows the page behind it: the line between
/// two pieces that came apart.
fn seams(want: &[u8], got: &[u8], width: usize) -> usize {
    let (want, got) = (want.as_chunks::<4>().0, got.as_chunks::<4>().0);
    // (the picture is brighter than this everywhere, the stage nowhere)
    let stage = |p: &[u8; 4]| p[..3].iter().all(|c| *c < 60);
    let inside = |i: usize| {
        let around = [
            i.wrapping_sub(3),
            i + 3,
            i.wrapping_sub(3 * width),
            i + 3 * width,
        ];
        (around.iter()).all(|n| want.get(*n).is_some_and(|p| !stage(p)))
    };
    (0..want.len())
        .filter(|i| stage(&got[*i]) && inside(*i))
        .count()
}

/// Every quarter turn of a big photo is the photo turned: 1:2 (the owner's), 2:1, a side just past
/// the piece size, both sides past it, and strips far longer than they are wide.
#[test]
fn a_big_photo_turned_is_the_photo_turned() {
    let Some(mut r) = gpu::renderer() else {
        assert!(
            std::env::var_os("LUCIDRA_REQUIRE_GPU").is_none(),
            "LUCIDRA_REQUIRE_GPU: no wgpu adapter"
        );
        eprintln!("turned_photo_gpu: no wgpu adapter, skipped");
        return;
    };
    let out = std::env::var_os("LUCIDRA_TURN_PNG").map(PathBuf::from);
    let mut bad = Vec::new();
    for (w, h) in [
        (1024, 2048),
        (1500, 3000),
        (3000, 1500),
        (2049, 1000),
        (2600, 2600),
        (700, 6300),
        (6300, 700),
    ] {
        let px = picture(w, h);
        let mut turned = (w, h, px.clone());
        for quarters in 1..=3u8 {
            turned = clockwise(turned.0, turned.1, &turned.2);
            let want = viewer(turned.0, turned.1, turned.2.clone(), 0);
            let (fw, fh, want) = shot(&mut r, &want);
            let (_, _, got) = shot(&mut r, &viewer(w, h, px.clone(), quarters));
            let off = wrong(&want, &got);
            if let Some(dir) = &out {
                let name = format!("{w}x{h}-{quarters}.png");
                testing::write_png(&dir.join(name), fw, fh, &got).unwrap();
            }
            if off > 0.01 {
                bad.push(format!(
                    "{w}x{h} turned {quarters}: {:.1}% off",
                    off * 100.0
                ));
            }
        }
    }
    assert!(bad.is_empty(), "{bad:#?}");
}

/// Half way through a turn, and seen in a mirror, a big photo's pieces still make one picture: the
/// same as a smaller copy that is drawn whole.
#[test]
fn a_big_photo_is_whole_at_every_moment_of_a_turn() {
    let Some(mut r) = gpu::renderer() else {
        assert!(
            std::env::var_os("LUCIDRA_REQUIRE_GPU").is_none(),
            "LUCIDRA_REQUIRE_GPU: no wgpu adapter"
        );
        eprintln!("turned_photo_gpu: no wgpu adapter, skipped");
        return;
    };
    lucidra_kit::fade::set_cpu(false);
    lucidra_kit::motion::set_reduced(false);
    let out = std::env::var_os("LUCIDRA_TURN_PNG").map(PathBuf::from);
    let mut bad = Vec::new();
    for (w, h) in [(1800, 3600), (3600, 1800)] {
        for (ms, clockwise) in [(40, true), (90, true), (90, false), (160, true)] {
            // (both at the same point of their turn, however long the click took to arrive: the
            // moment where as much is left to turn)
            let mut left = None;
            let mut at = |w: u32, h: u32| {
                let mut s = viewer(w, h, picture(w, h), 0);
                let _ = s.update(Message::Viewer(Msg::Rotate(clockwise)));
                let clicked = Instant::now();
                let mut t = clicked + Duration::from_millis(ms);
                let left = *left.get_or_insert(s.viewer.spin_at(t));
                let (mut early, mut late) = (Duration::ZERO, Duration::from_secs(1));
                while late - early > Duration::from_nanos(50) {
                    let mid = (early + late) / 2;
                    t = clicked + mid;
                    match s.viewer.spin_at(t).abs() > left.abs() {
                        true => early = mid,
                        false => late = mid,
                    }
                }
                let _ = s.update(Message::Tick(t));
                assert!(s.viewer.spinning(s.now), "{ms} ms is half way");
                s.viewer.chrome = false;
                shot(&mut r, &s)
            };
            let (fw, fh, want) = at(w / 2, h / 2);
            let (_, _, got) = at(w, h);
            let off = wrong(&want, &got);
            let empty = want[..4].repeat(want.len() / 4);
            assert!(wrong(&want, &empty) > 0.2, "the photo is drawn");
            if let Some(dir) = &out {
                for (px, which) in [(&got, "pieces"), (&want, "whole")] {
                    let name = format!("mid-{w}x{h}-{ms}-{clockwise}-{which}.png");
                    testing::write_png(&dir.join(name), fw, fh, px).unwrap();
                }
            }
            // (a line between the pieces is some 300 pixels)
            let seam = seams(&want, &got, fw as usize);
            if off > 0.005 || seam > 0 {
                bad.push(format!(
                    "{w}x{h} at {ms} ms: {off:.4} off, {seam} in a line"
                ));
            }
        }
    }
    assert!(bad.is_empty(), "{bad:#?}");
}
