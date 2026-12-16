// SPDX-License-Identifier: GPL-3.0-or-later
//! Glass outside media, the one-time snapshot (owner 2026-12-12: "try it"). Throwaway: never
//! imported by a crate (AGENTS.md rule 7). See `RESULTS.md`.
//!
//! The question: iced 0.14 hands no frame back to a widget, and its window surface is configured
//! `RENDER_ATTACHMENT` only (iced_wgpu `window/compositor.rs:329`: no `COPY_SRC`, no
//! `TEXTURE_BINDING`), so a shader primitive cannot read the target it draws into. What CAN be
//! read: the renderer's own layer stack, which at the moment a floating surface draws holds
//! exactly what lies behind it (every layer drawn before it in this frame). `Headless::screenshot`
//! (pub on `iced::Renderer`, iced's own path for `window::screenshot`) renders that stack
//! offscreen into a texture with `COPY_SRC` and reads it back. Called mid-draw at a reduced scale,
//! it is the snapshot; the kit's glass then frosts it like a photo (`glass::Source::Image`).
//!
//! Run (lavapipe where there is no GPU):
//! `CARGO_TARGET_DIR=../../target cargo run --release -- [frames]`
use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use iced::advanced::layout::Layout;
use iced::advanced::renderer::{self, Headless};
use iced::advanced::widget::Tree;
use iced::widget::image::Handle;
use iced::widget::{Space, column, container, image, row, stack, text};
use iced::{Element, Fill, Padding, Rectangle, Size, Vector, mouse};
use lucidra_kit::glass::{self, Backdrop, STATS, Source};
use lucidra_kit::testing::mock::{Scene, handle};
use lucidra_kit::testing::{self, Direction, ThemeId, gpu};
use lucidra_kit::{chrome, themes, wrap};

const SIZE: Size = Size::new(1440.0, 900.0);
type M = ();

thread_local! {
    /// The snapshot kept while the surface stays open: (key, window size, picture).
    static CACHE: RefCell<Option<(u64, Size, Handle)>> = const { RefCell::new(None) };
    /// The last capture's time (the `screenshot` call: re-render + GPU→CPU read-back).
    static TOOK: Cell<Duration> = const { Cell::new(Duration::ZERO) };
    static BYTES: Cell<usize> = const { Cell::new(0) };
}

/// How the floating surfaces get what lies behind.
#[derive(Clone, Copy, PartialEq)]
enum Mode {
    /// Today: the flat face.
    Flat,
    /// The snapshot, long side `px`, taken once per `key`.
    Snapshot { px: u32, key: u64 },
}

/// The snapshot hook round a full-window layer: before its content draws, captures what the
/// renderer holds (everything under this layer) and registers it as the glass backdrop.
struct Snap(Mode);

impl wrap::Hook<M> for Snap {
    fn draw(
        &self,
        content: &Element<'_, M>,
        tree: &Tree,
        renderer: &mut iced::Renderer,
        theme: &iced::Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        let b = layout.bounds();
        if let Mode::Snapshot { px, key } = self.0
            && matches!(renderer, iced::Renderer::Primary(_))
        {
            let cached = CACHE.with_borrow(|c| {
                c.as_ref()
                    .filter(|(k, s, _)| *k == key && *s == b.size())
                    .map(|c| c.2.clone())
            });
            let handle = cached.unwrap_or_else(|| {
                let k = (px as f32 / b.width.max(b.height)).min(1.0);
                let (w, h) = (
                    (b.width * k).round() as u32,
                    (b.height * k).round() as u32,
                );
                let t = Instant::now();
                let bytes = renderer.screenshot(Size::new(w, h), k, themes::c().bg);
                TOOK.set(t.elapsed());
                BYTES.set(bytes.len());
                let h = Handle::from_rgba(w, h, bytes);
                CACHE.set(Some((key, b.size(), h.clone())));
                h
            });
            glass::behind(Backdrop {
                source: Source::Image(handle),
                at: b,
                turns: 0,
                stage: themes::c().bg,
            });
        }
        content
            .as_widget()
            .draw(tree, renderer, theme, style, layout, cursor, viewport);
    }
}

/// Draws its content moved up by `0` px (a scrolled grid).
struct Scrolled(f32);

impl wrap::Hook<M> for Scrolled {
    fn draw(
        &self,
        content: &Element<'_, M>,
        tree: &Tree,
        renderer: &mut iced::Renderer,
        theme: &iced::Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        use iced::advanced::Renderer as _;
        renderer.with_translation(Vector::new(0.0, -self.0), |r| {
            content
                .as_widget()
                .draw(tree, r, theme, style, layout, cursor, viewport)
        });
    }
}

/// The library page: a sidebar and a grid of photo cards (what lies behind).
fn page(scroll: f32) -> Element<'static, M> {
    let c = themes::c();
    let side = column(
        [
            "Photos", "Videos", "Music", "Favourites", "Recent", "Albums", "Folders", "Trash",
            "Settings",
        ]
        .into_iter()
        .map(|t| {
            container(text(t).size(14).color(c.text))
                .padding([8, 16])
                .into()
        }),
    )
    .spacing(2)
    .padding([20, 8]);
    let mut rows = Vec::new();
    for r in 0..8u64 {
        let mut cards = Vec::new();
        for i in 0..5u64 {
            let seed = r * 5 + i;
            cards.push(
                column![
                    image(handle(Scene::pick(seed), 220, 147, seed))
                        .width(220)
                        .height(147),
                    text(format!("IMG_{:04}.jpg", 2039 + seed))
                        .size(12)
                        .color(c.text_sub),
                ]
                .spacing(6)
                .into(),
            );
        }
        rows.push(row(cards).spacing(16).into());
    }
    let grid = wrap::wrap(
        container(column(rows).spacing(18).padding(24))
            .width(Fill)
            .height(Fill)
            .style(move |_| container::Style::default().background(c.bg)),
        Scrolled(scroll),
    );
    row![
        container(side)
            .width(220)
            .height(Fill)
            .style(move |_| container::Style::default().background(c.sidebar)),
        grid,
    ]
    .into()
}

fn menu() -> Element<'static, M> {
    let c = themes::c();
    let rows: Vec<Element<'static, M>> = [
        "Open", "Open with…", "Show in folder", "Copy", "Add to album", "Favourite", "Rotate",
        "Info", "Move to Trash",
    ]
    .into_iter()
    .map(|t| {
        container(text(t).size(14).color(c.text))
            .height(34)
            .center_y(34)
            .padding([0, 10])
            .width(Fill)
            .into()
    })
    .collect();
    chrome::menu(240.0, rows)
}

fn pill() -> Element<'static, M> {
    let c = themes::c();
    chrome::surface(
        container(
            row![
                image(handle(Scene::Beach, 80, 80, 3)).width(40).height(40),
                column![
                    text("Harbour Lights").size(14).color(c.text),
                    text("The Quiet Hours").size(12).color(c.text_sub),
                ],
                Space::new().width(Fill),
                text("⏮  ⏯  ⏭").size(16).color(c.text),
            ]
            .spacing(12)
            .align_y(iced::Center),
        )
        .padding(8)
        .width(360),
    )
}

/// What floats: the menu at (620, 240) or the pill at the bottom centre.
#[derive(Clone, Copy, PartialEq)]
enum Float {
    None,
    Menu,
    Pill,
}

fn view(float: Float, mode: Mode, scroll: f32) -> Element<'static, M> {
    let layer: Element<'static, M> = match float {
        Float::None => return page(scroll),
        Float::Menu => container(menu())
            .padding(Padding {
                top: 240.0,
                left: 620.0,
                ..Padding::ZERO
            })
            .width(Fill)
            .height(Fill)
            .into(),
        Float::Pill => container(pill())
            .width(Fill)
            .height(Fill)
            .padding(24)
            .align_x(iced::Center)
            .align_y(iced::Bottom)
            .into(),
    };
    stack![page(scroll), glass::scope(wrap::wrap(layer, Snap(mode)))].into()
}

fn ms(d: Duration) -> f64 {
    d.as_secs_f64() * 1000.0
}

/// The median of `n` frames' time (the harness's own read-back included; compare differences).
fn median(mut v: Vec<f64>) -> f64 {
    v.sort_by(f64::total_cmp);
    v[v.len() / 2]
}

/// Mean absolute RGB difference of two frames inside `rect` (px) and outside it.
fn diff(a: &[u8], b: &[u8], w: u32, rect: Rectangle) -> (f64, f64) {
    let (mut inside, mut ni, mut outside, mut no) = (0u64, 0u64, 0u64, 0u64);
    for (i, (pa, pb)) in a.chunks(4).zip(b.chunks(4)).enumerate() {
        let (x, y) = ((i as u32 % w) as f32, (i as u32 / w) as f32);
        let d: u64 = (0..3).map(|k| u64::from(pa[k].abs_diff(pb[k]))).sum();
        if rect.contains(iced::Point::new(x, y)) {
            inside += d;
            ni += 3;
        } else {
            outside += d;
            no += 3;
        }
    }
    (inside as f64 / ni as f64, outside as f64 / no.max(1) as f64)
}

fn main() {
    let frames: usize = std::env::args()
        .nth(1)
        .and_then(|a| a.parse().ok())
        .unwrap_or(15);
    let Some(mut r) = gpu::renderer() else {
        eprintln!("no wgpu adapter");
        return;
    };
    let out = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("results");
    std::fs::create_dir_all(&out).unwrap();
    println!("adapter: {}", gpu::name(&r));
    for theme in [ThemeId::Sapphire, ThemeId::Daylight] {
        for scale in [1.0f32, 2.0] {
            let tag = format!(
                "{}@{}x",
                match theme {
                    ThemeId::Sapphire => "sapphire",
                    ThemeId::Daylight => "daylight",
                },
                scale
            );
            let mut draw = |float, mode, scroll| {
                gpu::frame(
                    &mut r,
                    || view(float, mode, scroll),
                    SIZE,
                    scale,
                    theme,
                    Direction::Ltr,
                )
            };
            // warm-up (iced uploads the thumbnails while it draws)
            for _ in 0..2 {
                let _ = draw(Float::Menu, Mode::Flat, 0.0);
            }
            let page_t = median(
                (0..frames)
                    .map(|_| ms(draw(Float::None, Mode::Flat, 0.0).3))
                    .collect(),
            );
            let flat_t = median(
                (0..frames)
                    .map(|_| ms(draw(Float::Menu, Mode::Flat, 0.0).3))
                    .collect(),
            );
            let (w, h, flat, _) = draw(Float::Menu, Mode::Flat, 0.0);
            for px in [512u32, 1024] {
                // open: the first frame captures
                let mut first = Vec::new();
                let mut capture = Vec::new();
                let mut key = 1000 * px as u64;
                for _ in 0..frames {
                    key += 1;
                    let up = STATS.uploads.load(Ordering::Relaxed);
                    let t = draw(Float::Menu, Mode::Snapshot { px, key }, 0.0).3;
                    assert_eq!(STATS.uploads.load(Ordering::Relaxed), up + 1);
                    first.push(ms(t));
                    capture.push(ms(TOOK.get()));
                }
                // open: later frames (still) reuse it — no capture, no upload, no blur
                let rebuilds = STATS.rebuilds.load(Ordering::Relaxed);
                let uploads = STATS.uploads.load(Ordering::Relaxed);
                let steady: Vec<f64> = (0..frames)
                    .map(|_| ms(draw(Float::Menu, Mode::Snapshot { px, key }, 0.0).3))
                    .collect();
                assert_eq!(STATS.rebuilds.load(Ordering::Relaxed), rebuilds, "still");
                assert_eq!(STATS.uploads.load(Ordering::Relaxed), uploads, "still");
                let (_, _, glassy, _) = draw(Float::Menu, Mode::Snapshot { px, key }, 0.0);
                let menu = Rectangle::new(
                    iced::Point::new(620.0 * scale, 240.0 * scale),
                    Size::new(240.0 * scale, 330.0 * scale),
                );
                let (inside, outside) = diff(&flat, &glassy, w, menu);
                println!(
                    "{tag} menu snapshot {px}px: page {page_t:.1} ms, flat menu {flat_t:.1} ms, \
                     open frame {:.1} ms (capture {:.1} ms, {} KB), steady {:.1} ms; \
                     diff vs flat inside {inside:.1}, outside {outside:.3}",
                    median(first),
                    median(capture),
                    BYTES.get() / 1024,
                    median(steady),
                );
                if px == 1024 {
                    testing::write_png(&out.join(format!("menu-glass-{tag}.png")), w, h, &glassy)
                        .unwrap();
                    testing::write_png(&out.join(format!("menu-flat-{tag}.png")), w, h, &flat)
                        .unwrap();
                }
            }
            // the pill over a scrolling grid: a capture every frame vs the flat tint
            let pill_flat = median(
                (0..frames)
                    .map(|i| ms(draw(Float::Pill, Mode::Flat, i as f32 * 12.0).3))
                    .collect(),
            );
            let mut capture = Vec::new();
            let pill_glass = median(
                (0..frames)
                    .map(|i| {
                        let t = draw(
                            Float::Pill,
                            Mode::Snapshot {
                                px: 1024,
                                key: 9_000_000 + i as u64,
                            },
                            i as f32 * 12.0,
                        )
                        .3;
                        capture.push(ms(TOOK.get()));
                        ms(t)
                    })
                    .collect(),
            );
            println!(
                "{tag} pill over scrolling grid: flat {pill_flat:.1} ms/frame, \
                 snapshot every frame {pill_glass:.1} ms/frame (capture {:.1} ms)",
                median(capture)
            );
            let (w, h, px, _) = draw(
                Float::Pill,
                Mode::Snapshot {
                    px: 1024,
                    key: 77,
                },
                0.0,
            );
            if scale == 1.0 {
                testing::write_png(&out.join(format!("pill-glass-{tag}.png")), w, h, &px)
                    .unwrap();
            }
            let _ = h;
        }
    }
}
