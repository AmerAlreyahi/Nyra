// SPDX-License-Identifier: GPL-3.0-or-later
//! Glass outside media and the soft fades, on the GPU (ADR 0008 amendment 2026-12-12; spike
//! `spikes/glass-snapshot/`; `docs/design/motion.md`): the app's real `view` drawn by iced's wgpu
//! renderer offscreen (lavapipe in CI), its widget state kept from frame to frame as a window
//! keeps it.
//!
//! - AC-GLASS-SNAP-1..3: a right-click menu over the library grid frosts a snapshot of the window
//!   taken once per open; nothing else in the frame changes; Reduce transparency draws the flat
//!   card.
//! - AC-FADE-6: the menu fades in from clear, and the Viewer's chrome fades out, on the GPU.
//!
//! - `LUCIDRA_REQUIRE_GPU=1`: a missing adapter fails instead of skipping.
//! - `LUCIDRA_GLASS_PNG=1`: writes the renders to `docs/design/glass/` for the owner.
//! - `LUCIDRA_GLASS_MEASURE=<frames>`: prints the frame times (`docs/perf.md`).
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use iced::{Point, Size};
use lucidra_app::app::{Message, State};
use lucidra_app::context::{self as ctx, Place};
use lucidra_app::library::{self, Thumb};
use lucidra_core::settings::{Settings, ThemeMode};
use lucidra_kit::glass::STATS;
use lucidra_kit::testing::gpu::{self, Kept};
use lucidra_kit::testing::mock::{self, Scene, rgba};
use lucidra_kit::testing::{self, Direction, ThemeId};
use lucidra_library::db::{self, Facts, Row};
use lucidra_library::{Catalog, Kind, catalog};
use lucidra_media::image::orient::Orientation;
use lucidra_media::image::probe::days_from_civil;
use lucidra_media::image::{Format, Header};

const SIZE: Size = Size::new(1280.0, 800.0);

fn today() -> i64 {
    days_from_civil(2025, 12, 6)
}

/// One photo of the mock library (as `tests/library.rs`'s, fewer kinds).
fn put(root: i64, rel: &str, aspect: f32, taken: i64, n: usize) -> Row {
    let (w, h) = match aspect >= 1.0 {
        true => (4000, (4000.0 / aspect) as u32),
        false => ((4000.0 * aspect) as u32, 4000),
    };
    let mut id = [0u8; 32];
    id[..8].copy_from_slice(&(n as u64 + 1).to_le_bytes());
    Row::Put {
        root,
        rel: rel.into(),
        mtime: taken * 1000,
        facts: Box::new(Facts {
            id,
            kind: Kind::Image,
            ext: "jpg".into(),
            size: 3_100_000 + n as u64 * 7919,
            width: Some(w),
            height: Some(h),
            orientation: Some(1),
            duration_ms: None,
            taken_at: Some(taken),
            modified_at: taken * 1000,
            camera: None,
            title: None,
            artist: None,
            album: None,
            track_no: None,
            disc_no: None,
            year: None,
            audio_codec: None,
        }),
    }
}

/// A library of 60 photos over a few days (the Timeline full of thumbnails).
fn mock_catalog() -> Catalog {
    static DIR: OnceLock<PathBuf> = OnceLock::new();
    let dir = DIR.get_or_init(|| {
        let d = std::env::temp_dir().join(format!("lucidra-glass-menu-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let (mut w, _) = db::open(&d, db::BUSY).unwrap();
        let root = (w.add_root(Path::new("/home/amer/Pictures")).unwrap())
            .unwrap()
            .id;
        let day0 = today();
        let rows: Vec<Row> = (0..60)
            .map(|n| {
                let rel = format!("2026/Wadi Rum trip/IMG_{:04}.jpg", 2041 + n);
                let aspect = [1.5, 0.75, 1.33, 1.9, 1.0][n % 5];
                let day = -(n as i64 / 9);
                put(
                    root,
                    &rel,
                    aspect,
                    (day0 + day) * 86_400 + 60_000 - n as i64,
                    n,
                )
            })
            .collect();
        w.apply(&rows).unwrap();
        w.sweep(root).unwrap();
        d
    });
    catalog::load(&db::open_reader(dir).unwrap()).unwrap()
}

fn state(theme: ThemeId) -> State {
    let mut settings = Settings::default();
    settings.appearance.mode = match theme {
        ThemeId::Daylight => ThemeMode::Light,
        ThemeId::Sapphire => ThemeMode::Dark,
    };
    let mut s = State::new(settings);
    s.window_size = SIZE;
    let lib = &mut s.library;
    lib.show(mock_catalog());
    lib.today = today();
    let cat = lib.catalog.clone().unwrap();
    for (n, it) in cat.items.iter().enumerate() {
        let (w, h) = match it.aspect() >= 1.0 {
            true => (320, (320.0 / it.aspect()).round() as u32),
            false => ((320.0 * it.aspect()).round() as u32, 320),
        };
        let seed = n as u64 % 7;
        let thumb = Thumb::Picture {
            handle: mock::handle(Scene::pick(seed), w, h, seed),
            w,
            h,
            final_: true,
        };
        lib.thumbs.insert(it.id, thumb, 1000);
    }
    s
}

/// The Viewer over a photo, chrome shown (for the chrome's fade).
fn viewer() -> State {
    let mut settings = Settings::default();
    settings.appearance.mode = ThemeMode::Dark;
    let mut s = State::new(settings);
    s.window_size = SIZE;
    s.viewer.viewport = SIZE;
    let (w, h) = (1920u32, 1280u32);
    let files = (0..12)
        .map(|i| PathBuf::from(format!("/photos/IMG_{:04}.jpg", 2039 + i)))
        .collect();
    s.viewer.show_decoded(
        files,
        2,
        Header {
            format: Format::Jpeg,
            width: 4080,
            height: 2720,
            orientation: Orientation::UPRIGHT,
            file_bytes: 3_100_000,
        },
        (w, h, rgba(Scene::Mountains, w, h, 1)),
        None,
    );
    s
}

fn out_dir() -> Option<PathBuf> {
    std::env::var_os("LUCIDRA_GLASS_PNG").map(|_| {
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../docs/design/glass");
        std::fs::create_dir_all(&dir).unwrap();
        dir
    })
}

fn crop(px: &[u8], w: u32, (x0, y0, rw, rh): (u32, u32, u32, u32)) -> Vec<u8> {
    let mut out = Vec::with_capacity((rw * rh * 4) as usize);
    for y in y0..y0 + rh {
        let i = ((y * w + x0) * 4) as usize;
        out.extend_from_slice(&px[i..i + (rw * 4) as usize]);
    }
    out
}

/// Mean absolute RGB difference of two frames inside `rect` and outside it.
fn diff(a: &[u8], b: &[u8], w: u32, rect: iced::Rectangle) -> (f64, f64) {
    let (mut i_sum, mut i_n, mut o_sum, mut o_n) = (0u64, 0u64, 0u64, 0u64);
    for (i, (pa, pb)) in a.chunks(4).zip(b.chunks(4)).enumerate() {
        let p = Point::new((i as u32 % w) as f32, (i as u32 / w) as f32);
        let d: u64 = (0..3).map(|k| u64::from(pa[k].abs_diff(pb[k]))).sum();
        match rect.contains(p) {
            true => (i_sum, i_n) = (i_sum + d, i_n + 3),
            false => (o_sum, o_n) = (o_sum + d, o_n + 3),
        }
    }
    (
        i_sum as f64 / i_n.max(1) as f64,
        o_sum as f64 / o_n.max(1) as f64,
    )
}

fn ms(d: Duration) -> f64 {
    d.as_secs_f64() * 1e3
}

#[test]
fn ac_glass_snap_and_fades_on_the_gpu() {
    let Some(mut r) = gpu::renderer() else {
        assert!(
            std::env::var_os("LUCIDRA_REQUIRE_GPU").is_none(),
            "LUCIDRA_REQUIRE_GPU: no wgpu adapter"
        );
        eprintln!("glass_menu_gpu: no wgpu adapter, skipped");
        return;
    };
    let out = out_dir();
    let measure: Option<usize> =
        std::env::var_os("LUCIDRA_GLASS_MEASURE").and_then(|n| n.to_string_lossy().parse().ok());
    for theme in ThemeId::ALL {
        let mut s = state(theme);
        let mut kept = Kept::default();
        let draw = |r: &mut iced::Renderer, s: &State, kept: &mut Kept| {
            gpu::frame_kept(
                r,
                kept,
                || lucidra_app::view::view(s),
                SIZE,
                1.0,
                theme,
                Direction::Ltr,
            )
        };
        // the page (thumbnails upload while it draws; this thread now draws with wgpu)
        let _ = draw(&mut r, &s, &mut kept);
        let (w, _, page, page_t) = draw(&mut r, &s, &mut kept);
        assert!(!lucidra_kit::fade::cpu(), "the wgpu renderer was seen");
        // right-click a tile: the menu fades in from clear (140 ms), growing from the pointer
        let at = Point::new(520.0, 260.0);
        let tile = {
            let cat = s.library.catalog.as_ref().unwrap();
            Place::Tile {
                item: 3,
                id: cat.items[3].id,
                from: library::From::Timeline,
            }
        };
        let _ = s.update(Message::Ctx(ctx::Msg::Open(tile, at, false)));
        let t0 = Instant::now();
        assert!(s.fades.moving(), "AC-FADE-6: the menu fades in");
        let snaps = STATS.snapshots.load(Ordering::Relaxed);
        let mut fade = Vec::new();
        let mut captured_in = Vec::new();
        // (before the spring passes its place at ~100 ms, so each step is nearer than the last)
        for step in [20u64, 50, 80, 240] {
            let _ = s.update(Message::Tick(t0 + Duration::from_millis(step)));
            let f = draw(&mut r, &s, &mut kept);
            captured_in.push(STATS.snapshots.load(Ordering::Relaxed) - snaps);
            fade.push(f);
        }
        assert_eq!(
            captured_in,
            [1, 1, 1, 1],
            "AC-GLASS-SNAP-1: captured in the menu's first frame, once"
        );
        assert!(
            !s.fades.moving(),
            "AC-FADE-6: at rest after 220 ms: no clock"
        );
        let (_, _, glassy, _) = draw(&mut r, &s, &mut kept);
        assert_eq!(
            STATS.snapshots.load(Ordering::Relaxed),
            snaps + 1,
            "AC-GLASS-SNAP-1: one snapshot per open, kept while it is open"
        );
        // a still backdrop: later frames capture, upload and blur nothing
        let (uploads, rebuilds) = (
            STATS.uploads.load(Ordering::Relaxed),
            STATS.rebuilds.load(Ordering::Relaxed),
        );
        let (_, _, _, steady_t) = draw(&mut r, &s, &mut kept);
        assert_eq!(
            (
                STATS.uploads.load(Ordering::Relaxed),
                STATS.rebuilds.load(Ordering::Relaxed),
                STATS.snapshots.load(Ordering::Relaxed)
            ),
            (uploads, rebuilds, snaps + 1),
            "AC-GLASS-SNAP-1: a still snapshot is blurred once"
        );
        // the flat card (Reduce transparency) in the same place: only the menu differs
        s.settings.appearance.reduce_transparency = true;
        let (_, _, flat, flat_t) = draw(&mut r, &s, &mut kept);
        s.settings.appearance.reduce_transparency = false;
        let menu = lucidra_app::view::context::placed(
            s.ctx.as_ref().expect("a menu is open"),
            &s,
            lucidra_app::i18n::s(),
        );
        let (inside, outside) = diff(&flat, &glassy, w, menu.expand(4.0));
        assert!(
            inside > 2.0,
            "AC-GLASS-SNAP-2: the menu is glass, not the flat card ({inside:.2})"
        );
        assert!(
            outside < 0.05,
            "AC-GLASS-SNAP-2: nothing outside the menu changes ({outside:.3})"
        );
        // the capture frame itself: around the menu it is the same frame as the menu at rest
        // (the page with its right-clicked tile ringed), pixel for pixel
        let (_, around) = diff(&fade[0].2, &glassy, w, menu.expand(4.0));
        assert!(
            around < 0.05,
            "AC-GLASS-SNAP-2: the frame that captures changes nothing outside the menu \
             ({around:.3})"
        );
        // the fade: clear → full, each step nearer the open menu
        let toward: Vec<f64> = fade
            .iter()
            .map(|f| diff(&f.2, &glassy, w, menu.expand(4.0)).0)
            .collect();
        assert!(
            toward.windows(2).all(|p| p[1] <= p[0] + 0.5) && toward[3] < 0.5,
            "AC-FADE-6: the menu comes in step by step ({toward:?})"
        );
        // dismissed: it fades out over 120 ms, the page live again at once
        let _ = s.update(Message::Ctx(ctx::Msg::Close));
        assert!(s.ctx.is_none() && s.fades.leaving.is_some());
        let t1 = Instant::now();
        let _ = s.update(Message::Tick(t1 + Duration::from_millis(50)));
        let (_, _, leaving, _) = draw(&mut r, &s, &mut kept);
        let _ = s.update(Message::Tick(t1 + Duration::from_millis(130)));
        let (_, _, gone, _) = draw(&mut r, &s, &mut kept);
        assert!(s.fades.leaving.is_none() && !s.fades.moving());
        let (half, _) = diff(&leaving, &glassy, w, menu);
        assert!(half > 1.0, "AC-FADE-6: half gone at 50 ms ({half:.2})");
        let (after, rest) = diff(&gone, &page, w, menu.expand(4.0));
        assert!(
            after < 0.5 && rest < 0.05,
            "gone after 120 ms ({after:.2}, {rest:.3})"
        );
        let tag = theme.id();
        println!(
            "glass_menu_gpu {tag}: page {:.1} ms, flat menu {:.1} ms, glass menu {:.1} ms; \
             open (fade frames, first captures) {:?} ms",
            ms(page_t),
            ms(flat_t),
            ms(steady_t),
            fade.iter()
                .map(|f| (ms(f.3) * 10.0).round() / 10.0)
                .collect::<Vec<_>>()
        );
        if let Some(n) = measure {
            let best = |r: &mut iced::Renderer, s: &State, kept: &mut Kept| {
                (0..n).map(|_| draw(r, s, kept).3).min().unwrap_or_default()
            };
            let mut open = state(theme);
            let _ = draw(&mut r, &open, &mut Kept::default());
            let _ = open.update(Message::Ctx(ctx::Msg::Open(
                {
                    let cat = open.library.catalog.as_ref().unwrap();
                    Place::Tile {
                        item: 3,
                        id: cat.items[3].id,
                        from: library::From::Timeline,
                    }
                },
                at,
                false,
            )));
            let _ = open.update(Message::Tick(Instant::now() + Duration::from_secs(1)));
            let mut k = Kept::default();
            // a new open each time: the snapshot is taken in each frame
            let (first, capture) = (0..n)
                .map(|_| {
                    let t = draw(&mut r, &open, &mut Kept::default()).3;
                    (t, STATS.snapshot_us.load(Ordering::Relaxed))
                })
                .min()
                .unwrap_or_default();
            let _ = draw(&mut r, &open, &mut k);
            let glass_t = best(&mut r, &open, &mut k);
            open.settings.appearance.reduce_transparency = true;
            let flat_t = best(&mut r, &open, &mut k);
            let none = state(theme);
            let page_t = best(&mut r, &none, &mut Kept::default());
            println!(
                "glass_menu_gpu measure {tag} (1x, best of {n}): page {:.1} ms, flat menu {:.1} \
                 ms, glass menu {:.1} ms, open frame with capture {:.1} ms (capture {:.1} ms)",
                ms(page_t),
                ms(flat_t),
                ms(glass_t),
                ms(first),
                capture as f64 / 1e3
            );
        }
        if let Some(dir) = &out {
            let p = |n: &str| dir.join(format!("library-menu-{n}-{tag}.png"));
            testing::write_png(&p("glass-1280x800"), w, SIZE.height as u32, &glassy).unwrap();
            testing::write_png(&p("flat-1280x800"), w, SIZE.height as u32, &flat).unwrap();
            let band = (
                (menu.x - 60.0) as u32,
                (menu.y - 40.0) as u32,
                (menu.width + 120.0) as u32,
                (menu.height + 80.0).min(SIZE.height - menu.y + 40.0) as u32,
            );
            for (i, f) in fade.iter().enumerate() {
                testing::write_png(
                    &p(&format!("fade-in-{}", i + 1)),
                    band.2,
                    band.3,
                    &crop(&f.2, w, band),
                )
                .unwrap();
            }
            testing::write_png(
                &p("fade-out-50ms"),
                band.2,
                band.3,
                &crop(&leaving, w, band),
            )
            .unwrap();
        }
    }
    // the Viewer's chrome fades out after its idle time (180 ms), on its glass
    let mut v = viewer();
    let mut kept = Kept::default();
    let draw = |r: &mut iced::Renderer, s: &State, kept: &mut Kept| {
        gpu::frame_kept(
            r,
            kept,
            || lucidra_app::view::view(s),
            SIZE,
            1.0,
            ThemeId::Sapphire,
            Direction::Ltr,
        )
    };
    let _ = draw(&mut r, &v, &mut kept);
    let (w, _, shown, _) = draw(&mut r, &v, &mut kept);
    let t0 = Instant::now();
    // (the Viewer was opened without an update: its chrome's fader is put where an update
    // opening it puts it, shown)
    v.fades.viewer.jump(true, t0);
    v.fades.viewer.set(false, t0);
    v.viewer.chrome = false;
    let mut frames = Vec::new();
    for step in [60u64, 120, 180, 240] {
        let _ = v.update(Message::Tick(t0 + Duration::from_millis(step)));
        frames.push(draw(&mut r, &v, &mut kept).2);
    }
    assert!(
        !v.fades.moving(),
        "AC-FADE-6: the chrome's clock stops when it is gone"
    );
    let toolbar = iced::Rectangle::new(Point::new(340.0, 730.0), Size::new(600.0, 64.0));
    let from_shown: Vec<f64> = frames
        .iter()
        .map(|f| diff(f, &shown, w, toolbar).0)
        .collect();
    let from_gone: Vec<f64> = frames
        .iter()
        .map(|f| diff(f, &frames[3], w, toolbar).0)
        .collect();
    assert!(
        from_shown.windows(2).all(|p| p[1] >= p[0] - 0.5)
            && from_shown[0] > 0.5
            && from_gone[0] > 0.5
            && from_gone[1] > 0.2,
        "AC-FADE-6: the chrome fades out step by step ({from_shown:?}, {from_gone:?})"
    );
    if let Some(n) = measure {
        // a frame of the Viewer at rest vs mid-fade (its chrome at ~60 %): what a fade costs
        let mut v = viewer();
        let mut kept = Kept::default();
        let _ = draw(&mut r, &v, &mut kept);
        let best = |r: &mut iced::Renderer, v: &State, kept: &mut Kept| {
            (0..n).map(|_| draw(r, v, kept).3).min().unwrap_or_default()
        };
        let rest = best(&mut r, &v, &mut kept);
        let t = Instant::now();
        v.fades.viewer.jump(true, t);
        v.fades.viewer.set(false, t);
        v.fades.viewer.tick(t + Duration::from_millis(60));
        let mid = best(&mut r, &v, &mut kept);
        println!(
            "glass_menu_gpu measure viewer chrome (1x, best of {n}): at rest {:.1} ms, \
             mid-fade {:.1} ms (alpha {:.2})",
            ms(rest),
            ms(mid),
            v.fades.viewer.alpha()
        );
    }
    if let Some(dir) = &out {
        let band = (300, 700, 680, 100);
        testing::write_png(
            &dir.join("viewer-chrome-fade-out-0.png"),
            band.2,
            band.3,
            &crop(&shown, w, band),
        )
        .unwrap();
        for (i, f) in frames.iter().enumerate() {
            testing::write_png(
                &dir.join(format!("viewer-chrome-fade-out-{}.png", i + 1)),
                band.2,
                band.3,
                &crop(f, w, band),
            )
            .unwrap();
        }
    }
}
