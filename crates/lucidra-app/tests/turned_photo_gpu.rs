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
