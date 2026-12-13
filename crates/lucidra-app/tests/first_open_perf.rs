// SPDX-License-Identifier: GPL-3.0-or-later
//! The first photo opened in a session (docs/perf.md "First open"): where the time goes, phase by
//! phase, and the numbers that pin it. `cargo test --release -p lucidra-app --test first_open_perf
//! -- --ignored --nocapture` (GPU frames run on lavapipe where there is no GPU: the shader-compile
//! costs differ on a real one, the shape does not).
use std::sync::atomic::Ordering;
use std::sync::mpsc;
use std::time::{Duration, Instant};

use iced::widget::image;
use iced::{Element, Size};
use lucidra_app::app::State;
use lucidra_core::settings::{Settings, ThemeMode};
use lucidra_kit::glass::STATS;
use lucidra_kit::testing::mock::{Scene, handle, rgba};
use lucidra_kit::testing::{Direction, ThemeId, gpu};
use lucidra_media::image::orient::Orientation;
use lucidra_media::image::testing::jpeg_of;
use lucidra_media::image::{self as media, Format, Header, Pool, Step};

const SIZE: Size = Size::new(1440.0, 900.0);

fn ms(d: Duration) -> f64 {
    d.as_secs_f64() * 1e3
}

/// A 24 MP photo-like JPEG (made once, in the temp dir).
fn photo(name: &str, seed: u64) -> std::path::PathBuf {
    let path = std::env::temp_dir().join(format!("lucidra-first-open-grain-{name}.jpg"));
    if !path.exists() {
        let (w, h) = (6000, 4000);
        let mut px = rgba(Scene::Mountains, w, h, seed);
        // sensor grain (a smooth picture decodes ~4x faster than a real photo)
        let mut x = 0x9e37_79b9_7f4a_7c15_u64 ^ seed;
        for b in px.iter_mut().filter(|_| true).step_by(1) {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            *b = b.saturating_add_signed((x % 25) as i8 - 12);
        }
        std::fs::write(&path, jpeg_of(&px, w, h)).unwrap();
    }
    path
}

/// Pool start → each step of `media::open`, in ms from the submit.
fn open_steps(pool: &Pool, path: &std::path::Path) -> Vec<(&'static str, f64)> {
    let (tx, rx) = mpsc::channel();
    let path = path.to_path_buf();
    let t0 = Instant::now();
    pool.submit(
        0,
        move |ticket| {
            let started = t0.elapsed();
            let _ = tx.send(("job_started", started));
            media::open(&path, (2880, 1800), ticket, |step| {
                let name = match step {
                    Ok(Step::Header(_)) => "header",
                    Ok(Step::Preview(_)) => "preview",
                    Ok(Step::Meta(_)) => "meta",
                    Ok(Step::Screen(_)) => "screen",
                    _ => "other",
                };
                let _ = tx.send((name, t0.elapsed()));
            });
            let _ = tx.send(("end", t0.elapsed()));
        },
        || {},
    );
    let mut out = Vec::new();
    while let Ok((n, t)) = rx.recv_timeout(Duration::from_secs(30)) {
        out.push((n, ms(t)));
        if n == "end" {
            break;
        }
    }
    out
}

fn settings() -> Settings {
    let mut s = Settings::default();
    s.appearance.mode = ThemeMode::Dark;
    s.window.maximized = true;
    s
}

fn draw(r: &mut iced::Renderer, s: &State) -> f64 {
    ms(gpu::frame(
        r,
        || lucidra_app::view::view(s),
        SIZE,
        1.0,
        ThemeId::Sapphire,
        Direction::Ltr,
    )
    .3)
}

/// A library-like frame: a tile with a picture (so the image pipeline is warm, as in a library).
fn grid_frame(r: &mut iced::Renderer) -> f64 {
    let thumb = handle(Scene::Sunset, 320, 213, 1);
    let el = || -> Element<'static, ()> { image(thumb.clone()).into() };
    ms(gpu::frame(r, el, SIZE, 1.0, ThemeId::Sapphire, Direction::Ltr).3)
}

#[test]
#[ignore = "a measurement: run with --release --ignored --nocapture"]
fn first_open_decode_phases() {
    let a = photo("a", 1);
    let b = photo("b", 2);
    let t = Instant::now();
    let pool = Pool::new(Pool::threads_for_this_machine());
    println!("PERF open_pool_new_ms {:.2}", ms(t.elapsed()));
    for (label, path) in [("first", &a), ("second", &b), ("third", &a)] {
        let steps = open_steps(&pool, path);
        let line: Vec<String> = steps.iter().map(|(n, t)| format!("{n}={t:.1}")).collect();
        println!("PERF open_{label} {}", line.join(" "));
    }
}

/// One session on a fresh renderer: library frames (with the idle warm-up's empty glass
/// primitive among them when `warm`), then the Viewer with a photo and glass: the frames' ms and
/// what making the glass pipeline took.
fn session(warm: bool) -> Option<(Vec<f64>, Vec<f64>, u64)> {
    let mut r = gpu::renderer()?;
    let before = STATS.pipelines.load(Ordering::Relaxed);
    for _ in 0..4 {
        grid_frame(&mut r);
    }
    if warm {
        // the warm-up's frames: one empty glass primitive over the library
        for _ in 0..2 {
            let el = || -> Element<'static, ()> { lucidra_kit::glass::warm() };
            gpu::frame(&mut r, el, SIZE, 1.0, ThemeId::Sapphire, Direction::Ltr);
        }
    }
    let warmed = STATS.pipelines.load(Ordering::Relaxed) - before;
    assert_eq!(warmed, warm as u64, "the warm-up makes the glass pipeline");
    let mut s = State::new(settings());
    s.window_size = SIZE;
    s.viewer.viewport = SIZE;
    let (w, h) = (1920u32, 1280u32);
    s.viewer.show_decoded(
        vec![std::path::PathBuf::from("/photos/IMG_0001.jpg")],
        0,
        Header {
            format: Format::Jpeg,
            width: 6000,
            height: 4000,
            orientation: Orientation::UPRIGHT,
            file_bytes: 9_000_000,
        },
        (w, h, rgba(Scene::Mountains, w, h, 1)),
        None,
    );
    // flat first: the viewer page and the photo, no glass
    s.settings.appearance.reduce_transparency = true;
    let flat = (0..3).map(|_| draw(&mut r, &s)).collect();
    s.settings.appearance.reduce_transparency = false;
    let glass = (0..5).map(|_| draw(&mut r, &s)).collect();
    Some((flat, glass, STATS.pipeline_us.load(Ordering::Relaxed)))
}

fn show(v: &[f64]) -> String {
    v.iter()
        .map(|x| format!("{x:.1}"))
        .collect::<Vec<_>>()
        .join(" ")
}

/// AC-FO-4: the Viewer's first frame with glass is cheaper by the pipeline's compile once the
/// pipeline was made while idle than when it was not. `cargo test --release
/// -p lucidra-app --test first_open_perf -- --ignored --nocapture --test-threads=1` (lavapipe:
/// the compile is cheaper here than on DX12; the shape holds).
#[test]
#[ignore = "a measurement: run with --release --ignored --nocapture"]
fn ac_fo_4_first_viewer_frame_with_glass_cold_and_warmed() {
    // (the order: the second session's renderer is a new one, so it makes its own pipeline)
    let Some((cold_flat, cold, cold_us)) = session(false) else {
        println!("PERF first_open no GPU adapter: skipped");
        return;
    };
    let (warm_flat, warm, warm_us) = session(true).expect("an adapter");
    println!(
        "PERF first_open cold  flat_frames_ms {} | glass_frames_ms {} | pipeline_made_ms {:.1}",
        show(&cold_flat),
        show(&cold),
        cold_us as f64 / 1e3
    );
    println!(
        "PERF first_open warmed flat_frames_ms {} | glass_frames_ms {} | pipeline_made_ms {:.1}",
        show(&warm_flat),
        show(&warm),
        warm_us as f64 / 1e3
    );
    let steady = |v: &[f64]| {
        let mut t = v[2..].to_vec();
        t.sort_by(f64::total_cmp);
        t[t.len() / 2]
    };
    println!(
        "PERF first_open first_glass_frame cold {:.1} ms ({:.1}x steady) -> warmed {:.1} ms ({:.1}x steady)",
        cold[0],
        cold[0] / steady(&cold),
        warm[0],
        warm[0] / steady(&warm)
    );
    // (what is left of the warmed first frame is the GPU work of the first blur of the backdrop,
    // which lavapipe does on the CPU; the compile is what moved out of it)
    assert!(
        cold[0] - warm[0] >= 0.5 * (cold_us as f64 / 1e3),
        "the warm-up takes the pipeline's compile out of the first frame"
    );
    assert!(warm[0] < cold[0], "and the first frame is cheaper for it");
}
