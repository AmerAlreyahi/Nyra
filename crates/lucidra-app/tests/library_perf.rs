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
            modified: 20_400 * 86_400 - i as i64 * 17_000,
            duration_ms: 42_000,
            favorite: false,
            file: 0,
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

/// A fling through the whole grid: 2,000 scroll steps, each the update a scroll sends and the
/// view the window builds. Returns the two times (ms) of every step.
fn fling(s: &mut State, height: f32, width: f32) -> (Vec<f64>, Vec<f64>) {
    let (mut updates, mut views) = (Vec::new(), Vec::new());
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
        let e = lucidra_app::view::view(s);
        let grid = lucidra_app::view::library::timeline_grid(
            s,
            lucidra_app::i18n::s(),
            // (the card width whose grid is `width`: rail 44 + 8, padding 24)
            iced::Size::new(width + 76.0, 900.0),
            GridLayout::Justified,
        );
        drop((e, grid));
        views.push(t.elapsed().as_secs_f64() * 1e3);
    }
    (updates, views)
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
    let (updates, views) = fling(&mut s, height, width);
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

/// AC-MR-8: the same fling with thumbnails arriving as it goes (6 a step, made just now, so each
/// fades in over 120 ms with the frame clock's tick between steps), against the same fling with
/// the fades off (the CPU renderer's instant path). The view is what the UI thread builds.
#[test]
#[ignore = "a measurement: run with --release --ignored --nocapture"]
fn ac_mr_8_a_scroll_with_thumbnails_fading_in_100k_items() {
    use lucidra_app::library::Inbox;
    use lucidra_media::image::Rgba;
    let width = 958.0;
    for fades in [false, true] {
        lucidra_kit::fade::set_cpu(!fades);
        lucidra_kit::glass::assume_hardware();
        lucidra_kit::motion::set_reduced(false);
        let mut s = State::new(Settings::default());
        s.library.show(catalog(100_000));
        let height = s
            .library
            .layout(Which::Timeline, width, GridLayout::Justified)
            .height;
        let cat = s.library.catalog.clone().unwrap();
        let (mut views, mut ticks, mut fading_max) = (Vec::new(), Vec::new(), 0usize);
        for k in 0..2000usize {
            let y = (k as f32 * 2357.0) % (height - 900.0);
            let _ = s.update(Message::Library(Msg::Scrolled(
                Which::Timeline,
                y,
                900.0,
                width,
            )));
            // six thumbnails arrive for what is on screen now
            let first = (y / height * s.library.order.len() as f32) as usize;
            for j in 0..6 {
                let i = s.library.order[(first + j * 3).min(s.library.order.len() - 1)];
                let px = Rgba {
                    width: 8,
                    height: 8,
                    pixels: vec![120; 8 * 8 * 4],
                };
                let _ = s.update(Message::Library(Msg::In(Inbox::Thumb(
                    cat.items[i as usize].id,
                    Some(std::sync::Arc::new(px)),
                    true,
                    900,
                ))));
            }
            let t = Instant::now();
            s.library.tick(Instant::now());
            ticks.push(t.elapsed().as_secs_f64() * 1e3);
            fading_max = fading_max.max(usize::from(s.library.fading()));
            let t = Instant::now();
            let e = lucidra_app::view::view(&s);
            let grid = lucidra_app::view::library::timeline_grid(
                &s,
                lucidra_app::i18n::s(),
                iced::Size::new(width + 76.0, 900.0),
                GridLayout::Justified,
            );
            drop((e, grid));
            views.push(t.elapsed().as_secs_f64() * 1e3);
        }
        println!(
            "PERF scroll_fades_100k fades={fades} view_build {} | tick {}",
            stats(views),
            stats(ticks)
        );
    }
}

/// AC-VT-5: the same fling alone, then while three threads grab frames of a film (the thumbnail
/// pool at full tilt): the UI thread's update and view times must not move. The film is
/// `LUCIDRA_VT_FILM` (default: the 4K HEVC fixture). Needs libmpv.
#[test]
#[ignore = "a measurement: run with --release --ignored --nocapture"]
fn ac_vt_5_a_scroll_while_films_are_grabbed() {
    use std::sync::atomic::{AtomicBool, Ordering};
    let film = std::env::var_os("LUCIDRA_VT_FILM").map_or_else(
        || {
            PathBuf::from(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/../../tests/fixtures/media/video/hevc-4k.mp4"
            ))
        },
        PathBuf::from,
    );
    assert!(
        film.is_file(),
        "no film at {} (scripts/fixtures.sh)",
        film.display()
    );
    let mut s = State::new(Settings::default());
    s.library.show(catalog(100_000));
    let width = 958.0;
    let height = s
        .library
        .layout(Which::Timeline, width, GridLayout::Justified)
        .height;
    fling(&mut s, height, width); // (warm)
    let (u0, v0) = fling(&mut s, height, width);
    let stop = AtomicBool::new(false);
    // (the grabs run in the helper process, as in the app: ADR 0018)
    lucidra_player::mpv::grab::child::set_executable(
        std::path::PathBuf::from(env!("CARGO_BIN_EXE_nyra")),
        vec!["--grab-helper".into()],
    );
    let scratch = std::env::temp_dir().join(format!("lucidra-vt-perf-{}", std::process::id()));
    let grabs = std::sync::atomic::AtomicUsize::new(0);
    let (u1, v1) = std::thread::scope(|sc| {
        for _ in 0..3 {
            sc.spawn(|| {
                while !stop.load(Ordering::Relaxed) {
                    let got = lucidra_player::mpv::grab::child::frames(
                        &film,
                        &scratch,
                        &|| false,
                        &mut |_| true,
                    );
                    assert!(got.is_ok(), "{got:?}");
                    grabs.fetch_add(1, Ordering::Relaxed);
                }
            });
        }
        std::thread::sleep(std::time::Duration::from_millis(500));
        let r = fling(&mut s, height, width);
        stop.store(true, Ordering::Relaxed);
        r
    });
    println!("PERF scroll_update_alone {}", stats(u0));
    println!("PERF scroll_update_while_grabbing {}", stats(u1));
    println!("PERF view_build_alone {}", stats(v0));
    println!(
        "PERF view_build_while_grabbing {} ({} grabs ran)",
        stats(v1),
        grabs.load(Ordering::Relaxed)
    );
    let _ = std::fs::remove_dir_all(scratch);
}

/// Sorting 100,000 items by each key, either way, and the frame after it.
#[test]
#[ignore = "a measurement: run with --release --ignored --nocapture"]
fn ac_so_10_sorting_100k_items() {
    use lucidra_app::context;
    use lucidra_core::sorting::SortPage;
    let mut s = State::new(Settings::default());
    let mut cat = catalog(100_000);
    for (i, item) in cat.items.iter_mut().enumerate() {
        // (names, sizes and dates in no order)
        let k = (i as u64).wrapping_mul(2_654_435_761) % 100_003;
        item.name = OsString::from(format!("Photo {k} été.jpg")).into_boxed_os_str();
        item.size = 50_000 + k * 97;
        item.modified = item.date - (k as i64) * 1000;
    }
    // (the photos measured already, AC-SO-11, each with its own answer)
    cat.held = (0..100_000u32)
        .map(|i| i.wrapping_mul(97) % 12_000_000 + 1)
        .collect();
    s.library.show(cat);
    let menu = iced::Rectangle::new(iced::Point::new(800.0, 90.0), iced::Size::new(170.0, 32.0));
    let rows = SortPage::Timeline.keys().len();
    let pick = |s: &mut State, row: usize| {
        let _ = s.update(Message::SortMenuAt(SortPage::Timeline, Some(menu)));
        let t = Instant::now();
        let _ = s.update(Message::Ctx(context::Msg::Pick(row)));
        let sorted = t.elapsed().as_secs_f64() * 1e3;
        let t = Instant::now();
        drop(lucidra_app::view::view(s));
        (sorted, t.elapsed().as_secs_f64() * 1e3)
    };
    for (row, key) in SortPage::Timeline.keys().iter().enumerate() {
        for way in [1, 0] {
            let (by, frame) = pick(&mut s, row);
            let (turned, _) = pick(&mut s, rows + way);
            println!(
                "PERF sort key={key:?} way={way} ms={by:.1} turn_ms={turned:.1} view_ms={frame:.2}"
            );
        }
        assert_eq!(s.library.sort(SortPage::Timeline).key, *key);
    }
}
