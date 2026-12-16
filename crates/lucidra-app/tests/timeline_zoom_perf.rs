// SPDX-License-Identifier: GPL-3.0-or-later
//! AC-TZ-6 timing (docs/perf.md "Timeline zoom"): a zoom step with 100,000 items, at rest and
//! while the tiles glide, against the 16 ms frame budget. The CPU side of a frame is what the UI
//! thread builds (the window's view and the grid's scroll area), as `library_perf.rs` measures it.
//! `cargo test --release -p lucidra-app --test timeline_zoom_perf -- --ignored --nocapture`.
mod common;

use std::time::{Duration, Instant};

use iced::Size;
use lucidra_app::app::{Message, State};
use lucidra_app::library::{Msg, Which};
use lucidra_app::zoom::Msg as Zoom;
use lucidra_app::zoom::keys::Step;
use lucidra_core::settings::{GridLayout, Settings};

fn stats(mut v: Vec<f64>) -> String {
    v.sort_by(f64::total_cmp);
    let p = |q: f64| v[((v.len() - 1) as f64 * q) as usize];
    format!(
        "p50 {:.3} ms, p99 {:.3} ms, max {:.3} ms (n={})",
        p(0.5),
        p(0.99),
        p(1.0),
        v.len()
    )
}

/// What the UI thread builds for one frame at the state's level.
fn frame(s: &State, width: f32) -> f64 {
    let t = Instant::now();
    let e = lucidra_app::view::view(s);
    let grid = lucidra_app::view::library::timeline_grid(
        s,
        lucidra_app::i18n::s(),
        Size::new(width + 76.0, 900.0),
        GridLayout::Justified,
    );
    drop((e, grid));
    t.elapsed().as_secs_f64() * 1e3
}

fn state() -> State {
    common::gpu();
    let mut s = State::new(Settings::default());
    s.window_size = Size::new(1280.0, 900.0);
    s.library.show(common::catalog(100_000));
    let _ = s.update(Message::Tick(s.now + Duration::from_secs(5)));
    s
}

#[test]
#[ignore = "a measurement: run with --release --ignored --nocapture"]
fn ac_tz_6_a_zoom_step_with_100k_items_at_rest_and_gliding() {
    let width = lucidra_app::view::library::grid_width(
        {
            let s = state();
            s.content_width()
        },
        true,
    )
    .floor();
    let mut s = state();
    let h = s
        .library
        .layout(Which::Timeline, width, GridLayout::Justified)
        .height;
    let mut steps = Vec::new();
    let mut glide_frames = Vec::new();
    let mut rest_frames = Vec::new();
    // down through the levels and back up, at several places in the library
    for place in [0.05, 0.3, 0.5, 0.9] {
        for dir in [Step::Smaller, Step::Bigger] {
            for _ in 0..5 {
                let y = (h * place) as f32;
                let _ = s.update(Message::Library(Msg::Scrolled(
                    Which::Timeline,
                    y,
                    780.0,
                    width,
                )));
                let t = Instant::now();
                let _ = s.update(Message::Zoom(Zoom::Key(dir)));
                steps.push(t.elapsed().as_secs_f64() * 1e3);
                // the glide: a frame every 16 ms of it
                let start = s.now;
                for ms in (0..400).step_by(16) {
                    let _ = s.update(Message::Tick(start + Duration::from_millis(ms)));
                    glide_frames.push(frame(&s, width));
                }
                let _ = s.update(Message::Tick(start + Duration::from_secs(5)));
                assert!(!s.animating(), "idle after the glide: clock off");
                rest_frames.push(frame(&s, width));
            }
        }
    }
    println!("PERF zoom_step_update_100k {}", stats(steps));
    println!("PERF zoom_glide_frame_100k {}", stats(glide_frames));
    println!("PERF zoom_rest_frame_100k {}", stats(rest_frames));
    // each level's frame at rest, mid-library
    for zoom in lucidra_core::zoom::Zoom::ALL {
        s.settings.library.timeline_zoom = zoom;
        let g = s
            .library
            .layout(Which::Timeline, width, s.shape_of(Some(Which::Timeline)));
        let y = g.height / 2.0;
        let _ = s.update(Message::Library(Msg::Scrolled(
            Which::Timeline,
            y,
            780.0,
            width,
        )));
        let v: Vec<f64> = (0..200).map(|_| frame(&s, width)).collect();
        println!("PERF level_frame_100k level={zoom:?} {}", stats(v));
    }
}
