// SPDX-License-Identifier: GPL-3.0-or-later
//! Liquid Glass on the GPU (docs/specs/chrome-and-scale.md, AC-CHROME-*): the Viewer's and the
//! Player's real `view` drawn by iced's wgpu renderer offscreen (Mesa's lavapipe where there is no
//! GPU, as in CI), so the glass the CPU goldens cannot show is drawn, checked and measured.
//!
//! - `LUCIDRA_REQUIRE_GPU=1`: a missing adapter fails instead of skipping.
//! - `LUCIDRA_GLASS_PNG=1`: writes the renders to `docs/design/glass/` (1440 × 900, a 2× toolbar
//!   crop, glass and flat side by side) for the owner to look at.
//! - `LUCIDRA_GLASS_MEASURE=<frames>`: prints frame times with glass and without (`docs/perf.md`).
use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::time::Duration;

use iced::Size;
use lucidra_app::app::State;
use lucidra_core::settings::{Settings, ThemeMode};
use lucidra_kit::glass::STATS;
use lucidra_kit::testing::mock::{Scene, handle, rgba};
use lucidra_kit::testing::{self, Direction, ThemeId, gpu};
use lucidra_media::image::orient::Orientation;
use lucidra_media::image::{Format, Header};

const SIZE: Size = Size::new(1440.0, 900.0);

fn settings() -> Settings {
    let mut s = Settings::default();
    s.appearance.mode = ThemeMode::Dark;
    s.window.maximized = true;
    s
}

/// The Viewer showing a 1920 px decode of `scene` (3rd of 128), chrome shown.
fn viewer(scene: Scene) -> State {
    let mut s = State::new(settings());
    s.window_size = SIZE;
    s.viewer.viewport = SIZE;
    let (w, h) = (1920u32, 1280u32);
    let files = (0..128)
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
        (w, h, rgba(scene, w, h, 1)),
        None,
    );
    s
}

/// The Player at 0:12:41 of 1:48:02 over the design's beach frame, chrome shown.
fn player() -> State {
    let mut s = State::new(settings());
    s.window_size = SIZE;
    let v = &mut s.video;
    v.shown = true;
    v.viewport = SIZE;
    v.still = Some(handle(Scene::Beach, 1600, 900, 11));
    v.path = Some(PathBuf::from("/films/Episode 3 · The Pass.mkv"));
    v.loaded = true;
    v.duration = Some(6482.0);
    v.position = 761.0;
    s
}

fn draw(r: &mut iced::Renderer, s: &State, scale: f32) -> (u32, u32, Vec<u8>, Duration) {
    gpu::frame(
        r,
        || lucidra_app::view::view(s),
        SIZE,
        scale,
        ThemeId::Sapphire,
        Direction::Ltr,
    )
}

/// The mean absolute difference of two RGBA images inside `rect` (px).
fn diff(a: &[u8], b: &[u8], w: u32, rect: (u32, u32, u32, u32)) -> f64 {
    let (x0, y0, rw, rh) = rect;
    let mut sum = 0u64;
    for y in y0..y0 + rh {
        for x in x0..x0 + rw {
            let i = ((y * w + x) * 4) as usize;
            for k in 0..3 {
                sum += u64::from(a[i + k].abs_diff(b[i + k]));
            }
        }
    }
    sum as f64 / f64::from(rw * rh * 3)
}

fn crop(px: &[u8], w: u32, rect: (u32, u32, u32, u32)) -> Vec<u8> {
    let (x0, y0, rw, rh) = rect;
    let mut out = Vec::with_capacity((rw * rh * 4) as usize);
    for y in y0..y0 + rh {
        let i = ((y * w + x0) * 4) as usize;
        out.extend_from_slice(&px[i..i + (rw * 4) as usize]);
    }
    out
}

fn out_dir() -> Option<PathBuf> {
    std::env::var_os("LUCIDRA_GLASS_PNG").map(|_| {
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../docs/design/glass");
        std::fs::create_dir_all(&dir).unwrap();
        dir
    })
}

/// The bottom toolbar's band (1× px): the centre of the window's last 70 px.
const TOOLBAR: (u32, u32, u32, u32) = (520, 840, 400, 48);

/// AC-CHROME-2 / -4 / -7 / -8, on the GPU: the chrome draws real glass (it differs from the flat
/// fill where it lies over the photo), one pipeline is made lazily, a still photo is blurred once
/// (a second identical frame rebuilds nothing), Reduce transparency draws no glass; the renders
/// and the frame times for the owner.
#[test]
fn ac_chrome_glass_on_the_gpu() {
    let Some(mut r) = gpu::renderer() else {
        assert!(
            std::env::var_os("LUCIDRA_REQUIRE_GPU").is_none(),
            "LUCIDRA_REQUIRE_GPU: no wgpu adapter"
        );
        eprintln!("glass_gpu: no wgpu adapter, skipped");
        return;
    };
    let out = out_dir();
    for (name, scene) in [("bright", Scene::Mountains), ("dark", Scene::CityNight)] {
        let mut s = viewer(scene);
        // (the view applies the settings: Reduce transparency is how glass is turned off)
        s.settings.appearance.reduce_transparency = true;
        // (a first frame: iced uploads the photo while it draws, so it shows from the next)
        let _ = draw(&mut r, &s, 1.0);
        let draws = STATS.draws.load(Ordering::Relaxed);
        let (w, h, flat, _) = draw(&mut r, &s, 1.0);
        assert_eq!(
            STATS.draws.load(Ordering::Relaxed),
            draws,
            "AC-CHROME-8: Reduce transparency draws no glass"
        );
        s.settings.appearance.reduce_transparency = false;
        let (_, _, glassy, _) = draw(&mut r, &s, 1.0);
        let drawn = STATS.draws.load(Ordering::Relaxed) - draws;
        // back, title, captions, previous, next, the toolbar (macOS: the window buttons are the
        // system's traffic lights, so no captions surface; CI run 47784635437)
        let surfaces = if cfg!(target_os = "macos") { 5 } else { 6 };
        assert!(
            drawn >= surfaces,
            "AC-CHROME-2: every chrome surface is glass ({drawn})"
        );
        assert_eq!(
            STATS.pipelines.load(Ordering::Relaxed),
            1,
            "one pipeline, made lazily"
        );
        let d = diff(&flat, &glassy, w, TOOLBAR);
        assert!(
            d > 2.0,
            "AC-CHROME-4: the toolbar shows glass, not the flat fill ({d:.2})"
        );
        // a still photo: the next frame draws the glass again but blurs nothing
        let rebuilds = STATS.rebuilds.load(Ordering::Relaxed);
        let _ = draw(&mut r, &s, 1.0);
        assert_eq!(
            STATS.rebuilds.load(Ordering::Relaxed),
            rebuilds,
            "AC-CHROME-7: a still backdrop is blurred once"
        );
        if let Some(dir) = &out {
            let p = |n: &str| dir.join(format!("viewer-{name}-{n}.png"));
            testing::write_png(&p("glass-1440x900"), w, h, &glassy).unwrap();
            testing::write_png(&p("flat-1440x900"), w, h, &flat).unwrap();
            let (w2, _, two, _) = draw(&mut r, &s, 2.0);
            let band = (
                TOOLBAR.0 * 2 - 120,
                TOOLBAR.1 * 2 - 24,
                TOOLBAR.2 * 2 + 240,
                140,
            );
            testing::write_png(
                &p("glass-toolbar@2x"),
                band.2,
                band.3,
                &crop(&two, w2, band),
            )
            .unwrap();
            s.settings.appearance.reduce_transparency = true;
            let (_, _, two_flat, _) = draw(&mut r, &s, 2.0);
            s.settings.appearance.reduce_transparency = false;
            testing::write_png(
                &p("flat-toolbar@2x"),
                band.2,
                band.3,
                &crop(&two_flat, w2, band),
            )
            .unwrap();
        }
    }
    let p = player();
    let _ = draw(&mut r, &p, 1.0);
    let (w, h, still, _) = draw(&mut r, &p, 1.0);
    if let Some(dir) = &out {
        testing::write_png(&dir.join("player-glass-1440x900.png"), w, h, &still).unwrap();
    }
    // the glass face follows the theme: Daylight's light glass with dark labels
    if let Some(dir) = &out {
        for (name, scene) in [("bright", Scene::Mountains), ("dark", Scene::CityNight)] {
            let mut s = viewer(scene);
            s.settings.appearance.mode = ThemeMode::Light;
            let light = |r: &mut iced::Renderer, scale: f32| {
                gpu::frame(
                    r,
                    || lucidra_app::view::view(&s),
                    SIZE,
                    scale,
                    ThemeId::Daylight,
                    Direction::Ltr,
                )
            };
            let _ = light(&mut r, 1.0);
            let (w, h, px, _) = light(&mut r, 1.0);
            testing::write_png(
                &dir.join(format!("viewer-{name}-glass-daylight-1440x900.png")),
                w,
                h,
                &px,
            )
            .unwrap();
            let (w2, _, two, _) = light(&mut r, 2.0);
            let band = (
                TOOLBAR.0 * 2 - 120,
                TOOLBAR.1 * 2 - 24,
                TOOLBAR.2 * 2 + 240,
                140,
            );
            testing::write_png(
                &dir.join(format!("viewer-{name}-glass-daylight-toolbar@2x.png")),
                band.2,
                band.3,
                &crop(&two, w2, band),
            )
            .unwrap();
        }
    }
    if let Some(n) = std::env::var_os("LUCIDRA_GLASS_MEASURE") {
        let n: usize = n.to_string_lossy().parse().unwrap_or(20);
        let mut s = viewer(Scene::Mountains);
        let mut best = |r: &mut iced::Renderer, on: bool, scale: f32| {
            s.settings.appearance.reduce_transparency = !on;
            (0..n)
                .map(|_| draw(r, &s, scale).3)
                .min()
                .unwrap_or_default()
        };
        // a backdrop that changes every frame (as a playing video's does): two photos in turn,
        // so each glass frame recomposes and re-blurs its regions
        let mut other = viewer(Scene::CityNight);
        for scale in [1.0, 2.0] {
            let mut changing = |r: &mut iced::Renderer, on: bool| {
                other.settings.appearance.reduce_transparency = !on;
                (0..n)
                    .map(|i| match i % 2 {
                        0 => draw(r, &other, scale).3,
                        _ => {
                            let mut m = viewer(Scene::Mountains);
                            m.settings.appearance.reduce_transparency = !on;
                            draw(r, &m, scale).3
                        }
                    })
                    .min()
                    .unwrap_or_default()
            };
            let (cf, cg) = (changing(&mut r, false), changing(&mut r, true));
            println!(
                "glass_gpu measure ({}x, backdrop changing every frame, best of {n}): flat {:.1} ms, glass {:.1} ms",
                scale,
                cf.as_secs_f64() * 1e3,
                cg.as_secs_f64() * 1e3
            );
            let flat = best(&mut r, false, scale);
            let glassy = best(&mut r, true, scale);
            println!(
                "glass_gpu measure ({}x, still photo, best of {n}): flat {:.1} ms, glass {:.1} ms",
                scale,
                flat.as_secs_f64() * 1e3,
                glassy.as_secs_f64() * 1e3
            );
        }
    }
}
