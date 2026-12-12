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
    settings.appearance.glass = Some(style);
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
    let mut frame = || {
        gpu::frame_in(
            r,
            &mut gpu::Kept::default(),
            || lucidra_app::view::view(s),
            SIZE,
            scale,
            s.theme(),
            Direction::Ltr,
        )
    };
    // (the photo is on screen once the renderer has it: usually the second frame; draw until two
    // frames in a row agree, as a window does)
    let (mut w, mut h, mut px, _) = frame();
    for n in 1..=8 {
        let (nw, nh, next, _) = frame();
        let same = next == px;
        (w, h, px) = (nw, nh, next);
        if same {
            break;
        }
        assert!(n < 8, "the frame never settled");
    }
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

fn words(ar: bool) -> Words {
    let t = lucidra_app::i18n::Lang::of(if ar { "ar" } else { "en" })
        .language()
        .strings;
    Words {
        previous: t.w_previous,
        play: t.w_play,
        pause: t.w_pause,
        next: t.w_next,
        expand: t.fp_expand,
        stop: t.fp_stop,
    }
}

/// The floating player over the mock library, at the window's start-bottom corner.
fn player_scene() -> Element<'static, ()> {
    player(false)
}

fn player_scene_ar() -> Element<'static, ()> {
    player(true)
}

fn player(ar: bool) -> Element<'static, ()> {
    let p = FloatPlayer {
        size: fp::Size::Pill,
        art: Some(handle(Scene::Abstract, 96, 96, 3)),
        picture: None,
        title: "Blue in Green",
        byline: "Miles Davis · Kind of Blue",
        playing: true,
        siblings: (true, true),
        progress: 0.35,
        words: words(ar),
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

/// A photo's right-click menu over the sunset (the reference's rows, without "Move to Trash":
/// the app hides it). `ar`: the Arabic labels (the app's own where it has them).
fn menu(ar: bool) -> Element<'static, ()> {
    use lucidra_kit::context_menu::separator;
    let t = lucidra_app::i18n::Lang::of(if ar { "ar" } else { "en" })
        .language()
        .strings;
    let (copy, wallpaper) = if ar {
        // (the app has no such rows yet: the mock's own words)
        ("نسخ", "تعيين كخلفية")
    } else {
        ("Copy", "Set as wallpaper")
    };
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
        r(Icon::ArrowUpRight, t.m_open_with, None, true, false),
        r(Icon::Copy, copy, Some("Ctrl+C"), false, true),
        r(Icon::Copy, t.v_copy_path, None, false, false),
        separator(),
        r(Icon::Refresh, t.v_rotate, Some("R"), false, false),
        r(Icon::Wallpaper, wallpaper, None, false, false),
        separator(),
        r(Icon::FolderOpen, t.m_show_folder, None, false, false),
        r(Icon::Info, t.v_info, Some("I"), false, false),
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

fn menu_scene() -> Element<'static, ()> {
    menu(false)
}

fn menu_scene_ar() -> Element<'static, ()> {
    menu(true)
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

/// How many pixels of `rect` differ by `by` or more in some channel.
fn over(a: &[u8], b: &[u8], w: u32, (x0, y0, rw, rh): (u32, u32, u32, u32), by: u8) -> u32 {
    let mut n = 0;
    for y in y0..y0 + rh {
        for x in x0..x0 + rw {
            let i = ((y * w + x) * 4) as usize;
            n += u32::from((0..3).any(|k| a[i + k].abs_diff(b[i + k]) >= by));
        }
    }
    n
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

/// The GPU tests of this file share the process-wide glass switches (style, enabled, hooks): one
/// at a time, each with its own renderer.
static GPU: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn gpu_test(body: impl FnOnce(&mut iced::Renderer)) {
    let _one_at_a_time = GPU.lock().unwrap_or_else(|e| e.into_inner());
    let Some(mut r) = gpu::renderer() else {
        assert!(
            std::env::var_os("LUCIDRA_REQUIRE_GPU").is_none(),
            "LUCIDRA_REQUIRE_GPU: no wgpu adapter"
        );
        eprintln!("glass_styles_gpu: no wgpu adapter, skipped");
        return;
    };
    body(&mut r);
    glass::set_style(glass::Style::Tinted);
}
#[test]
fn ac_gs_1_3_styles_differ_and_liquid_composes_at_full_resolution() {
    gpu_test(|r| {
        let mut pipelines: Option<u64> = None;
        // --- AC-GS-1 / AC-GS-3: the three styles differ, switching makes no pipeline, and Liquid's
        // full-size content texture lives only while Liquid is chosen
        let mut bottoms = Vec::new();
        for (style, name) in STYLES {
            let s = viewer(Scene::Mountains, false, false, style);
            let (w, _, px) = draw_state(r, &s, 2.0);
            pipelines.get_or_insert_with(|| STATS.pipelines.load(Ordering::Relaxed));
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
            pipelines.unwrap_or(0),
            "AC-GS-1: switching styles makes no pipeline (one per renderer, lazily)"
        );

        // --- AC-GS-3: Liquid composes the screen-sized photo (the spike's full-resolution backdrop,
        // README 1.1), not the <= 1024 px copy: the same Liquid frame forced to the half-size
        // pipeline differs, most where the refraction bends the photo (the toolbar's edge).
        {
            let mut s = viewer(Scene::Mountains, false, false, GlassStyle::Liquid);
            // fine detail (a 6 px checker, full contrast) that a half-size, 1024 px backdrop cannot hold
            let checker: Vec<u8> = (0..1920 * 1280u32)
                .flat_map(|i| {
                    let on = ((i % 1920) / 6 + (i / 1920) / 6) % 2 == 0;
                    let v = if on { 235 } else { 20 };
                    [v, v, v, 255]
                })
                .collect();
            s.viewer.show_decoded(
                (0..128)
                    .map(|i| PathBuf::from(format!("/photos/IMG_{:04}.jpg", 2039 + i)))
                    .collect(),
                2,
                Header {
                    format: Format::Jpeg,
                    width: 4080,
                    height: 2720,
                    orientation: Orientation::UPRIGHT,
                    file_bytes: 3_100_000,
                },
                (1920, 1280, checker),
                None,
            );
            s.viewer.view = View {
                mode: Mode::Scale(0.75 * 1.5),
                pan: iced::Vector::ZERO,
            };
            let (w, _, full) = draw_state(r, &s, 2.0);
            glass::force_half_res(true);
            let (_, _, half) = draw_state(r, &s, 2.0);
            glass::force_half_res(false);
            let (x0, y0, rw, rh) = BOTTOM;
            let mut over = 0;
            let mut worst = 0u8;
            for y in y0..y0 + rh {
                for x in x0..x0 + rw {
                    let i = ((y * w + x) * 4) as usize;
                    let d = (0..3)
                        .map(|k| full[i + k].abs_diff(half[i + k]))
                        .max()
                        .unwrap_or(0);
                    worst = worst.max(d);
                    over += u32::from(d >= 3);
                }
            }
            assert!(
                over >= 200 && worst >= 6,
                "AC-GS-3: Liquid's full-resolution frame differs from the half-size one ({over} px by 3+, worst {worst})"
            );
        }

        // --- AC-GS-3: leaving Liquid frees its full-size texture on that very frame, though no
        // glass is drawn after it (Reduce transparency: the next glass frame may never come)
        {
            let s = viewer(Scene::Mountains, false, false, GlassStyle::Liquid);
            let _ = draw_state(r, &s, 2.0);
            assert!(STATS.content_bytes.load(Ordering::Relaxed) > 0);
            let mut t = viewer(Scene::Mountains, false, false, GlassStyle::Tinted);
            t.settings.appearance.reduce_transparency = true;
            let _ = draw_state(r, &t, 2.0);
            assert_eq!(
                STATS.content_bytes.load(Ordering::Relaxed),
                0,
                "AC-GS-3: Liquid's full-size texture is freed on the switch, not at the next glass frame"
            );
        }
    });
}

#[test]
fn ac_gs_4_smoked_saturates_the_frosted_backdrop() {
    gpu_test(|r| {
        // --- AC-GS-4: Smoked's saturation (0.8) is applied to the frosted backdrop: the same frame at
        // saturation 1.0 is more colourful under the toolbar (the shader's step removed: no change)
        {
            let s = viewer(Scene::Sunset, false, false, GlassStyle::Smoked);
            let (w, _, smoked) = draw_state(r, &s, 2.0);
            glass::force_sat(Some(1.0));
            let (_, _, full) = draw_state(r, &s, 2.0);
            glass::force_sat(Some(0.0));
            let (_, _, grey) = draw_state(r, &s, 2.0);
            glass::force_sat(None);
            let chroma = |px: &[u8]| {
                let (x0, y0, rw, rh) = BOTTOM;
                let mut sum = 0u64;
                for y in y0..y0 + rh {
                    for x in x0..x0 + rw {
                        let c = px_at(px, w, x, y);
                        sum += u64::from(c.iter().max().unwrap() - c.iter().min().unwrap());
                    }
                }
                sum as f64 / f64::from(rw * rh)
            };
            let (a, b, c) = (chroma(&smoked), chroma(&full), chroma(&grey));
            assert!(
                c + 5.0 < a && a + 1.0 < b,
                "AC-GS-4: saturation 0.8 sits between grey ({c:.2}) and 1.0 ({b:.2}), got {a:.2}"
            );
        }
    });
}

#[test]
fn ac_gs_5_6_7_edge_rim_and_fallback() {
    gpu_test(|r| {
        // --- AC-GS-5: the outer edge's dark hairline is present along the toolbar's bottom and
        // right ends (it read a wrong texel and was missing there); AC-GS-7: Reduce transparency
        // draws the same flat card in every style
        let (flat_w, flat) = {
            let mut s = viewer(Scene::Mountains, false, false, GlassStyle::Tinted);
            s.settings.appearance.reduce_transparency = true;
            let (w, _, px) = draw_state(r, &s, 1.0);
            for (style, name) in STYLES {
                let mut t = viewer(Scene::Mountains, false, false, style);
                t.settings.appearance.reduce_transparency = true;
                let (_, _, other) = draw_state(r, &t, 1.0);
                assert_eq!(
                    over(&px, &other, w, (0, 0, w, 900), 1),
                    0,
                    "AC-GS-7: Reduce transparency draws today's flat card in {name}"
                );
            }
            (w, px)
        };
        let s = viewer(Scene::Mountains, false, false, GlassStyle::Tinted);
        let (w, _, glassy) = draw_state(r, &s, 1.0);
        // the toolbar: centred, 44 px tall, ending EDGE above the window's bottom. Scan down the
        // centre column for the last row where glass differs from flat: the glass's bottom edge.
        let cx = w / 2;
        let rows = || (800..899u32).rev();
        let bottom = rows()
            .find(|&y| luma(px_at(&glassy, w, cx, y)) != luma(px_at(&flat, flat_w, cx, y)))
            .expect("the toolbar differs from the flat frame");
        // the hairline is the last row that differs from the flat frame, and it is darker than the
        // bare photo a few px further out (without it the last row is the glass's lit edge)
        let outside =
            luma(px_at(&flat, flat_w, cx, bottom + 3)) - luma(px_at(&glassy, w, cx, bottom));
        assert!(
            outside >= 3.0,
            "AC-GS-5: the dark outer hairline under the toolbar's bottom edge ({outside:.1})"
        );
        let my = bottom - 22;
        let right = (900..1100u32)
            .rev()
            .find(|&x| luma(px_at(&glassy, w, x, my)) != luma(px_at(&flat, flat_w, x, my)))
            .expect("the toolbar's right end");
        let outside =
            luma(px_at(&flat, flat_w, right + 3, my)) - luma(px_at(&glassy, w, right, my));
        assert!(
            outside >= 3.0,
            "AC-GS-5: the dark outer hairline at the toolbar's right end ({outside:.1})"
        );

        // --- AC-GS-6: no flat 1 px rim under the glass (kept: the rim's light shows at the edge)
        // (glass covers the rim wholly along the straight edges; the ring shows where its anti-aliased
        // edge is partly covered: the capsule's ends)
        let bar = (480, bottom - 46, 480, 50);
        lucidra_kit::chrome::keep_rim_under_glass(true);
        let (_, _, ringed) = draw_state(r, &s, 1.0);
        lucidra_kit::chrome::keep_rim_under_glass(false);
        let ring = over(&ringed, &glassy, w, bar, 4);
        assert!(
            ring >= 50,
            "AC-GS-6: keeping the flat rim would add a ring under the glass's edge ({ring} px)"
        );
        let (_, _, again) = draw_state(r, &s, 1.0);
        assert_eq!(
            over(&again, &glassy, w, bar, 1),
            0,
            "AC-GS-6: no flat rim is drawn under glass"
        );
    });
}

#[test]
fn ac_gs_renders_match_their_goldens() {
    let out = out_dir();
    gpu_test(|r| {
        // --- the renders (goldens), the same regions as the reference crops: written with
        // LUCIDRA_GLASS_PNG=1, else compared with the committed ones where the UI font matches
        // (Linux and macOS CI), within a tolerance (lavapipe differs a little between CPUs)
        let dir = out.unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../docs/design/glass-styles")
        });
        let writing = std::env::var_os("LUCIDRA_GLASS_PNG").is_some();
        if writing || testing::goldens_comparable() {
            let mut g = Goldens {
                dir,
                writing,
                compared: 0,
            };
            // (theme, light, the styles to render: Midnight with no choice made, i.e. its default)
            for (theme, light) in [("sapphire", false), ("daylight", true), ("midnight", false)] {
                let styles: Vec<(Option<GlassStyle>, &str, &str)> = if theme == "midnight" {
                    vec![(None, "smoked", "o6-smoke")]
                } else {
                    STYLES
                        .iter()
                        .map(|&(st, name)| {
                            let o = match st {
                                GlassStyle::Tinted => "o5-accent",
                                GlassStyle::Liquid => "o1-spike",
                                GlassStyle::Smoked => "o6-smoke",
                            };
                            (Some(st), name, o)
                        })
                        .collect()
                };
                for (style, name, o) in styles {
                    for rtl in [false, true] {
                        render_set(r, &mut g, (theme, light), (style, name, o), rtl);
                    }
                }
            }
            if !writing {
                eprintln!("glass_styles: {} renders match their goldens", g.compared);
            }
        }
    });
}

/// `LUCIDRA_GLASS_MEASURE=<n>`: the per-frame cost of each style (`docs/perf.md`); no-op without it.
#[test]
fn ac_gs_8_measure_per_style() {
    gpu_test(measure);
}

/// The committed renders in `docs/design/glass-styles`.
struct Goldens {
    dir: PathBuf,
    writing: bool,
    compared: u32,
}

impl Goldens {
    fn put(&mut self, file: &str, (w, h): (u32, u32), px: &[u8]) {
        let path = self.dir.join(file);
        if self.writing {
            testing::write_png(&path, w, h, px).unwrap();
            return;
        }
        let bytes = std::fs::read(&path)
            .unwrap_or_else(|_| panic!("{file}: no golden (LUCIDRA_GLASS_PNG=1 writes them)"));
        let (gw, gh, golden) = testing::decode_png(&bytes).unwrap();
        assert_eq!((gw, gh), (w, h), "{file}: size");
        // a pixel is off when a channel is more than 6 levels away; 1 in 500 may be
        let off = (px.chunks(4).zip(golden.chunks(4)))
            .filter(|(a, b)| (0..3).any(|k| a[k].abs_diff(b[k]) > 6))
            .count();
        assert!(
            off * 500 <= (w * h) as usize,
            "{file}: {off} of {} pixels differ from the golden",
            w * h
        );
        self.compared += 1;
    }
}

/// The Viewer's bottom and top bars over a bright and a dark photo, the floating player and the
/// photo menu, in one theme, style and direction.
type Scene2 = fn() -> Element<'static, ()>;
type Rect = (u32, u32, u32, u32);

fn render_set(
    r: &mut iced::Renderer,
    g: &mut Goldens,
    (theme, light): (&str, bool),
    (style, name, o): (Option<GlassStyle>, &str, &str),
    rtl: bool,
) {
    let dirn = if rtl { "rtl" } else { "ltr" };
    let with_sheets = g.writing && !rtl && theme != "midnight";
    let make = |scene| {
        let mut s = viewer(scene, light, rtl, style.unwrap_or(GlassStyle::Tinted));
        s.settings.appearance.glass = style;
        if theme == "midnight" {
            s.settings.appearance.dark_theme = "midnight".into();
        }
        s
    };
    for (photo, scene) in [("bright", Scene::Mountains), ("dark", Scene::CityNight)] {
        let s = make(scene);
        let (w, _, px) = draw_state(r, &s, 2.0);
        for (part, rect) in [("crop", BOTTOM), ("top", TOP)] {
            let c = crop(&px, w, rect);
            let file = format!("viewer-{photo}-{theme}-{dirn}-{name}-{part}@2x.png");
            g.put(&file, (rect.2, rect.3), &c);
            if with_sheets {
                let rf = format!("viewer-{photo}-{theme}-{o}-{part}@2x.png");
                if let Some(rf) = reference(&rf) {
                    sheet(
                        rf,
                        (rect.2, rect.3, &c),
                        &g.dir.join(format!("sheet-{file}")),
                    );
                }
            }
        }
    }
    let kit_theme = make(Scene::Mountains).theme();
    let d = if rtl { Direction::Rtl } else { Direction::Ltr };
    glass::set_style(match style.unwrap_or(GlassStyle::Smoked) {
        GlassStyle::Tinted => glass::Style::Tinted,
        GlassStyle::Liquid => glass::Style::Liquid,
        GlassStyle::Smoked => glass::Style::Smoked,
    });
    let scenes: [(Scene2, &str, Rect); 2] = if rtl {
        [
            (player_scene_ar, "player-grid", PLAYER),
            (menu_scene_ar, "menu-photo", MENU),
        ]
    } else {
        [
            (player_scene, "player-grid", PLAYER),
            (menu_scene, "menu-photo", MENU),
        ]
    };
    for (scene, name2, rect) in scenes {
        let _ = gpu::frame_in(r, &mut gpu::Kept::default(), scene, SIZE, 2.0, kit_theme, d);
        let (w, _, px, _) =
            gpu::frame_in(r, &mut gpu::Kept::default(), scene, SIZE, 2.0, kit_theme, d);
        let c = crop(&px, w, rect);
        let file = format!("{name2}-{theme}-{dirn}-{name}-crop@2x.png");
        g.put(&file, (rect.2, rect.3), &c);
        if with_sheets && let Some(rf) = reference(&format!("{name2}-{theme}-{o}-crop@2x.png")) {
            sheet(
                rf,
                (rect.2, rect.3, &c),
                &g.dir.join(format!("sheet-{file}")),
            );
        }
    }
}

/// `LUCIDRA_GLASS_MEASURE=<n>`: wall time of a Viewer frame per style against the flat card, best
/// of n frames taken round-robin (the README way), at 1x and 2x: a still photo, and a backdrop
/// that changes every frame (a second photo in turn, as a playing video's does).
fn measure(r: &mut iced::Renderer) {
    let Some(n) = std::env::var_os("LUCIDRA_GLASS_MEASURE") else {
        return;
    };
    let n: usize = n.to_string_lossy().parse().unwrap_or(48);
    // (name, style, Reduce transparency, forced half-size pipeline). "today" is Liquid's material
    // on the half-size pipeline and the 1024 px copy: what shipped before the styles.
    let kinds: [(&str, GlassStyle, bool, bool); 5] = [
        ("flat", GlassStyle::Tinted, true, false),
        ("today", GlassStyle::Liquid, false, true),
        ("tinted", GlassStyle::Tinted, false, false),
        ("liquid", GlassStyle::Liquid, false, false),
        ("smoked", GlassStyle::Smoked, false, false),
    ];
    let med = |v: &mut Vec<std::time::Duration>| {
        v.sort();
        v[v.len() / 2]
    };
    for scale in [1.0f32, 2.0] {
        let make = |scene, (_, st, flat, _): &(&str, GlassStyle, bool, bool)| {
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
        // (one kind at a time: every kind has its own photo, so interleaving them would change the
        // backdrop on every frame)
        let mut still = [std::time::Duration::MAX; 5];
        let mut changing = still;
        for _round in 0..3 {
            for (k, kind) in kinds.iter().enumerate() {
                glass::force_half_res(kind.3);
                for s in [&a[k], &b[k], &a[k]] {
                    let _ = frame(r, s);
                }
                // still: the same photo and place, the cached blur is reused
                let mut v: Vec<_> = (0..n).map(|_| frame(r, &a[k])).collect();
                still[k] = still[k].min(med(&mut v));
                // changing: the backdrop is a different photo on every frame (a video's frames)
                let mut v: Vec<_> = (0..n)
                    .map(|i| frame(r, if i % 2 == 0 { &b[k] } else { &a[k] }))
                    .collect();
                changing[k] = changing[k].min(med(&mut v));
            }
        }
        glass::force_half_res(false);
        let ms = |d: std::time::Duration| d.as_secs_f64() * 1e3;
        let (flat, today) = (0, 1);
        for (k, kind) in kinds.iter().enumerate() {
            let ratio = |v: &[std::time::Duration; 5]| {
                let frame = ms(v[k]) / ms(v[today]);
                let glass = (ms(v[k]) - ms(v[flat])) / (ms(v[today]) - ms(v[flat]));
                (frame, glass)
            };
            let (sf, sg) = ratio(&still);
            let (cf, cg) = ratio(&changing);
            println!(
                "glass_styles measure ({scale}x, median of {n}, best of 3): {:7} still {:6.1} ms ({sf:.2}x frame, {sg:.2}x glass)  changing {:6.1} ms ({cf:.2}x frame, {cg:.2}x glass)",
                kind.0,
                ms(still[k]),
                ms(changing[k]),
            );
        }
    }
}
