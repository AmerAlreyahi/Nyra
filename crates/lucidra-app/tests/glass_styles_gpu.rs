// SPDX-License-Identifier: GPL-3.0-or-later
//! The three glass styles on the GPU (docs/specs/glass-styles.md, AC-GS-*): the Viewer's real
//! `view`, the floating player and a photo menu drawn by iced's wgpu renderer offscreen (Mesa's
//! lavapipe where there is no GPU, as in CI).
//!
//! - `LUCIDRA_REQUIRE_GPU=1`: a missing adapter fails instead of skipping.
//! - `LUCIDRA_GLASS_PNG=1`: writes the renders to `docs/design/glass-styles/` (2× crops of the
//!   same regions as `docs/design/glass-options/crops/`, and a sheet per scene with the reference
//!   crop on the left, the render on the right).
//! - `LUCIDRA_GLASS_MEASURE=<frames>`: prints the per-frame cost of each style (`docs/perf.md`).
use std::path::PathBuf;
use std::sync::atomic::Ordering;

use iced::widget::{container, stack};
use iced::{Element, Size};
use lucidra_app::app::State;
use lucidra_app::viewer::zoom::{Mode, View};
use lucidra_core::settings::{GlassStyle, Settings, ThemeMode};
use lucidra_kit::context_menu::{self, Face, Row};
use lucidra_kit::float_player::{self as fp, FloatPlayer, Press, Words};
use lucidra_kit::glass::{self, STATS};
use lucidra_kit::icon::Icon;
use lucidra_kit::testing::mock::{Scene, handle, rgba};
use lucidra_kit::testing::{self, Direction, ThemeId, gpu};
use lucidra_media::image::orient::Orientation;
use lucidra_media::image::{Format, Header};

const SIZE: Size = Size::new(1440.0, 900.0);
const STYLES: [(GlassStyle, &str); 3] = [
    (GlassStyle::Tinted, "tinted"),
    (GlassStyle::Liquid, "liquid"),
    (GlassStyle::Smoked, "smoked"),
];
/// The reference crops' regions at 2× (`docs/design/glass-options/crops`): the bottom toolbar
/// (as `glass_gpu`'s `TOOLBAR` band), the top bar, the player pill, the photo menu.
const BOTTOM: (u32, u32, u32, u32) = (520 * 2 - 120, 840 * 2 - 24, 1040, 140);
const TOP: (u32, u32, u32, u32) = (0, 0, 980, 150);
const PLAYER: (u32, u32, u32, u32) = (0, 2 * (900 - 140), 1000, 280);
const MENU: (u32, u32, u32, u32) = (0, 0, 640, 820);

fn viewer(scene: Scene, light: bool, rtl: bool, style: GlassStyle) -> State {
    let mut settings = Settings::default();
    settings.appearance.mode = if light {
        ThemeMode::Light
    } else {
        ThemeMode::Dark
    };
    settings.appearance.glass = style;
    if rtl {
        settings.appearance.language = "ar".into();
    }
    settings.window.maximized = true;
    let mut s = State::new(settings);
    s.window_size = SIZE;
    s.viewer.viewport = SIZE;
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
        (1920, 1280, rgba(scene, 1920, 1280, 1)),
        None,
    );
    // the reference renders show the photo at 1.5 x its fit size, so that ridges lie under the
    // toolbar (a listed difference: the zoom readout then shows 113 %, not their 33 %)
    s.viewer.view = View {
        mode: Mode::Scale(0.75 * 1.5),
        pan: iced::Vector::ZERO,
    };
    s
}

/// A frame of `s` (the first draw uploads the photo, the second shows it).
fn draw_state(r: &mut iced::Renderer, s: &State, scale: f32) -> (u32, u32, Vec<u8>) {
    let id = if s.settings.appearance.mode == ThemeMode::Light {
        ThemeId::Daylight
    } else {
        ThemeId::Sapphire
    };
    let mut frame = || {
        gpu::frame(
            r,
            || lucidra_app::view::view(s),
            SIZE,
            scale,
            id,
            Direction::Ltr,
        )
    };
    let _ = frame();
    let (w, h, px, _) = frame();
    (w, h, px)
}

/// A 12-tile mock library as one picture (what the floating player floats over).
fn grid() -> iced::widget::image::Handle {
    // (one handle: a new one every frame would be uploaded again and never show)
    static GRID: std::sync::OnceLock<iced::widget::image::Handle> = std::sync::OnceLock::new();
    GRID.get_or_init(make_grid).clone()
}

fn make_grid() -> iced::widget::image::Handle {
    let (tw, th) = (256u32, 213u32);
    let (w, h) = (tw * 4, 640u32);
    let mut px = vec![24u8; (w * h * 4) as usize];
    for i in 0..12u32 {
        let tile = rgba(Scene::pick(u64::from(i)), tw, th, u64::from(i));
        let (x0, y0) = ((i % 4) * tw, (i / 4) * th);
        for y in 0..th {
            let to = (((y0 + y) * w + x0) * 4) as usize;
            let from = (y * tw * 4) as usize;
            px[to..to + (tw * 4) as usize].copy_from_slice(&tile[from..from + (tw * 4) as usize]);
        }
    }
    iced::widget::image::Handle::from_rgba(w, h, px)
}

fn words() -> Words {
    Words {
        previous: "Previous",
        play: "Play",
        pause: "Pause",
        next: "Next",
        expand: "Now playing",
        stop: "Stop",
    }
}

/// The floating player over the mock library, at the window's start-bottom corner.
fn player_scene() -> Element<'static, ()> {
    let p = FloatPlayer {
        size: fp::Size::Pill,
        art: Some(handle(Scene::Abstract, 96, 96, 3)),
        picture: None,
        title: "Blue in Green",
        byline: "Miles Davis · Kind of Blue",
        playing: true,
        siblings: (true, true),
        progress: 0.35,
        words: words(),
        width: 420.0,
    };
    glass::scope(stack![
        glass::contained(grid(), iced::Color::BLACK),
        lucidra_kit::chrome::placed(
            fp::float_player(p, |_: Press| ()),
            iced::alignment::Horizontal::Left,
            iced::alignment::Vertical::Bottom,
        ),
    ])
}

/// A photo's right-click menu over the sunset (the reference's rows).
fn menu_scene() -> Element<'static, ()> {
    use lucidra_kit::context_menu::separator;
    let r = |icon, label, hint, submenu, focused| {
        context_menu::row(Row {
            icon,
            label,
            hint,
            submenu,
            checked: false,
            focused,
            on_press: Some(()),
            on_enter: None,
        })
    };
    let rows = vec![
        r(Icon::ArrowUpRight, "Open with…", None, true, false),
        r(Icon::Copy, "Copy", Some("Ctrl+C"), false, true),
        r(Icon::Copy, "Copy path", None, false, false),
        separator(),
        r(Icon::Refresh, "Rotate", Some("R"), false, false),
        r(Icon::Wallpaper, "Set as wallpaper", None, false, false),
        separator(),
        r(Icon::FolderOpen, "Show in folder", None, false, false),
        r(Icon::Info, "Info", Some("I"), false, false),
        separator(),
        r(Icon::Trash, "Move to Trash", Some("Del"), false, false),
    ];
    let card = context_menu::card(Face::Glass, 220.0, (340.0, 600.0), rows);
    glass::scope(stack![
        glass::contained(handle(Scene::Sunset, 1440, 900, 5), iced::Color::BLACK),
        container(card).padding(iced::Padding {
            top: 20.0,
            left: 20.0,
            ..iced::Padding::ZERO
        }),
    ])
}

fn kit_frame(
    r: &mut iced::Renderer,
    scene: fn() -> Element<'static, ()>,
    scale: f32,
    theme: ThemeId,
    dir: Direction,
) -> (u32, u32, Vec<u8>) {
    let _ = gpu::frame(r, scene, SIZE, scale, theme, dir);
    let (w, h, px, _) = gpu::frame(r, scene, SIZE, scale, theme, dir);
    (w, h, px)
}

fn crop(px: &[u8], w: u32, (x0, y0, rw, rh): (u32, u32, u32, u32)) -> Vec<u8> {
    let mut out = Vec::with_capacity((rw * rh * 4) as usize);
    for y in y0..y0 + rh {
        let i = ((y * w + x0) * 4) as usize;
        out.extend_from_slice(&px[i..i + (rw * 4) as usize]);
    }
    out
}

fn px_at(px: &[u8], w: u32, x: u32, y: u32) -> [u8; 3] {
    let i = ((y * w + x) * 4) as usize;
    [px[i], px[i + 1], px[i + 2]]
}

fn luma(c: [u8; 3]) -> f32 {
    0.2126 * f32::from(c[0]) + 0.7152 * f32::from(c[1]) + 0.0722 * f32::from(c[2])
}

/// The mean absolute difference of two equally sized RGBA images inside `rect`.
fn diff(a: &[u8], b: &[u8], w: u32, (x0, y0, rw, rh): (u32, u32, u32, u32)) -> f64 {
    let mut sum = 0u64;
    for y in y0..y0 + rh {
        for x in x0..x0 + rw {
            let i = ((y * w + x) * 4) as usize;
            sum += (0..3)
                .map(|k| u64::from(a[i + k].abs_diff(b[i + k])))
                .sum::<u64>();
        }
    }
    sum as f64 / f64::from(rw * rh * 3)
}

fn out_dir() -> Option<PathBuf> {
    std::env::var_os("LUCIDRA_GLASS_PNG").map(|_| {
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../docs/design/glass-styles");
        std::fs::create_dir_all(&dir).unwrap();
        dir
    })
}

fn reference(name: &str) -> Option<(u32, u32, Vec<u8>)> {
    let p = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../docs/design/glass-options/crops")
        .join(name);
    testing::decode_png(&std::fs::read(p).ok()?).ok()
}

/// `reference` (left) and `mine` (right) on one canvas, for the element-by-element comparison.
fn sheet(reference: (u32, u32, Vec<u8>), mine: (u32, u32, &[u8]), to: &std::path::Path) {
    let (rw, rh, rp) = reference;
    let (mw, mh, mp) = mine;
    let (w, h) = (rw + 16 + mw, rh.max(mh));
    let mut out = vec![128u8; (w * h * 4) as usize];
    let mut put = |src: &[u8], sw: u32, sh: u32, x0: u32| {
        for y in 0..sh {
            let to = ((y * w + x0) * 4) as usize;
            let from = (y * sw * 4) as usize;
            out[to..to + (sw * 4) as usize].copy_from_slice(&src[from..from + (sw * 4) as usize]);
        }
    };
    put(&rp, rw, rh, 0);
    put(mp, mw, mh, rw + 16);
    testing::write_png(to, w, h, &out).unwrap();
}

#[test]
fn ac_gs_glass_styles_on_the_gpu() {
    let Some(mut r) = gpu::renderer() else {
        assert!(
            std::env::var_os("LUCIDRA_REQUIRE_GPU").is_none(),
            "LUCIDRA_REQUIRE_GPU: no wgpu adapter"
        );
        eprintln!("glass_styles_gpu: no wgpu adapter, skipped");
        return;
    };
    let out = out_dir();
    let pipelines = STATS.pipelines.load(Ordering::Relaxed);

    // --- AC-GS-1 / AC-GS-3: the three styles differ, switching makes no pipeline, and Liquid's
    // full-size content texture lives only while Liquid is chosen
    let mut bottoms = Vec::new();
    for (style, name) in STYLES {
        let s = viewer(Scene::Mountains, false, false, style);
        let (w, _, px) = draw_state(&mut r, &s, 2.0);
        let bytes = STATS.content_bytes.load(Ordering::Relaxed);
        let (px_w, px_h) = (u64::from(w), u64::from(px.len() as u32 / 4 / w));
        match style {
            GlassStyle::Liquid => {
                assert_eq!(
                    bytes,
                    px_w * px_h * 4,
                    "AC-GS-3: Liquid composes at full size"
                )
            }
            _ => assert_eq!(
                bytes,
                px_w.div_ceil(2) * px_h.div_ceil(2) * 4,
                "AC-GS-3: freed on switching away ({name}): the others compose at half size"
            ),
        }
        bottoms.push(crop(&px, w, BOTTOM));
    }
    for (i, j) in [(0, 1), (0, 2), (1, 2)] {
        let d = diff(
            &bottoms[i],
            &bottoms[j],
            BOTTOM.2,
            (0, 0, BOTTOM.2, BOTTOM.3),
        );
        assert!(d > 2.0, "AC-GS-1: styles {i} and {j} look alike ({d:.2})");
    }
    assert_eq!(
        STATS.pipelines.load(Ordering::Relaxed),
        pipelines.max(1),
        "AC-GS-1: switching styles makes no pipeline (one per run, lazily)"
    );

    // --- AC-GS-5: the outer edge's dark hairline is present along the toolbar's bottom and
    // right ends (it read a wrong texel and was missing there); AC-GS-7: Reduce transparency
    // draws the same flat card in every style
    let (flat_w, flat) = {
        let mut s = viewer(Scene::Mountains, false, false, GlassStyle::Tinted);
        s.settings.appearance.reduce_transparency = true;
        let (w, _, px) = draw_state(&mut r, &s, 1.0);
        for (style, name) in STYLES {
            let mut t = viewer(Scene::Mountains, false, false, style);
            t.settings.appearance.reduce_transparency = true;
            let (_, _, other) = draw_state(&mut r, &t, 1.0);
            // (not byte-exact: the first frames of a process differ in a few anti-aliased pixels)
            assert!(
                diff(&px, &other, w, (0, 0, w, 900)) < 0.05,
                "AC-GS-7: Reduce transparency draws today's flat card in {name}"
            );
        }
        (w, px)
    };
    let s = viewer(Scene::Mountains, false, false, GlassStyle::Tinted);
    let (w, _, glassy) = draw_state(&mut r, &s, 1.0);
    // the toolbar: centred, 44 px tall, ending EDGE above the window's bottom. Scan down the
    // centre column for the last row where glass differs from flat: the glass's bottom edge.
    let cx = w / 2;
    let rows = || (800..899u32).rev();
    let bottom = rows()
        .find(|&y| luma(px_at(&glassy, w, cx, y)) != luma(px_at(&flat, flat_w, cx, y)))
        .expect("the toolbar differs from the flat frame");
    // the hairline is the last row that differs from the flat frame, and it is darker than the
    // bare photo a few px further out (without it the last row is the glass's lit edge)
    let outside = luma(px_at(&flat, flat_w, cx, bottom + 3)) - luma(px_at(&glassy, w, cx, bottom));
    assert!(
        outside >= 3.0,
        "AC-GS-5: the dark outer hairline under the toolbar's bottom edge ({outside:.1})"
    );
    let my = bottom - 22;
    let right = (900..1100u32)
        .rev()
        .find(|&x| luma(px_at(&glassy, w, x, my)) != luma(px_at(&flat, flat_w, x, my)))
        .expect("the toolbar's right end");
    let outside = luma(px_at(&flat, flat_w, right + 3, my)) - luma(px_at(&glassy, w, right, my));
    assert!(
        outside >= 3.0,
        "AC-GS-5: the dark outer hairline at the toolbar's right end ({outside:.1})"
    );

    // --- AC-GS-6: no flat 1 px rim under the glass (kept: the rim's light shows at the edge)
    // (glass covers the rim wholly along the straight edges; the ring shows where its anti-aliased
    // edge is partly covered: the capsule's ends)
    let bar = (480, bottom - 46, 480, 50);
    lucidra_kit::chrome::keep_rim_under_glass(true);
    let (_, _, ringed) = draw_state(&mut r, &s, 1.0);
    lucidra_kit::chrome::keep_rim_under_glass(false);
    let d = diff(&ringed, &glassy, w, bar);
    assert!(
        d > 0.0,
        "AC-GS-6: keeping the flat rim would add a ring under the glass's edge ({d:.4}); without it none"
    );
    let (_, _, again) = draw_state(&mut r, &s, 1.0);
    assert!(
        diff(&again, &glassy, w, bar) < d / 2.0,
        "AC-GS-6: no flat rim is drawn under glass"
    );

    // --- the renders (goldens), the same regions as the reference crops
    let Some(dir) = out else {
        measure(&mut r);
        return;
    };
    for (style, name) in STYLES {
        let o = match style {
            GlassStyle::Tinted => "o5-accent",
            GlassStyle::Liquid => "o1-spike",
            GlassStyle::Smoked => "o6-smoke",
        };
        for (theme, light) in [("sapphire", false), ("daylight", true)] {
            for rtl in [false, true] {
                let dirn = if rtl { "rtl" } else { "ltr" };
                for (photo, scene) in [("bright", Scene::Mountains), ("dark", Scene::CityNight)] {
                    let s = viewer(scene, light, rtl, style);
                    let (w, _, px) = draw_state(&mut r, &s, 2.0);
                    for (part, rect, key) in [("crop", BOTTOM, "crop"), ("top", TOP, "top")] {
                        let c = crop(&px, w, rect);
                        let file = format!("viewer-{photo}-{theme}-{dirn}-{name}-{part}@2x.png");
                        testing::write_png(&dir.join(&file), rect.2, rect.3, &c).unwrap();
                        if !rtl {
                            let rf = format!("viewer-{photo}-{theme}-{o}-{key}@2x.png");
                            if let Some(rf) = reference(&rf) {
                                sheet(rf, (rect.2, rect.3, &c), &dir.join(format!("sheet-{file}")));
                            }
                        }
                    }
                }
                let id = if light {
                    ThemeId::Daylight
                } else {
                    ThemeId::Sapphire
                };
                let d = if rtl { Direction::Rtl } else { Direction::Ltr };
                glass::set_style(match style {
                    GlassStyle::Tinted => glass::Style::Tinted,
                    GlassStyle::Liquid => glass::Style::Liquid,
                    GlassStyle::Smoked => glass::Style::Smoked,
                });
                for (scene, name2, rect, key) in [
                    (
                        player_scene as fn() -> Element<'static, ()>,
                        "player-grid",
                        PLAYER,
                        "crop",
                    ),
                    (menu_scene, "menu-photo", MENU, "crop"),
                ] {
                    let (w, _, px) = kit_frame(&mut r, scene, 2.0, id, d);
                    let c = crop(&px, w, rect);
                    let file = format!("{name2}-{theme}-{dirn}-{name}-{key}@2x.png");
                    testing::write_png(&dir.join(&file), rect.2, rect.3, &c).unwrap();
                    if !rtl
                        && let Some(rf) = reference(&format!("{name2}-{theme}-{o}-{key}@2x.png"))
                    {
                        sheet(rf, (rect.2, rect.3, &c), &dir.join(format!("sheet-{file}")));
                    }
                }
            }
        }
    }
    glass::set_style(glass::Style::Tinted);
    measure(&mut r);
}

/// `LUCIDRA_GLASS_MEASURE=<n>`: wall time of a Viewer frame per style against the flat card, best
/// of n frames taken round-robin (the README way), at 1x and 2x: a still photo, and a backdrop
/// that changes every frame (a second photo in turn, as a playing video's does).
fn measure(r: &mut iced::Renderer) {
    let Some(n) = std::env::var_os("LUCIDRA_GLASS_MEASURE") else {
        return;
    };
    let n: usize = n.to_string_lossy().parse().unwrap_or(48);
    // (name, glass style, flat?)
    let mut kinds: Vec<(String, GlassStyle, bool)> = STYLES
        .iter()
        .map(|(st, name)| (name.to_string(), *st, false))
        .collect();
    kinds.push(("flat".into(), GlassStyle::Tinted, true));
    for scale in [1.0f32, 2.0] {
        let make = |scene, (_, st, flat): &(String, GlassStyle, bool)| {
            let mut s = viewer(scene, false, false, *st);
            s.settings.appearance.reduce_transparency = *flat;
            s
        };
        let a: Vec<State> = kinds.iter().map(|k| make(Scene::Mountains, k)).collect();
        let b: Vec<State> = kinds.iter().map(|k| make(Scene::CityNight, k)).collect();
        let frame = |r: &mut iced::Renderer, s: &State| {
            gpu::frame(
                r,
                || lucidra_app::view::view(s),
                SIZE,
                scale,
                ThemeId::Daylight,
                Direction::Ltr,
            )
            .3
        };
        for s in a.iter().chain(&b) {
            let _ = frame(r, s);
        }
        let mut still = vec![std::time::Duration::MAX; kinds.len()];
        let mut changing = still.clone();
        for i in 0..n {
            for k in 0..kinds.len() {
                still[k] = still[k].min(frame(r, &a[k]));
                changing[k] = changing[k].min(frame(r, if i % 2 == 0 { &a[k] } else { &b[k] }));
            }
        }
        for (k, (name, _, _)) in kinds.iter().enumerate() {
            println!(
                "glass_styles measure ({scale}x, best of {n}): {name:7} still {:6.1} ms  changing {:6.1} ms",
                still[k].as_secs_f64() * 1e3,
                changing[k].as_secs_f64() * 1e3
            );
        }
    }
}
