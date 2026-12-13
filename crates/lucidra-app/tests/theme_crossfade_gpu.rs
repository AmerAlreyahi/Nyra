// SPDX-License-Identifier: GPL-3.0-or-later
//! AC-TCF-6 on the GPU (lavapipe in CI): what the crossfade costs, on the app's real library page
//! drawn by iced's wgpu renderer offscreen. The capture is the very call the runtime makes for
//! `iced::window::screenshot` (`Headless::screenshot`: the renderer's last drawn layers rendered
//! into a texture and read back), once per change.
//!
//! - `LUCIDRA_REQUIRE_GPU=1`: a missing adapter fails instead of skipping.
//! - `LUCIDRA_TCF_MEASURE=<n>`: best of `n` frames, printed (`docs/perf.md`).
use std::time::{Duration, Instant};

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

#[test]
fn ac_tcf_6_the_crossfade_costs_one_capture_and_a_screen_of_memory() {
    let Some(mut r) = gpu::renderer() else {
        assert!(
            std::env::var_os("LUCIDRA_REQUIRE_GPU").is_none(),
            "LUCIDRA_REQUIRE_GPU: no wgpu adapter"
        );
        eprintln!("theme_crossfade_gpu: no wgpu adapter, skipped");
        return;
    };
    let n: usize = std::env::var("LUCIDRA_TCF_MEASURE")
        .ok()
        .and_then(|n| n.parse().ok())
        .unwrap_or(1);
    let mut s = state(ThemeId::Sapphire);
    let _ = s.update(Message::Opened(iced::window::Id::unique()));
    let mut kept = Kept::default();
    let draw = |r: &mut iced::Renderer, s: &State, kept: &mut Kept, theme: ThemeId| {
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
    let best = |f: &mut dyn FnMut() -> Duration| (0..n).map(|_| f()).min().unwrap_or_default();
    // the page at rest (thumbnails upload on the first frames)
    let _ = draw(&mut r, &s, &mut kept, ThemeId::Sapphire);
    let (w, h, _, _) = draw(&mut r, &s, &mut kept, ThemeId::Sapphire);
    let t0 = Instant::now() + Duration::from_secs(5);
    let _ = s.update(Message::Tick(t0));
    let _ = s.update(Message::Tick(t0 + Duration::from_secs(3)));
    let page_old = best(&mut || draw(&mut r, &s, &mut kept, ThemeId::Sapphire).3);
    // the capture: what the runtime does in the turn of the change, once
    let bg = lucidra_kit::themes::c().bg;
    let capture = best(&mut || {
        let started = Instant::now();
        let px = r.screenshot(iced::Size::new(w, h), 1.0, bg);
        let took = started.elapsed();
        assert_eq!(px.len(), (w * h * 4) as usize);
        took
    });
    // a change, again and again (a fresh picture each time, as one change makes): the new look
    // drawn before the picture arrives (what the fade must change), then the picture's first frame
    let mut theme = ThemeId::Sapphire;
    let mut at = t0 + Duration::from_secs(10);
    let mut first = Duration::MAX;
    let mut lag = 0;
    let mut held = 0;
    for _ in 0..n.min(7) {
        let (w, h, old, _) = draw(&mut r, &s, &mut kept, theme);
        theme = match theme {
            ThemeId::Sapphire => ThemeId::Daylight,
            ThemeId::Daylight => ThemeId::Sapphire,
        };
        s.settings.appearance.mode = match theme {
            ThemeId::Sapphire => ThemeMode::Dark,
            ThemeId::Daylight => ThemeMode::Light,
        };
        at += Duration::from_secs(5);
        let _ = s.update(Message::Tick(at));
        let ticket = s.look_fade.pending().expect("asked once");
        let plain = draw(&mut r, &s, &mut kept, theme).2;
        let _ = s.update(Message::LookShot(
            ticket,
            Shot::new(w, h, old.into(), 1.0),
            at + Duration::from_millis(2),
        ));
        assert!(s.animating() && s.look_fade.held());
        held = s.look_fade.held_bytes();
        assert!(
            held <= (SIZE.width * SIZE.height * 4.0) as usize,
            "AC-TCF-6: at most a screen"
        );
        // (30 ms into the fade the picture still covers most of the new look)
        let _ = s.update(Message::Tick(at + Duration::from_millis(32)));
        for frames in 0..400 {
            let f = draw(&mut r, &s, &mut kept, theme);
            if f.2 != plain {
                first = first.min(f.3);
                lag = lag.max(frames);
                break;
            }
            assert!(frames < 399, "AC-TCF-1: the old frame never showed");
            std::thread::sleep(Duration::from_millis(2));
        }
    }
    assert_eq!(
        lag, 0,
        "AC-TCF-3: the picture is on screen in its first frame (no frame of the new look alone)"
    );
    let mut during = Vec::new();
    for step in [60u64, 100, 160, 220] {
        let _ = s.update(Message::Tick(at + Duration::from_millis(2 + step)));
        during.push(draw(&mut r, &s, &mut kept, theme).3);
    }
    let _ = s.update(Message::Tick(at + Duration::from_millis(52)));
    let fading = best(&mut || draw(&mut r, &s, &mut kept, theme).3);
    // the fade is over: the picture is freed, the clock is off, the frame is the plain page
    let _ = s.update(Message::Tick(at + Duration::from_secs(1)));
    assert!(
        !s.look_fade.held() && !s.animating(),
        "AC-TCF-6: freed, clock off"
    );
    let _ = draw(&mut r, &s, &mut kept, theme);
    let page_new = best(&mut || draw(&mut r, &s, &mut kept, theme).3);
    println!(
        "theme_crossfade_gpu (1x {}x{}, best of {n}): page {:.1} ms, capture {:.1} ms, \
         first fade frame {:.1} ms, fade frames {:?} ms (steady {:.1} ms), page after {:.1} ms, \
         picture held {:.2} MB, upload lag {lag} frames",
        w,
        h,
        ms(page_old),
        ms(capture),
        ms(first),
        during
            .iter()
            .map(|d| (ms(*d) * 10.0).round() / 10.0)
            .collect::<Vec<_>>(),
        ms(fading),
        ms(page_new),
        held as f64 / 1e6
    );
}
