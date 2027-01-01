// SPDX-License-Identifier: GPL-3.0-or-later
//! The Undo stack's glass and motion on the GPU (owner 2027-01-01: "the remove stack, it is
//! ruining the glass for the info and the right click bar, and unfold and fold the stack have no
//! motions").
//!
//! - The toast over the Viewer leaves the other glass alone: the info panel, the toolbar and a
//!   right-click menu draw the same pixels with the toast up and without it.
//! - Folding and unfolding moves: frames between the two ends differ from both, and the ends are
//!   the same as if the stack had been opened or closed at once.
//!
//! `LUCIDRA_REQUIRE_GPU=1`: a missing adapter fails instead of skipping.
//! `LUCIDRA_UNDO_PNG=<dir>`: writes the frames there.
use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use iced::Point;

mod common;
use common::mock_library::{self, SIZE};
use lucidra_app::app::{Message, State};
use lucidra_app::context as ctx;
use lucidra_app::undo;
use lucidra_core::settings::{Settings, ThemeMode};
use lucidra_kit::glass::STATS;
use lucidra_kit::testing::gpu::{self, Kept};
use lucidra_kit::testing::mock::{Scene, rgba};
use lucidra_kit::testing::{self, Direction, ThemeId};
use lucidra_media::image::orient::Orientation;
use lucidra_media::image::{Format, Header};

/// Runs `f` with a GPU renderer, or skips. The counters are the process's: one test at a time.
fn gpu_test(f: impl FnOnce(&mut iced::Renderer)) {
    static ONE: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _one = ONE
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let Some(mut r) = gpu::renderer() else {
        assert!(
            std::env::var_os("LUCIDRA_REQUIRE_GPU").is_none(),
            "LUCIDRA_REQUIRE_GPU: no wgpu adapter"
        );
        eprintln!("undo_glass_gpu: no wgpu adapter, skipped");
        return;
    };
    f(&mut r);
}

/// The Viewer over a photo with the info panel open.
fn viewer() -> State {
    let mut settings = Settings::default();
    settings.appearance.mode = ThemeMode::Dark;
    settings.viewer.info = true;
    let mut s = State::new(settings);
    s.window_size = SIZE;
    s.viewer.viewport = SIZE;
    let files = (0..12)
        .map(|i| PathBuf::from(format!("/photos/IMG_{:04}.jpg", 2039 + i)))
        .collect();
    s.viewer.show_decoded(
        files,
        2,
        Header {
            format: Format::Jpeg,
            width: 1920,
            height: 1280,
            orientation: Orientation::UPRIGHT,
            file_bytes: 3_100_000,
        },
        (1920, 1280, rgba(Scene::Mountains, 1920, 1280, 1)),
        None,
    );
    s
}

/// `n` photos just moved to the Trash.
fn trashed(s: &mut State, n: usize) {
    let files = (0..n).map(|i| PathBuf::from(format!("/photos/gone_{i}.jpg")));
    s.undo.push_batch(
        files
            .map(|path| lucidra_app::select::Target {
                name: path.file_name().unwrap().to_string_lossy().into_owned(),
                path,
                ..Default::default()
            })
            .collect(),
        s.now,
    );
}

fn draw(r: &mut iced::Renderer, s: &State, kept: &mut Kept) -> (u32, u32, Vec<u8>) {
    let (w, h, px, _) = timed(r, s, kept);
    (w, h, px)
}

fn timed(r: &mut iced::Renderer, s: &State, kept: &mut Kept) -> (u32, u32, Vec<u8>, Duration) {
    gpu::frame_kept(
        r,
        kept,
        || lucidra_app::view::view(s),
        SIZE,
        1.0,
        ThemeId::Sapphire,
        Direction::Ltr,
    )
}

/// Frames until the picture is uploaded and the glass has settled.
fn settled(r: &mut iced::Renderer, s: &State, kept: &mut Kept) -> (u32, u32, Vec<u8>) {
    gpu::settle(|| timed(r, s, kept))
}

fn save(name: &str, (w, h, px): &(u32, u32, Vec<u8>)) {
    if let Some(dir) = std::env::var_os("LUCIDRA_UNDO_PNG") {
        testing::write_png(&PathBuf::from(dir).join(name), *w, *h, px).unwrap();
    }
}

/// How many pixels outside the toast's own place (a column in the middle of the foot) differ.
fn off_toast(a: &[u8], b: &[u8], w: u32, tall: f32) -> usize {
    (a.as_chunks::<4>().0.iter().zip(b.as_chunks::<4>().0))
        .enumerate()
        .filter(|(i, (p, q))| {
            let (x, y) = (*i as u32 % w, *i as u32 / w);
            let toast =
                (x as f32 - SIZE.width / 2.0).abs() < 240.0 && y as f32 > SIZE.height - tall;
            !toast && (0..3).any(|k| p[k].abs_diff(q[k]) > 6)
        })
        .count()
}

#[test]
fn the_toast_leaves_the_glass_of_the_panel_and_the_menu_alone() {
    gpu_test(|r| {
        for menu in [false, true] {
            let mut frames = Vec::new();
            for (n, open) in [(0, false), (1, false), (7, false), (7, true)] {
                let mut s = viewer();
                let mut kept = Kept::default();
                // (the photo is on the stage before the toast comes, as it is in the app)
                let _ = settled(r, &s, &mut kept);
                if n > 0 {
                    trashed(&mut s, n);
                }
                s.undo.open = open;
                if menu {
                    let at = Point::new(300.0, 120.0);
                    let _ = s.update(Message::Ctx(ctx::Msg::Open(
                        ctx::Place::ViewerImage,
                        at,
                        false,
                    )));
                    let _ = s.update(Message::Tick(Instant::now() + Duration::from_secs(2)));
                    s.now = Instant::now();
                }
                let f = settled(r, &s, &mut kept);
                save(&format!("glass-menu_{menu}-n{n}-open_{open}.png"), &f);
                frames.push((n, open, f));
            }
            let (_, _, (w, _, bare)) = &frames[0];
            for (n, open, (_, _, px)) in &frames[1..] {
                let off = off_toast(bare, px, *w, 480.0);
                assert!(
                    off < 50,
                    "{n} files gone (list open: {open}, menu: {menu}): {off} pixels of the rest of \
                     the window changed"
                );
            }
        }
    });
}

#[test]
fn folding_and_unfolding_moves_and_ends_where_it_should() {
    gpu_test(|r| {
        let on_stage = |r: &mut iced::Renderer, open: bool| {
            // (over the library: the Viewer's controls hide by themselves while this runs)
            let (mut s, mut kept) = (mock_library::state(ThemeId::Sapphire), Kept::default());
            let _ = settled(r, &s, &mut kept);
            trashed(&mut s, 7);
            s.undo.open = open;
            (s, kept)
        };
        let (s, mut kept) = on_stage(r, true);
        let unfolded = settled(r, &s, &mut kept);
        let (mut s, mut kept) = on_stage(r, false);
        let _ = s.update(Message::Tick(Instant::now() + Duration::from_secs(1)));
        let folded = settled(r, &s, &mut kept);
        assert!(!lucidra_kit::fade::cpu(), "the wgpu renderer was seen");
        let snaps = STATS.snapshots.load(Ordering::Relaxed);
        for to_open in [true, false] {
            let _ = s.update(Message::Undo(undo::Msg::Toggle));
            assert!(s.animating(), "the stack moves (open: {to_open})");
            let t0 = s.now;
            let mut steps = Vec::new();
            for ms in [1u64, 60, 120, 180] {
                let _ = s.update(Message::Tick(t0 + Duration::from_millis(ms)));
                steps.push(draw(r, &s, &mut kept));
                save(
                    &format!("fold-open_{to_open}-{ms}.png"),
                    steps.last().unwrap(),
                );
            }
            for (a, b) in steps.iter().zip(&steps[1..]) {
                assert!(
                    a.2 != b.2,
                    "two steps of the move are the same (open: {to_open})"
                );
            }
            let _ = s.update(Message::Tick(t0 + Duration::from_secs(1)));
            assert!(
                !s.animating(),
                "the move has ended: no clock (open: {to_open})"
            );
            let end = settled(r, &s, &mut kept);
            save(&format!("fold-open_{to_open}-end.png"), &end);
            let still = if to_open { &unfolded } else { &folded };
            let off = off_toast(&end.2, &still.2, end.0, 0.0);
            assert!(
                off < 50,
                "the end differs in {off} pixels (open: {to_open})"
            );
        }
        assert_eq!(
            STATS.snapshots.load(Ordering::Relaxed),
            snaps,
            "folding changes nothing its glass frosts: nothing is captured again"
        );
    });
}

/// Glass drawn moved is glass drawn there: its clip was moved twice, so a card on its way showed
/// its words with half its glass, or none.
#[test]
fn a_card_on_its_way_keeps_all_its_glass() {
    use iced::widget::{container, image, space, stack};
    use iced::{Element, Fill, Padding, Vector};
    use lucidra_kit::{chrome, fade, glass};
    gpu_test(|r| {
        let (w, h) = (SIZE.width as u32, SIZE.height as u32);
        let page = lucidra_kit::upload::handle(w, h, rgba(Scene::Mountains, w, h, 1));
        // the card laid out at `at`, drawn moved by `by`
        let view = |at: Vector, by: Vector| -> Element<'static, ()> {
            let card = chrome::card(space().width(260).height(44), f32::INFINITY);
            stack![
                image(page.clone()).width(Fill).height(Fill),
                glass::snapshot(
                    container(fade::drawn(1.0, fade::Shift::by(by), card))
                        .padding(Padding::ZERO.left(at.x).top(at.y))
                        .width(Fill)
                        .height(Fill),
                ),
            ]
            .into()
        };
        let mut shot = |at: Vector, by: Vector| {
            let mut kept = Kept::default();
            // (the page is up before its glass is taken)
            let bare = || image(page.clone()).width(Fill).height(Fill).into();
            let frame = |r: &mut iced::Renderer, kept: &mut Kept, v: Element<'static, ()>| {
                gpu::frame_kept(r, kept, || v, SIZE, 1.0, ThemeId::Sapphire, Direction::Ltr)
            };
            let _ = gpu::settle(|| frame(r, &mut Kept::default(), bare()));
            gpu::settle(|| frame(r, &mut kept, view(at, by)))
        };
        let there = shot(Vector::new(300.0, 420.0), Vector::ZERO);
        for by in [
            Vector::new(0.0, 30.0),
            Vector::new(-50.0, 60.0),
            Vector::new(8.0, -20.0),
        ] {
            let moved = shot(Vector::new(300.0, 420.0) - by, by);
            let off = off_toast(&there.2, &moved.2, w, 0.0);
            assert!(off < 20, "moved by {by:?}: {off} pixels differ");
        }
    });
}
