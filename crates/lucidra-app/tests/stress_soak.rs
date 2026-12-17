// SPDX-License-Identifier: GPL-3.0-or-later
//! Release stress & soak harness (OpenCircle HARDEN style, PLAN.md §2, docs/specs/open-lag.md).
//!
//! Ignored by default so `cargo test` stays fast; run in release:
//! `cargo test --release -p lucidra-app --test stress_soak -- --ignored --nocapture`
//!
//! Covers:
//! 1. 100k Timeline scroll + zoom + sidebar-reflow frame-time soak (`stress_timeline_100k_scroll_and_zoom_soak`)
//! 2. Viewer open-grow + rapid slide + settle frame-time soak (`stress_viewer_open_grow_and_slide_soak`)
//! 3. Hostile inputs (0-byte, truncated, pixel-bomb JPEG, Arabic/RTL, non-UTF-8) + std-only mutation fuzzing (`stress_hostile_inputs_and_offline_fuzz`)
mod common;

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use iced::advanced::renderer;
use iced::{Color, Size, mouse};
use iced_runtime::user_interface::{Cache, UserInterface};
use lucidra_app::app::{Message, State};
use lucidra_app::library::{self, From as LibFrom, Msg as LibMsg, Which};
use lucidra_app::viewer::{Go, Msg as ViewMsg};
use lucidra_app::zoom::Msg as ZoomMsg;
use lucidra_app::zoom::keys::Step as ZoomStep;
use lucidra_core::settings::{GridLayout, Settings};
use lucidra_media::image::{
    self as media, Format, Header, Pool, Ticket, orient::Orientation, probe,
};

struct Stats {
    p50: f64,
    p95: f64,
    p99: f64,
    max: f64,
    n: usize,
}

fn summarize(mut samples: Vec<f64>) -> Stats {
    samples.sort_by(f64::total_cmp);
    let n = samples.len().max(1);
    let at = |q: f64| samples[((n - 1) as f64 * q) as usize];
    Stats {
        p50: at(0.50),
        p95: at(0.95),
        p99: at(0.99),
        max: at(1.0),
        n: samples.len(),
    }
}

fn draw_ui_frame(s: &mut State, at: Instant, size: Size, r: &mut iced::Renderer) -> f64 {
    let style = renderer::Style {
        text_color: Color::WHITE,
    };
    let t0 = Instant::now();
    let _ = s.update(Message::Tick(at));
    let mut ui = UserInterface::build(lucidra_app::view::view(s), size, Cache::default(), r);
    ui.draw(r, &iced::Theme::Dark, &style, mouse::Cursor::Unavailable);
    drop(ui);
    t0.elapsed().as_secs_f64() * 1e3
}

/// 100k Timeline scroll + zoom + sidebar-reflow soak; verifies frame budget and zero idle clock after settle.
#[test]
#[ignore = "stress soak: run with --release --ignored --nocapture"]
fn stress_timeline_100k_scroll_and_zoom_soak() {
    common::gpu();
    let mut r = lucidra_kit::testing::shot::renderer();
    let mut s = State::new(Settings::default());
    let size = Size::new(1280.0, 900.0);
    s.window_size = size;
    s.library.show(common::catalog(100_000));
    let mut clock = s.now + Duration::from_secs(5);
    let _ = s.update(Message::Tick(clock));

    let width = lucidra_app::view::library::grid_width(s.content_width(), true).floor();
    let total_h = s
        .library
        .layout(Which::Timeline, width, GridLayout::Justified)
        .height;
    let span = (total_h - size.height).max(1.0);

    let mut frames_ms = Vec::with_capacity(2_400);
    for step in 0..2_400u64 {
        let y = ((step as f32) * 1973.0) % span;
        let t0 = Instant::now();
        let _ = s.update(Message::Library(LibMsg::Scrolled(
            Which::Timeline,
            y,
            780.0,
            width,
        )));
        if step % 200 == 50 {
            let dir = if (step / 200).is_multiple_of(2) {
                ZoomStep::Smaller
            } else {
                ZoomStep::Bigger
            };
            let _ = s.update(Message::Zoom(ZoomMsg::Key(dir)));
        }
        if step % 400 == 100 {
            let _ = s.update(Message::ToggleSidebar);
        }
        clock += Duration::from_millis(16);
        let draw_ms = draw_ui_frame(&mut s, clock, size, &mut r);
        frames_ms.push(t0.elapsed().as_secs_f64() * 1e3 + draw_ms);
    }

    // Settle all animations and verify idle clock shuts off.
    clock += Duration::from_secs(5);
    let _ = s.update(Message::Tick(clock));
    assert!(
        !s.animating(),
        "idle clock must stop after Timeline soak settles"
    );

    let st = summarize(frames_ms);
    println!(
        "PERF stress_timeline_100k_ms p50={:.3} p95={:.3} p99={:.3} max={:.3} (n={})",
        st.p50, st.p95, st.p99, st.max, st.n
    );
    if !cfg!(debug_assertions) {
        assert!(
            st.p95 <= 16.0,
            "100k Timeline soak p95 {:.2} ms exceeded 16 ms frame budget",
            st.p95
        );
    }
}

/// Viewer open-grow (`HERO`) + rapid neighbour slide (`Go::Next`/`Go::Previous`) soak.
#[test]
#[ignore = "stress soak: run with --release --ignored --nocapture"]
fn stress_viewer_open_grow_and_slide_soak() {
    common::gpu();
    let mut r = lucidra_kit::testing::shot::renderer();
    let mut s = State::new(Settings::default());
    let size = Size::new(1280.0, 800.0);
    s.window_size = size;
    let cat = common::catalog(200);
    let first_id = cat.items[0].id;
    s.library.show(cat);

    let files: Vec<PathBuf> = (0..20)
        .map(|i| PathBuf::from(format!("/p/{i}.jpg")))
        .collect();
    let header = Header {
        format: Format::Jpeg,
        width: 6000,
        height: 4000,
        orientation: Orientation::UPRIGHT,
        file_bytes: 9_600_000,
    };

    let mut clock = s.now + Duration::from_secs(5);
    let _ = s.update(Message::Tick(clock));

    // At-rest Viewer baseline.
    let _ = s.update(Message::Library(LibMsg::Open(
        0,
        first_id,
        LibFrom::Timeline,
    )));
    for i in 0..5 {
        let px = vec![(i * 37) as u8; 2560 * 1707 * 4];
        s.viewer
            .show_decoded(files.clone(), i, header, (2560, 1707, px), None);
    }
    s.viewer.index = 0;
    clock += Duration::from_secs(5);
    let _ = s.update(Message::Tick(clock));
    let mut rest_ms = Vec::with_capacity(60);
    for _ in 0..60 {
        clock += Duration::from_millis(16);
        rest_ms.push(draw_ui_frame(&mut s, clock, size, &mut r));
    }

    // Open-grow soak (10 cycles x 24 frames = 384 ms each).
    let mut grow_ms = Vec::with_capacity(240);
    for cycle in 0..10 {
        let _ = s.viewer.close();
        clock += Duration::from_millis(50);
        let _ = s.update(Message::Library(LibMsg::Open(
            cycle,
            first_id,
            LibFrom::Timeline,
        )));
        for i in 0..5 {
            let px = vec![(i * 41) as u8; 2560 * 1707 * 4];
            s.viewer
                .show_decoded(files.clone(), i, header, (2560, 1707, px), None);
        }
        s.viewer.index = 0;
        for _ in 0..24 {
            clock += Duration::from_millis(16);
            grow_ms.push(draw_ui_frame(&mut s, clock, size, &mut r));
        }
    }

    // Slide soak (120 rapid Next/Previous steps x 12 frames).
    let mut slide_ms = Vec::with_capacity(1_440);
    for step in 0..120 {
        let go = if (step / 4) % 2 == 0 {
            Go::Next
        } else {
            Go::Previous
        };
        let _ = s.update(Message::Viewer(ViewMsg::Go(go)));
        for _ in 0..12 {
            clock += Duration::from_millis(16);
            slide_ms.push(draw_ui_frame(&mut s, clock, size, &mut r));
        }
    }

    clock += Duration::from_secs(5);
    let _ = s.update(Message::Tick(clock));
    assert!(
        !s.animating(),
        "idle clock must stop after Viewer soak settles"
    );
    let _ = library::Which::Timeline;

    let rest = summarize(rest_ms);
    let grow = summarize(grow_ms);
    let slide = summarize(slide_ms);
    println!(
        "PERF stress_viewer_rest_ms p50={:.3} p95={:.3} max={:.3}",
        rest.p50, rest.p95, rest.max
    );
    println!(
        "PERF stress_viewer_grow_ms p50={:.3} p95={:.3} max={:.3}",
        grow.p50, grow.p95, grow.max
    );
    println!(
        "PERF stress_viewer_slide_ms p50={:.3} p95={:.3} max={:.3}",
        slide.p50, slide.p95, slide.max
    );
    if !cfg!(debug_assertions) {
        assert!(
            grow.p95 <= 16.0 && slide.p95 <= 16.0,
            "Viewer soak p95 exceeded 16 ms (grow {:.2}, slide {:.2})",
            grow.p95,
            slide.p95
        );
    }
}

struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn below(&mut self, n: usize) -> usize {
        if n == 0 {
            0
        } else {
            (self.next() % n as u64) as usize
        }
    }
}

fn mutate_bytes(rng: &mut Rng, seed: &[u8], dict: &[&[u8]]) -> Vec<u8> {
    let mut v = seed.to_vec();
    for _ in 0..1 + rng.below(5) {
        let n = v.len();
        match rng.below(6) {
            0 if n > 0 => {
                let i = rng.below(n);
                v[i] ^= 1 << rng.below(8);
            }
            1 if n > 0 => {
                let i = rng.below(n);
                v[i] = rng.next() as u8;
            }
            2 => {
                let i = rng.below(n + 1);
                let k = rng.below(12);
                let ins: Vec<u8> = (0..k).map(|_| rng.next() as u8).collect();
                v.splice(i..i, ins);
            }
            3 if n > 0 => {
                let a = rng.below(n);
                let b = (a + 1 + rng.below(32)).min(n);
                v.drain(a..b);
            }
            4 if !dict.is_empty() => {
                let t = dict[rng.below(dict.len())];
                let i = rng.below(n + 1);
                v.splice(i..i, t.iter().copied());
            }
            _ if n > 0 => v.truncate(rng.below(n)),
            _ => {}
        }
    }
    v.truncate(64 * 1024);
    v
}

/// Hostile files (0-byte, truncated, pixel-bomb JPEG, RTL, non-UTF-8) + deterministic mutation fuzzing.
#[test]
#[ignore = "stress soak: run with --release --ignored --nocapture"]
fn stress_hostile_inputs_and_offline_fuzz() {
    let dir = std::env::temp_dir().join(format!("nyra-stress-hostile-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();

    // Minimal valid 8x8 JPEG + pixel-bomb patched SOF0 (16000x16000 in < 1 KiB).
    let tiny_jpg = lucidra_media::image::testing::solid_jpeg(8, 8, [40, 80, 120]);
    let mut bomb_jpg = tiny_jpg.clone();
    if let Some(pos) = bomb_jpg.windows(2).position(|w| w == [0xff, 0xc0])
        && pos + 9 < bomb_jpg.len()
    {
        bomb_jpg[pos + 5..pos + 7].copy_from_slice(&16000u16.to_be_bytes());
        bomb_jpg[pos + 7..pos + 9].copy_from_slice(&16000u16.to_be_bytes());
    }

    #[cfg_attr(not(unix), allow(unused_mut))]
    let mut paths: Vec<PathBuf> = vec![
        dir.join("empty.jpg"),
        dir.join("empty.png"),
        dir.join("empty.mp4"),
        dir.join("trunc.jpg"),
        dir.join("bomb-16k.jpg"),
        dir.join("مرحبا-عربي-2026.jpg"),
        dir.join("mixed-\u{202e}RTL-test\u{202c}-صورة.jpg"),
    ];
    let payloads: Vec<&[u8]> = vec![
        b"",
        b"",
        b"",
        &tiny_jpg[..tiny_jpg.len().min(32)],
        &bomb_jpg,
        &tiny_jpg,
        &tiny_jpg,
    ];
    for (p, data) in paths.iter().zip(payloads.iter()) {
        std::fs::write(p, data).unwrap();
    }

    #[cfg(unix)]
    {
        use std::ffi::OsString;
        use std::os::unix::ffi::OsStringExt;
        let bad_name = OsString::from_vec(b"nonutf8-\xff\xfe.jpg".to_vec());
        let bad_path = dir.join(bad_name);
        std::fs::write(&bad_path, &tiny_jpg).unwrap();
        paths.push(bad_path);
    }

    // 1. Probe + open every hostile path under a time bound, asserting zero panics.
    let _pool = Pool::new(2);
    let ticket = Ticket::new();
    for p in &paths {
        let bytes = std::fs::read(p).unwrap();
        let t0 = Instant::now();
        let _ = probe::probe(&bytes, p);
        let mut steps = 0usize;
        media::open(p, (1920, 1080), &ticket, |_| steps += 1);
        let dt = t0.elapsed();
        assert!(
            dt < Duration::from_secs(2),
            "hostile file {:?} took {:?} (> 2s)",
            p.file_name(),
            dt
        );
        let _ = steps;
    }

    // 2. Corrupt/empty settings TOML never panics.
    let bad_toml = dir.join("settings.toml");
    for sample in [
        "",
        "\0\0\0",
        "[[[[broken",
        "appearance = { mode = 99999999999999999999 }",
    ] {
        std::fs::write(&bad_toml, sample).unwrap();
        let _ = lucidra_core::settings::load(&bad_toml);
    }

    // 3. Std-only deterministic fuzz loop over search::parse and image::probe::probe.
    let iters: usize = std::env::var("NYRA_FUZZ_ITERS")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(3_000);
    let max_secs: Option<u64> = std::env::var("NYRA_FUZZ_SECS")
        .ok()
        .and_then(|v| v.parse().ok());
    let dict: &[&[u8]] = &[
        b"type:",
        b"year:",
        b"date:",
        b"OR",
        b"AND",
        b"\"",
        b"-",
        "\u{202e}".as_bytes(),
        "مرحبا".as_bytes(),
        b"\xff\xd8\xff",
        b"\x89PNG",
        b"\xff\xc0",
        b"\0\0\0\0",
    ];
    let q_seeds: &[&[u8]] = &[
        b"petra type:image year:2020..2025",
        b"\"wadi rum\" -type:video OR is:ultrawide",
        "فلسطين type:image".as_bytes(),
    ];
    let img_seeds: &[&[u8]] = &[&tiny_jpg, &bomb_jpg, b"\x89PNG\r\n\x1a\n"];

    let mut rng = Rng(0x5eed_2026_1217_0001);
    let started = Instant::now();
    let mut ran = 0usize;
    while if let Some(s) = max_secs {
        started.elapsed() < Duration::from_secs(s)
    } else {
        ran < iters
    } {
        let q_bytes = mutate_bytes(&mut rng, q_seeds[ran % q_seeds.len()], dict);
        let q_str = String::from_utf8_lossy(&q_bytes);
        let t_q = Instant::now();
        let res_q = catch_unwind(AssertUnwindSafe(|| lucidra_library::search::parse(&q_str)));
        assert!(res_q.is_ok(), "search::parse panicked on {q_str:?}");
        assert!(
            t_q.elapsed() < Duration::from_secs(2),
            "search::parse slow on len={}",
            q_str.len()
        );

        let i_bytes = mutate_bytes(&mut rng, img_seeds[ran % img_seeds.len()], dict);
        let t_i = Instant::now();
        let res_i = catch_unwind(AssertUnwindSafe(|| {
            probe::probe(&i_bytes, Path::new("fuzz.jpg"))
        }));
        assert!(
            res_i.is_ok(),
            "probe::probe panicked on {} bytes",
            i_bytes.len()
        );
        assert!(t_i.elapsed() < Duration::from_secs(2), "probe::probe slow");
        ran += 1;
    }

    let _ = std::fs::remove_dir_all(&dir);
    println!(
        "PERF stress_hostile_fuzz_iters={ran} elapsed_ms={:.1}",
        started.elapsed().as_secs_f64() * 1e3
    );
}
