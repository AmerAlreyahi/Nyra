// SPDX-License-Identifier: GPL-3.0-or-later
//! AC-FP-11 timing (docs/perf.md "Floating player"): a Timeline frame with 100,000 items drawn
//! by iced's wgpu renderer offscreen (Mesa's lavapipe where there is no GPU), while the grid is
//! flung, with and without the floating pill over it; and the CPU side (update + view build).
//! `cargo test --release -p lucidra-app --test float_player_perf -- --ignored --nocapture`.
use std::ffi::OsString;
use std::path::PathBuf;
use std::time::Instant;

use iced::Size;
use lucidra_app::app::{Message, State};
use lucidra_app::library::{Msg, Which};
use lucidra_core::settings::{GridLayout, Settings, ThemeMode};
use lucidra_kit::testing::{Direction, ThemeId, gpu};
use lucidra_library::db::Root;
use lucidra_library::{Catalog, Dir, Item, Kind};

const SIZE: Size = Size::new(1280.0, 800.0);

fn catalog(n: usize) -> Catalog {
    let mut cat = Catalog {
        roots: vec![Root {
            id: 1,
            path: PathBuf::from("/pics"),
            added_at: 0,
            last_scan_at: Some(0),
        }],
        root_dirs: vec![0],
        dirs: vec![Dir {
            root: 0,
            parent: None,
            name: OsString::new(),
            children: Vec::new(),
            items: Vec::new(),
            total: n as u32,
            bytes: 0,
        }],
        ..Catalog::default()
    };
    let sizes = [(4000, 3000), (3000, 4000), (1920, 1080), (4000, 4000)];
    for i in 0..n {
        let (width, height) = sizes[i % sizes.len()];
        let mut id = [0u8; 32];
        id[..8].copy_from_slice(&(i as u64).to_le_bytes());
        cat.items.push(Item {
            id,
            kind: Kind::Image,
            dir: 0,
            name: OsString::from(format!("IMG_{i:06}.jpg")).into_boxed_os_str(),
            size: 3_000_000,
            width,
            height,
            date: 20_400 * 86_400 - i as i64 * 17_000,
            duration_ms: 0,
        });
        cat.dirs[0].items.push(i as u32);
        cat.timeline.push(i as u32);
    }
    cat
}

fn stats(mut v: Vec<f64>) -> String {
    v.sort_by(f64::total_cmp);
    let p = |q: f64| v[((v.len() - 1) as f64 * q) as usize];
    format!(
        "p50 {:.2} ms, p95 {:.2} ms, max {:.2} ms",
        p(0.5),
        p(0.95),
        p(1.0)
    )
}

/// A song in the queue, playing (the pill shows over the Timeline).
fn song(s: &mut State) {
    use lucidra_app::player::{Msg as P, Track};
    let path = PathBuf::from("/music/Glass Harbour.flac");
    s.player.queue.add([Track::new(path.clone())]);
    s.player.queue.play(0);
    let _ = s.update(Message::Player(P::Engine(lucidra_player::Event::Started {
        path,
        duration: Some(248.0),
    })));
    s.player.paused = false;
    s.player.position = 112.0;
}

#[test]
#[ignore = "a measurement: run with --release --ignored --nocapture"]
fn ac_fp_11_timeline_frame_with_and_without_the_pill() {
    let mut settings = Settings::default();
    settings.appearance.mode = ThemeMode::Dark;
    let mut s = State::new(settings);
    s.window_size = SIZE;
    let cache = std::env::temp_dir().join(format!("lucidra-fp-perf-{}", std::process::id()));
    s.library.attach_cache(cache.clone());
    s.library.show(catalog(100_000));
    let width = 958.0;
    let height = s
        .library
        .layout(Which::Timeline, width, GridLayout::Justified)
        .height;
    let frames: usize = std::env::var("LUCIDRA_FP_FRAMES")
        .ok()
        .and_then(|n| n.parse().ok())
        .unwrap_or(200);
    let mut r = gpu::renderer();
    match &r {
        Some(r) => println!("PERF fp renderer {}", gpu::name(r)),
        None => println!("PERF fp no GPU adapter: CPU side only"),
    }
    for with in [false, true] {
        if with {
            song(&mut s);
            assert!(s.float_shown().is_some());
        }
        let (mut cpu, mut gpu_ms) = (Vec::new(), Vec::new());
        for k in 0..frames {
            let y = (k as f32 * 2357.0) % (height - 900.0);
            let t = Instant::now();
            let _ = s.update(Message::Library(Msg::Scrolled(
                Which::Timeline,
                y,
                900.0,
                width,
            )));
            drop(lucidra_app::view::view(&s));
            cpu.push(t.elapsed().as_secs_f64() * 1e3);
            if let Some(r) = r.as_mut() {
                let (_, _, _, took) = gpu::frame(
                    r,
                    || lucidra_app::view::view(&s),
                    SIZE,
                    1.0,
                    ThemeId::Sapphire,
                    Direction::Ltr,
                );
                gpu_ms.push(took.as_secs_f64() * 1e3);
            }
        }
        let label = if with { "with_pill" } else { "without" };
        println!("PERF fp_cpu_update_view_100k {label} {}", stats(cpu));
        if !gpu_ms.is_empty() {
            println!("PERF fp_gpu_frame_100k {label} {}", stats(gpu_ms));
        }
    }
    let _ = std::fs::remove_dir_all(cache);
}
