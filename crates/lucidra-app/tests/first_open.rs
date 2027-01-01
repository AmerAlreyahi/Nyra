// SPDX-License-Identifier: GPL-3.0-or-later
//! The first photo of a session (docs/specs/first-open.md): the glass pipeline is made while the
//! library is idle (AC-FO-2) so the frame in which the photo appears does not compile it, and the
//! trace is off unless asked for (AC-FO-3). The Viewer's cover (AC-FO-1) is tested in
//! `viewer.rs`; the timings are in `first_open_perf.rs`.
use std::collections::HashSet;
use std::ffi::OsString;
use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::sync::{Mutex, MutexGuard};

use iced::{Element, Size};
use lucidra_app::app::{Message, State};
use lucidra_app::library::{From, Msg, Thumb};
use lucidra_app::warm::{Phase, Step, Warm};
use lucidra_core::settings::{Settings, ThemeMode};
use lucidra_kit::glass::{self, STATS};
use lucidra_kit::testing::mock::{Scene, handle};
use lucidra_kit::testing::{self, Direction, ThemeId, gpu};
use lucidra_library::db::Root;
use lucidra_library::{Catalog, Dir, Item, Kind};

/// The glass flags are process-wide: one test at a time, from a known start.
fn one() -> MutexGuard<'static, ()> {
    static ONE: Mutex<()> = Mutex::new(());
    let g = ONE.lock().unwrap_or_else(|e| e.into_inner());
    glass::force_support(None);
    glass::set_enabled(true);
    // (a hardware adapter: no probe thread, no second wgpu instance in a test)
    glass::assume_hardware();
    g
}

/// AC-FO-2: nothing before the first step; then probe, draw one empty primitive, done; and once
/// done it never draws again.
#[test]
fn ac_fo_2_the_warm_up_runs_once_in_three_steps() {
    let _g = one();
    let mut w = Warm::default();
    assert_eq!(w.phase, Phase::Waiting);
    assert!(!w.drawing(), "nothing is drawn at start");
    let _ = w.step(Step::Start, false);
    assert_eq!(w.phase, Phase::Probing);
    let _ = w.step(Step::Draw, false);
    assert!(w.drawing());
    let _ = w.step(Step::End, false);
    assert_eq!((w.phase, w.drawing()), (Phase::Done, false));
    // (a late or repeated step changes nothing)
    let _ = w.step(Step::Start, false);
    assert_eq!(w.phase, Phase::Done);
}

/// AC-FO-2: no warm-up where the Viewer is already up, glass is off (Reduce transparency), the
/// pipeline exists, or the adapter is a software rasteriser (no glass there).
#[test]
fn ac_fo_2_no_warm_up_where_there_is_nothing_to_warm() {
    let _g = one();
    let ends = |mut w: Warm, busy: bool| {
        let _ = w.step(Step::Start, busy);
        let _ = w.step(Step::Draw, busy);
        let drew = w.drawing();
        let _ = w.step(Step::End, busy);
        (drew, w.phase)
    };
    assert_eq!(
        ends(Warm::default(), true),
        (false, Phase::Done),
        "viewer up"
    );
    glass::set_enabled(false);
    assert_eq!(
        ends(Warm::default(), false),
        (false, Phase::Done),
        "glass off"
    );
    glass::set_enabled(true);
    glass::force_support(Some(true));
    assert_eq!(
        ends(Warm::default(), false),
        (false, Phase::Done),
        "already made"
    );
    glass::force_support(None);
    glass::note_adapter(iced::wgpu::DeviceType::Cpu);
    assert_eq!(
        ends(Warm::default(), false),
        (false, Phase::Done),
        "software"
    );
    assert_eq!(ends(Warm::default(), false).1, Phase::Done);
}

/// AC-FO-2, on the GPU: drawing the warm-up's empty primitive makes the glass pipeline (before
/// any photo or any chrome asked for glass) and puts nothing on screen; drawing it again makes
/// no second one.
#[test]
fn ac_fo_2_the_empty_primitive_makes_the_pipeline_and_shows_nothing() {
    let _g = one();
    let Some(mut r) = gpu::renderer() else {
        assert!(
            std::env::var_os("LUCIDRA_REQUIRE_GPU").is_none(),
            "LUCIDRA_REQUIRE_GPU: no wgpu adapter"
        );
        eprintln!("first_open: no wgpu adapter, skipped");
        return;
    };
    let size = Size::new(200.0, 120.0);
    let frame = |r: &mut iced::Renderer| {
        gpu::frame(
            r,
            || -> Element<'static, ()> { glass::warm() },
            size,
            1.0,
            ThemeId::Sapphire,
            Direction::Ltr,
        )
    };
    let before = STATS.pipelines.load(Ordering::Relaxed);
    assert_eq!(glass::support(), None, "not made yet");
    let (_, _, first, _) = frame(&mut r);
    assert_eq!(STATS.pipelines.load(Ordering::Relaxed), before + 1);
    assert!(glass::support().is_some(), "the device's answer is known");
    let (_, _, second, _) = frame(&mut r);
    assert_eq!(STATS.pipelines.load(Ordering::Relaxed), before + 1, "once");
    assert_eq!(STATS.draws.load(Ordering::Relaxed), 0, "no glass was drawn");
    assert_eq!(first, second, "and nothing shows (the same bare frame)");
    let bare = first.chunks(4).all(|p| p == &first[..4]);
    assert!(
        bare,
        "one colour all over: the empty primitive draws no pixel"
    );
}

/// AC-FO-3: the trace prints nothing unless `LUCIDRA_TRACE_OPEN` is set.
#[test]
fn ac_fo_3_the_open_trace_is_off_by_default() {
    if std::env::var_os("LUCIDRA_TRACE_OPEN").is_none() {
        assert!(!lucidra_app::trace::on());
    }
}

/// A catalog of `n` photos in one folder (`/pics/IMG_0000.jpg` …; never read).
// ponytail: a copy of `library_perf.rs`'s `catalog`, smaller; one shared test helper when a third
// test file needs it.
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
    for i in 0..n {
        let mut id = [0u8; 32];
        id[..8].copy_from_slice(&(i as u64).to_le_bytes());
        cat.items.push(Item {
            id,
            kind: Kind::Image,
            dir: 0,
            name: OsString::from(format!("IMG_{i:04}.jpg")).into_boxed_os_str(),
            size: 3_000_000,
            width: 6000,
            height: 4000,
            date: 20_400 * 86_400 - i as i64 * 17_000,
            modified: 20_400 * 86_400 - i as i64 * 17_000,
            duration_ms: 0,
            favorite: false,
            file: 0,
        });
        cat.dirs[0].items.push(i as u32);
        cat.timeline.push(i as u32);
    }
    cat
}

/// The middle of the frame holds many colours (a picture, not the stage colour).
fn textured(w: u32, h: u32, px: &[u8]) -> bool {
    let mut seen = HashSet::new();
    for y in h / 4..h * 3 / 4 {
        for x in w / 4..w * 3 / 4 {
            let i = ((y * w + x) * 4) as usize;
            seen.insert([px[i], px[i + 1], px[i + 2]]);
        }
    }
    seen.len() >= 300
}

/// AC-FO-1: the first frame after the click on a tile whose thumbnail the grid holds already
/// shows that picture (scaled up), before the photo's file has been read; with no thumbnail the
/// frame is the bare stage, as it was for every first open.
#[test]
fn ac_fo_1_the_first_frame_after_the_click_shows_the_cached_thumbnail() {
    let size = Size::new(1280.0, 800.0);
    let first_frame = |with_thumb: bool| {
        let mut settings = Settings::default();
        settings.appearance.mode = ThemeMode::Dark;
        let mut s = State::new(settings);
        s.window_size = size;
        s.viewer.viewport = size;
        s.library.show(catalog(3));
        let it = s.library.catalog.clone().unwrap().items[1].clone();
        if with_thumb {
            let handle = handle(Scene::Sunset, 320, 213, 4);
            let thumb = Thumb::Picture {
                handle,
                w: 320,
                h: 213,
                final_: true,
                tier: 320,
            };
            s.library.thumbs.insert(it.id, thumb, 320 * 213 * 4);
        }
        let _ = s.update(Message::Library(Msg::Open(1, it.id, From::Timeline)));
        assert!(s.viewer.shown, "the Viewer opened");
        // (the very next frame: the pool has not been heard from)
        let (w, h, px) = testing::render_rgba(
            || lucidra_app::view::view(&s),
            size,
            1.0,
            ThemeId::Sapphire,
            Direction::Ltr,
        );
        textured(w, h, &px)
    };
    assert!(first_frame(true), "the cached thumbnail is drawn at once");
    assert!(!first_frame(false), "no thumbnail: the bare stage");
}

/// Click on a tile → first Viewer frame with a picture, on the GPU (lavapipe where there is none),
/// with the thumbnail as the cover and the glass pipeline warmed: the app's update of the click
/// and the first frame after it, then a steady one. `cargo test --release -p lucidra-app --test
/// first_open -- --ignored --nocapture`.
#[test]
#[ignore = "a measurement: run with --release --ignored --nocapture"]
fn ac_fo_1_click_to_first_picture_ms() {
    let _g = one();
    let Some(mut r) = gpu::renderer() else {
        println!("PERF first_open no GPU adapter: skipped");
        return;
    };
    let size = Size::new(1440.0, 900.0);
    let mut settings = Settings::default();
    settings.appearance.mode = ThemeMode::Dark;
    let mut s = State::new(settings);
    s.window_size = size;
    s.viewer.viewport = size;
    s.library.show(catalog(3));
    let id = s.library.catalog.clone().unwrap().items[1].id;
    let thumb = Thumb::Picture {
        handle: handle(Scene::Sunset, 320, 213, 4),
        w: 320,
        h: 213,
        final_: true,
        tier: 320,
    };
    s.library.thumbs.insert(id, thumb, 320 * 213 * 4);
    let frame = |r: &mut iced::Renderer, s: &State| {
        gpu::frame(
            r,
            || lucidra_app::view::view(s),
            size,
            1.0,
            ThemeId::Sapphire,
            Direction::Ltr,
        )
        .3
        .as_secs_f64()
            * 1e3
    };
    // the library has been up a while: its frames drawn, the glass pipeline warmed
    for _ in 0..3 {
        frame(&mut r, &s);
    }
    for _ in 0..2 {
        let el = || -> Element<'static, ()> { glass::warm() };
        gpu::frame(&mut r, el, size, 1.0, ThemeId::Sapphire, Direction::Ltr);
    }
    let t = std::time::Instant::now();
    let _ = s.update(Message::Library(Msg::Open(1, id, From::Timeline)));
    let update = t.elapsed().as_secs_f64() * 1e3;
    let frames: Vec<f64> = (0..4).map(|_| frame(&mut r, &s)).collect();
    println!(
        "PERF first_open click_update_ms {update:.2}; first_frames_ms (the first with the cover) {:?}",
        frames
            .iter()
            .map(|f| (f * 10.0).round() / 10.0)
            .collect::<Vec<_>>()
    );
}
