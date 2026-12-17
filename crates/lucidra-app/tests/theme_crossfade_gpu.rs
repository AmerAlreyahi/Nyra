// SPDX-License-Identifier: GPL-3.0-or-later
//! The theme crossfade on the GPU (lavapipe in CI): the app's real library page drawn by iced's
//! wgpu renderer offscreen. The capture is the very call the runtime makes for
//! `iced::window::screenshot` (`Headless::screenshot`: the renderer's last drawn layers rendered
//! into a texture and read back), once per change, taken in the turn of the change.
//!
//! - AC-TCF-3: the order of a real window (ask, a redraw, then the answer) shows no frame of the
//!   new look before the picture.
//! - AC-TCF-6: what it costs, at 1280 x 800, 3840 x 2160 and 2560 x 1440 at 2x.
//! - A capture with glass on screen is harmless.
//!
//! - `LUCIDRA_REQUIRE_GPU=1`: a missing adapter fails instead of skipping.
//! - `LUCIDRA_TCF_MEASURE=<n>`: best of `n` frames, printed (`docs/perf.md`).
use std::time::{Duration, Instant};

use iced::Size;
use iced::advanced::renderer::Headless;
use lucidra_app::app::{Message, State};
use lucidra_app::look_fade::Shot;
use lucidra_core::settings::ThemeMode;
use lucidra_kit::testing::gpu::{self, Kept};
use lucidra_kit::testing::{Direction, ThemeId};

mod common;
use common::mock_library::{SIZE, state};

fn ms(d: Duration) -> f64 {
    d.as_secs_f64() * 1e3
}

/// One GPU test at a time in this binary: parallel wgpu devices crashed Windows CI's adapter
/// (0xc0000005, run 49089470371). Each test holds this for its whole body.
static GPU: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn one_gpu() -> std::sync::MutexGuard<'static, ()> {
    GPU.lock().unwrap_or_else(|e| e.into_inner())
}

fn renderer() -> Option<iced::Renderer> {
    let r = gpu::renderer();
    if r.is_none() {
        assert!(
            std::env::var_os("LUCIDRA_REQUIRE_GPU").is_none(),
            "LUCIDRA_REQUIRE_GPU: no wgpu adapter"
        );
        eprintln!("theme_crossfade_gpu: no wgpu adapter, skipped");
    }
    r
}

/// The window drawn: one frame of the app's view at `logical` x `scale`.
fn draw(
    r: &mut iced::Renderer,
    s: &State,
    kept: &mut Kept,
    logical: Size,
    scale: f32,
) -> (u32, u32, Vec<u8>, Duration) {
    // (the view applies the state's own look; the theme given here is only the start)
    gpu::frame_kept(
        r,
        kept,
        || lucidra_app::view::view(s),
        logical,
        scale,
        ThemeId::Sapphire,
        Direction::Ltr,
    )
}

/// What the runtime does in the turn of a change: render the last drawn layers and read them
/// back.
fn capture(r: &mut iced::Renderer, (w, h): (u32, u32), scale: f32) -> (Vec<u8>, Duration) {
    let bg = lucidra_kit::themes::c().bg;
    let started = Instant::now();
    let px = r.screenshot(Size::new(w, h), scale, bg);
    (px, started.elapsed())
}

/// A window of the mock library, opened, drawn twice at rest.
fn window(r: &mut iced::Renderer, logical: Size, scale: f32) -> (State, Kept, Instant) {
    let mut s = state(ThemeId::Sapphire);
    s.window_size = logical;
    let _ = s.update(Message::Opened(iced::window::Id::unique()));
    let mut kept = Kept::default();
    let _ = draw(r, &s, &mut kept, logical, scale);
    let _ = draw(r, &s, &mut kept, logical, scale);
    let t0 = Instant::now() + Duration::from_secs(5);
    let _ = s.update(Message::Tick(t0));
    let _ = s.update(Message::Tick(t0 + Duration::from_secs(3)));
    let t = s.now;
    (s, kept, t)
}

fn flip(s: &mut State) {
    s.settings.appearance.mode = match s.theme().light {
        true => ThemeMode::Dark,
        false => ThemeMode::Light,
    };
}

/// The mean absolute RGB difference of two frames.
fn mean_diff(a: &[u8], b: &[u8]) -> f64 {
    let sum: u64 = (a.chunks(4).zip(b.chunks(4)))
        .map(|(p, q)| (0..3).map(|k| u64::from(p[k].abs_diff(q[k]))).sum::<u64>())
        .sum();
    sum as f64 / (a.len() / 4 * 3) as f64
}

/// AC-TCF-3, in the order a real window runs it: the change asks for the picture (taken at once,
/// from the frame last drawn), a redraw happens before the answer arrives (iced answers a
/// screenshot as a user event after the next `RedrawRequested`), and only then the picture. No frame
/// shows the new look before the picture does.
#[test]
fn ac_tcf_3_no_frame_shows_the_new_look_before_the_picture() {
    let _gpu = one_gpu();
    let Some(mut r) = renderer() else { return };
    let (mut s, mut kept, t0) = window(&mut r, SIZE, 1.0);
    let (w, h, old, _) = draw(&mut r, &s, &mut kept, SIZE, 1.0);
    // the change: asked, the old frame taken in the same turn
    flip(&mut s);
    let at = t0 + Duration::from_millis(10);
    let _ = s.update(Message::Tick(at));
    let ticket = s.look_fade.pending().expect("asked");
    let (shot, _) = capture(&mut r, (w, h), 1.0);
    assert!(
        mean_diff(&shot, &old) < 0.05,
        "the capture is the old frame"
    );
    // the redraw before the answer: still the old look, pixel for pixel
    let (_, _, between, _) = draw(&mut r, &s, &mut kept, SIZE, 1.0);
    assert!(
        mean_diff(&between, &old) < 0.05,
        "a frame before the picture shows the new look ({:.3})",
        mean_diff(&between, &old)
    );
    // the answer: the new look comes in with the picture on top, in the very next frame
    let _ = s.update(Message::LookShot(
        ticket,
        Shot::new(w, h, shot.into(), 1.0),
        at + Duration::from_millis(20),
    ));
    let (_, _, first, _) = draw(&mut r, &s, &mut kept, SIZE, 1.0);
    assert!(
        mean_diff(&first, &old) < 1.0,
        "the first frame after the answer is the old frame ({:.3})",
        mean_diff(&first, &old)
    );
    // ... and it fades into the new look
    let _ = s.update(Message::Tick(at + Duration::from_millis(220)));
    let (_, _, late, _) = draw(&mut r, &s, &mut kept, SIZE, 1.0);
    let _ = s.update(Message::Tick(at + Duration::from_secs(2)));
    let (_, _, new, _) = draw(&mut r, &s, &mut kept, SIZE, 1.0);
    assert!(mean_diff(&new, &old) > 10.0, "the new look differs");
    assert!(
        mean_diff(&late, &new) < mean_diff(&first, &new),
        "and the picture fades out"
    );
    // no answer: the new look after CROSSFADE_LATE, not stuck on the old one
    flip(&mut s);
    let t = s.now + Duration::from_millis(10);
    let _ = s.update(Message::Tick(t));
    assert!(s.look_fade.pending().is_some());
    let (_, _, held, _) = draw(&mut r, &s, &mut kept, SIZE, 1.0);
    assert!(mean_diff(&held, &new) < 0.05, "held while it waits");
    let _ = s.update(Message::Tick(t + Duration::from_millis(60)));
    let (_, _, due, _) = draw(&mut r, &s, &mut kept, SIZE, 1.0);
    assert!(mean_diff(&due, &new) > 10.0, "instant after the wait");
}

/// A glass menu on screen when the picture is taken: the capture re-prepares the glass of the
/// last frame, and the frames after it are the same as without a capture.
#[test]
fn glass_on_screen_survives_a_capture() {
    let _gpu = one_gpu();
    use lucidra_app::context::{self as ctx, Place};
    use lucidra_app::library;
    let Some(mut r) = renderer() else { return };
    let (mut s, mut kept, t0) = window(&mut r, SIZE, 1.0);
    let tile = {
        let cat = s.library.catalog.as_ref().unwrap();
        Place::Tile {
            item: 3,
            id: cat.items[3].id,
            file: cat.items[3].file,
            from: library::From::Timeline,
        }
    };
    let _ = s.update(Message::Ctx(ctx::Msg::Open(
        tile,
        iced::Point::new(520.0, 260.0),
        false,
    )));
    let _ = s.update(Message::Tick(t0 + Duration::from_secs(2)));
    let _ = draw(&mut r, &s, &mut kept, SIZE, 1.0);
    let (w, h, before, _) = draw(&mut r, &s, &mut kept, SIZE, 1.0);
    let snaps = lucidra_kit::glass::STATS
        .snapshots
        .load(std::sync::atomic::Ordering::Relaxed);
    let (shot, _) = capture(&mut r, (w, h), 1.0);
    assert!(
        mean_diff(&shot, &before) < 2.0,
        "the capture holds the menu ({:.3})",
        mean_diff(&shot, &before)
    );
    let (_, _, after, _) = draw(&mut r, &s, &mut kept, SIZE, 1.0);
    assert!(
        mean_diff(&after, &before) < 0.05,
        "the frame after a capture is the frame before it ({:.3})",
        mean_diff(&after, &before)
    );
    assert_eq!(
        lucidra_kit::glass::STATS
            .snapshots
            .load(std::sync::atomic::Ordering::Relaxed),
        snaps,
        "the capture takes no new glass snapshot"
    );
    // and a theme change with the menu open crossfades without a panic or a stale glass
    flip(&mut s);
    let at = s.now + Duration::from_millis(10);
    let _ = s.update(Message::Tick(at));
    let ticket = s.look_fade.pending().expect("asked");
    let (shot, _) = capture(&mut r, (w, h), 1.0);
    let _ = s.update(Message::LookShot(
        ticket,
        Shot::new(w, h, shot.into(), 1.0),
        at + Duration::from_millis(5),
    ));
    let _ = draw(&mut r, &s, &mut kept, SIZE, 1.0);
    let _ = s.update(Message::Tick(at + Duration::from_secs(2)));
    let (_, _, rest, _) = draw(&mut r, &s, &mut kept, SIZE, 1.0);
    assert!(
        mean_diff(&rest, &before) > 5.0,
        "the new look, menu and all"
    );
}

/// AC-TCF-6: the costs, per screen size.
#[test]
fn ac_tcf_6_the_crossfade_costs_one_capture_and_a_screen_of_memory() {
    let _gpu = one_gpu();
    let Some(mut r) = renderer() else { return };
    let n: usize = std::env::var("LUCIDRA_TCF_MEASURE")
        .ok()
        .and_then(|n| n.parse().ok())
        .unwrap_or(1);
    let cases = match n > 1 {
        true => vec![
            (Size::new(1280.0, 800.0), 1.0),
            (Size::new(3840.0, 2160.0), 1.0),
            (Size::new(1280.0, 720.0), 2.0),
        ],
        false => vec![(SIZE, 1.0)],
    };
    for (logical, scale) in cases {
        let (mut s, mut kept, t0) = window(&mut r, logical, scale);
        let best = |f: &mut dyn FnMut() -> Duration| (0..n).map(|_| f()).min().unwrap_or_default();
        let page = best(&mut || draw(&mut r, &s, &mut kept, logical, scale).3);
        let (w, h, _, _) = draw(&mut r, &s, &mut kept, logical, scale);
        let cap = best(&mut || capture(&mut r, (w, h), scale).1);
        // a change, again and again (a fresh picture each time, as one change makes), in the
        // order of a real window: ask, the picture, its first frame
        let mut at = t0 + Duration::from_secs(10);
        let (mut first, mut held) = (Duration::MAX, 0);
        for _ in 0..n.min(5) {
            let (_, _, _, _) = draw(&mut r, &s, &mut kept, logical, scale);
            flip(&mut s);
            at += Duration::from_secs(5);
            let _ = s.update(Message::Tick(at));
            let ticket = s.look_fade.pending().expect("asked once");
            let (px, _) = capture(&mut r, (w, h), scale);
            let _ = s.update(Message::LookShot(
                ticket,
                Shot::new(w, h, px.into(), scale),
                at + Duration::from_millis(2),
            ));
            held = s.look_fade.held_bytes();
            assert!(held <= (w * h * 4) as usize, "AC-TCF-6: at most a screen");
            first = first.min(draw(&mut r, &s, &mut kept, logical, scale).3);
        }
        let mut during = Vec::new();
        for step in [60u64, 100, 160, 220] {
            let _ = s.update(Message::Tick(at + Duration::from_millis(2 + step)));
            during.push(draw(&mut r, &s, &mut kept, logical, scale).3);
        }
        let _ = s.update(Message::Tick(at + Duration::from_millis(52)));
        let steady = best(&mut || draw(&mut r, &s, &mut kept, logical, scale).3);
        let _ = s.update(Message::Tick(at + Duration::from_secs(1)));
        assert!(
            !s.look_fade.has_shot() && !s.animating(),
            "AC-TCF-6: freed, clock off"
        );
        let _ = draw(&mut r, &s, &mut kept, logical, scale);
        let after = best(&mut || draw(&mut r, &s, &mut kept, logical, scale).3);
        println!(
            "theme_crossfade_gpu {w}x{h} (logical {}x{} at {scale}x, best of {n}): page {:.1} ms, \
             capture {:.1} ms, first fade frame {:.1} ms, fade frames {:?} ms (steady {:.1} ms), \
             page after {:.1} ms, picture held {:.2} MB",
            logical.width,
            logical.height,
            ms(page),
            ms(cap),
            ms(first),
            during
                .iter()
                .map(|d| (ms(*d) * 10.0).round() / 10.0)
                .collect::<Vec<_>>(),
            ms(steady),
            ms(after),
            held as f64 / 1e6
        );
    }
}

/// AC-TCF-6: twenty quick changes (20 ms apart): one capture while a fade runs, not one per change.
#[test]
fn ac_tcf_6_quick_changes_share_one_capture() {
    let _gpu = one_gpu();
    let Some(mut r) = renderer() else { return };
    let (mut s, mut kept, t0) = window(&mut r, SIZE, 1.0);
    let (w, h, _, _) = draw(&mut r, &s, &mut kept, SIZE, 1.0);
    let (mut captures, mut spent) = (0u32, Duration::ZERO);
    let at = t0 + Duration::from_secs(10);
    for i in 0..20u64 {
        flip(&mut s);
        let t = at + Duration::from_millis(20 * i);
        let _ = s.update(Message::Tick(t));
        if let Some(ticket) = s.look_fade.pending() {
            let (px, took) = capture(&mut r, (w, h), 1.0);
            captures += 1;
            spent += took;
            let _ = s.update(Message::LookShot(
                ticket,
                Shot::new(w, h, px.into(), 1.0),
                t + Duration::from_millis(2),
            ));
        }
        let _ = draw(&mut r, &s, &mut kept, SIZE, 1.0);
    }
    println!(
        "theme_crossfade_gpu quick changes: 20 changes in 400 ms, {captures} captures, {:.1} ms",
        ms(spent)
    );
    assert!(
        captures <= 2,
        "{captures} captures for one fade's worth of changes"
    );
}
