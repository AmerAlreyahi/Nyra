// SPDX-License-Identifier: GPL-3.0-or-later
//! AC-VIEW-3 timing (docs/perf.md): a step to a preloaded neighbour is one `update` and one
//! `view` (the texture is already on the GPU; the frame then draws one quad). Measured on the
//! CPU side, release build:
//! `cargo test --release -p lucidra-app --test viewer_perf -- --ignored --nocapture`.
use std::path::PathBuf;
use std::time::Instant;

use iced::Size;
use lucidra_app::app::{Message, State};
use lucidra_app::viewer::{Go, Msg};
use lucidra_core::settings::Settings;
use lucidra_media::image::orient::Orientation;
use lucidra_media::image::{Format, Header};

#[test]
#[ignore = "a measurement: run with --release --ignored --nocapture"]
fn ac_view_3_step_to_a_preloaded_neighbour() {
    let mut s = State::new(Settings::default());
    s.viewer.viewport = Size::new(1280.0, 800.0);
    // five 24 MP photos' screen levels (2560 × 1707) in the window, as after preloading
    let files: Vec<PathBuf> = (0..5)
        .map(|i| PathBuf::from(format!("/p/{i}.jpg")))
        .collect();
    let header = Header {
        format: Format::Jpeg,
        width: 6000,
        height: 4000,
        orientation: Orientation::UPRIGHT,
        file_bytes: 9_600_000,
    };
    for i in 0..5 {
        let px = vec![(i * 40) as u8; 2560 * 1707 * 4];
        s.viewer
            .show_decoded(files.clone(), i, header, (2560, 1707, px), None);
    }
    s.viewer.index = 0;
    let mut times = Vec::new();
    for round in 0..200 {
        let go = if (round / 4) % 2 == 0 {
            Go::Next
        } else {
            Go::Previous
        };
        let t = Instant::now();
        let _ = s.update(Message::Viewer(Msg::Go(go)));
        let view = lucidra_app::view::view(&s);
        std::hint::black_box(&view);
        drop(view);
        times.push(t.elapsed().as_secs_f64() * 1e3);
    }
    times.sort_by(f64::total_cmp);
    let p = |q: f64| times[((times.len() - 1) as f64 * q) as usize];
    println!(
        "PERF viewer_step_ms p50={:.3} p95={:.3} max={:.3} (update + view, n={})",
        p(0.5),
        p(0.95),
        p(1.0),
        times.len()
    );
    assert!(p(0.95) < 16.0, "a step must fit in a frame");
}
