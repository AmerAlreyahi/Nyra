// SPDX-License-Identifier: GPL-3.0-or-later
//! AC-LIB-10 timing (docs/perf.md "Library — first slice"): the CPU side of a Timeline frame with
//! 100,000 items — the update a scroll sends, the thumbnail requests it makes, and the view it
//! builds (only the rows on screen and one screen around them) — plus a relayout at a new width.
//! `cargo test --release -p lucidra-app --test library_perf -- --ignored --nocapture`.
use std::ffi::OsString;
use std::path::PathBuf;
use std::time::Instant;

use lucidra_app::app::{Message, State};
use lucidra_app::library::{Msg, Which};
use lucidra_core::settings::{GridLayout, Settings};
use lucidra_library::db::Root;
use lucidra_library::{Catalog, Dir, Item, Kind};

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
    let sizes = [
        (4000, 3000),
        (3000, 4000),
        (1920, 1080),
        (4000, 4000),
        (5120, 1440),
    ];
    for i in 0..n {
        let (width, height) = sizes[i % sizes.len()];
        let mut id = [0u8; 32];
        id[..8].copy_from_slice(&(i as u64).to_le_bytes());
        cat.items.push(Item {
            id,
            kind: if i % 10 == 3 {
                Kind::Video
            } else {
                Kind::Image
            },
            dir: 0,
            name: OsString::from(format!("IMG_{i:06}.jpg")).into_boxed_os_str(),
            size: 3_000_000,
            width,
            height,
            // ~5 a day, newest first
            date: 20_400 * 86_400 - i as i64 * 17_000,
            duration_ms: 42_000,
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
        "p50 {:.3} ms, p99 {:.3} ms, max {:.3} ms",
        p(0.5),
        p(0.99),
        p(1.0)
    )
}

#[test]
#[ignore = "a measurement: run with --release --ignored --nocapture"]
fn ac_lib_10_a_timeline_frame_with_100k_items() {
    let mut s = State::new(Settings::default());
    let cache = std::env::temp_dir().join(format!("lucidra-perf-{}", std::process::id()));
    s.library.attach_cache(cache.clone());
    let t = Instant::now();
    s.library.show(catalog(100_000));
    println!(
        "PERF order_and_sections_ms={:.1}",
        t.elapsed().as_secs_f64() * 1e3
    );
    let width = 958.0;
    for mode in [GridLayout::Justified, GridLayout::Square] {
        let t = Instant::now();
        let g = s.library.layout(Which::Timeline, width, mode);
        println!(
            "PERF layout_100k mode={mode:?} ms={:.2} rows={} height={:.0}",
            t.elapsed().as_secs_f64() * 1e3,
            g.rows.len(),
            g.height
        );
    }
    let height = s
        .library
        .layout(Which::Timeline, width, GridLayout::Justified)
        .height;
    let (mut updates, mut views) = (Vec::new(), Vec::new());
    // a fling through the whole grid: 2,000 scroll steps
    for k in 0..2000 {
        let y = (k as f32 * 2357.0) % (height - 900.0);
        let t = Instant::now();
        let _ = s.update(Message::Library(Msg::Scrolled(
            Which::Timeline,
            y,
            900.0,
            width,
        )));
        updates.push(t.elapsed().as_secs_f64() * 1e3);
        let t = Instant::now();
        // the window's view, and the grid the Timeline's `responsive` builds at layout
        let e = lucidra_app::view::view(&s);
        let grid = lucidra_app::view::library::timeline_grid(
            &s,
            lucidra_app::i18n::s(),
            // (the card width whose grid is `width`: rail 44 + 8, padding 24)
            iced::Size::new(width + 76.0, 900.0),
            GridLayout::Justified,
        );
        drop((e, grid));
        views.push(t.elapsed().as_secs_f64() * 1e3);
    }
    println!("PERF scroll_update_100k {}", stats(updates));
    println!("PERF view_build_100k {}", stats(views));
    // a window resize: a relayout per width
    let mut relayouts = Vec::new();
    for w in 0..60 {
        let t = Instant::now();
        let _ = s.library.layout(
            Which::Timeline,
            900.0 + w as f32 * 10.0,
            GridLayout::Justified,
        );
        relayouts.push(t.elapsed().as_secs_f64() * 1e3);
    }
    println!("PERF relayout_100k {}", stats(relayouts));
    let _ = std::fs::remove_dir_all(cache);
}
