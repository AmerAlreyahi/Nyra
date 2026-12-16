// SPDX-License-Identifier: GPL-3.0-or-later
//! The window behind Settings is blurred and dimmed (owner 2026-12-15: "the focus should be on
//! settings"): captured once when the dialog opens, kept while it is open, drawn frosted under the
//! dim. Real wgpu frames (lavapipe in CI, drawn as hardware on purpose).
//! `LUCIDRA_REQUIRE_GPU=1`: a missing adapter fails instead of skipping.
use std::sync::atomic::Ordering;
use std::time::Duration;

use lucidra_app::app::{Message, SettingsPage, State};
use lucidra_core::settings::ThemeMode;
use lucidra_kit::glass::STATS;
use lucidra_kit::testing::gpu::{self, Kept};
use lucidra_kit::testing::{Direction, ThemeId};

mod common;
use common::mock_library::{SIZE, state};

static GPU: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn draw(r: &mut iced::Renderer, s: &State, kept: &mut Kept) -> Vec<u8> {
    gpu::frame_kept(
        r,
        kept,
        || lucidra_app::view::view(s),
        SIZE,
        1.0,
        ThemeId::Sapphire,
        Direction::Ltr,
    )
    .2
}

/// Sum of neighbouring-pixel differences in the strip left of the dialog (the page behind it):
/// high for a sharp picture, low for a blurred one.
fn edges(f: &[u8]) -> u64 {
    let mut sum = 0u64;
    for y in 100..700usize {
        for x in 20..110usize {
            let i = (y * 1280 + x) * 4;
            sum += (0..3)
                .map(|k| u64::from(f[i + k].abs_diff(f[i + 4 + k])))
                .sum::<u64>();
        }
    }
    sum
}

#[test]
fn settings_blurs_the_window_behind_it_with_one_capture() {
    let _g = GPU.lock().unwrap_or_else(|e| e.into_inner());
    let Some(mut r) = gpu::renderer() else {
        assert!(
            std::env::var_os("LUCIDRA_REQUIRE_GPU").is_none(),
            "no adapter"
        );
        return;
    };
    common::gpu();
    for mode in [ThemeMode::Light, ThemeMode::Dark, ThemeMode::Oled] {
        let mut s = state(ThemeId::Sapphire);
        s.settings.appearance.mode = mode;
        s.window_size = SIZE;
        let _ = s.update(Message::Opened(iced::window::Id::unique()));
        let mut kept = Kept::default();
        let _ = draw(&mut r, &s, &mut kept);
        let _ = s.update(Message::OpenSettings);
        let before = STATS.snapshots.load(Ordering::Relaxed);
        let t0 = s.now;
        let started = std::time::Instant::now();
        let first = draw(&mut r, &s, &mut kept);
        let open_ms = started.elapsed().as_secs_f64() * 1e3;
        for i in 1..=30u64 {
            let _ = s.update(Message::Tick(t0 + Duration::from_millis(i * 16)));
            let _ = draw(&mut r, &s, &mut kept);
        }
        let _ = s.update(Message::SettingsPage(SettingsPage::Sources));
        for i in 31..=60u64 {
            let _ = s.update(Message::Tick(t0 + Duration::from_millis(i * 16)));
            let _ = draw(&mut r, &s, &mut kept);
        }
        let blurred = draw(&mut r, &s, &mut kept);
        let taken = STATS.snapshots.load(Ordering::Relaxed) - before;
        assert_eq!(
            taken, 1,
            "{mode:?}: one capture while Settings stays open ({taken})"
        );
        s.settings.appearance.reduce_transparency = true;
        let _ = s.update(Message::Tick(t0 + Duration::from_secs(3)));
        let flat = draw(&mut r, &s, &mut kept);
        let (b, f) = (edges(&blurred), edges(&flat));
        eprintln!(
            "{mode:?}: first open frame {open_ms:.1} ms, capture {:.1} ms, edges blurred {b} flat {f}",
            STATS.snapshot_us.load(Ordering::Relaxed) as f64 / 1e3
        );
        let _ = first;
        // (OLED's page behind is dark and flat already: a smaller difference)
        assert!(
            b * 10 < f * 9 || mode == ThemeMode::Oled,
            "{mode:?}: the page behind is blurred ({b} vs {f})"
        );
    }
}

/// Owner 2026-12-16: a new theme chosen in Settings shows behind Settings at once (the picture
/// behind is retaken once for the new theme, not kept from the old one).
#[test]
fn owner_2026_12_16_a_new_theme_retakes_the_page_behind_settings() {
    let _g = GPU.lock().unwrap_or_else(|e| e.into_inner());
    let Some(mut r) = gpu::renderer() else {
        assert!(
            std::env::var_os("LUCIDRA_REQUIRE_GPU").is_none(),
            "no adapter"
        );
        return;
    };
    common::gpu();
    let mut s = state(ThemeId::Sapphire);
    s.settings.appearance.mode = ThemeMode::Dark;
    s.window_size = SIZE;
    let _ = s.update(Message::Opened(iced::window::Id::unique()));
    let mut kept = Kept::default();
    let _ = draw(&mut r, &s, &mut kept);
    let _ = s.update(Message::OpenSettings);
    let t0 = s.now;
    for i in 1..=10u64 {
        let _ = s.update(Message::Tick(t0 + Duration::from_millis(i * 16)));
        let _ = draw(&mut r, &s, &mut kept);
    }
    let dark = strip_luma(&draw(&mut r, &s, &mut kept));
    let before = STATS.snapshots.load(Ordering::Relaxed);
    s.settings.appearance.mode = ThemeMode::Light;
    for i in 11..=60u64 {
        let _ = s.update(Message::Tick(t0 + Duration::from_millis(i * 16)));
        let _ = draw(&mut r, &s, &mut kept);
    }
    let light = strip_luma(&draw(&mut r, &s, &mut kept));
    let taken = STATS.snapshots.load(Ordering::Relaxed) - before;
    assert_eq!(taken, 1, "one capture for the new theme ({taken})");
    assert!(
        light > dark * 2.0,
        "the page behind turned light with the theme ({dark:.1} -> {light:.1})"
    );
}

/// Mean luma (0..255) of the strip left of the dialog: the sidebar and the page's edge.
fn strip_luma(f: &[u8]) -> f64 {
    let (mut sum, mut n) = (0f64, 0f64);
    for y in 100..700usize {
        for x in 20..110usize {
            let i = (y * 1280 + x) * 4;
            sum += 0.2126 * f64::from(f[i])
                + 0.7152 * f64::from(f[i + 1])
                + 0.0722 * f64::from(f[i + 2]);
            n += 1.0;
        }
    }
    sum / n
}

/// The page behind a dialog stays in view (owner 2026-12-16: "i said blur it, not hide it"):
/// on the GPU path (blur) it keeps at least half of its brightness behind Settings and behind the
/// search window, in a dark and a light theme. Before the fix the veil was an opaque dark glass
/// face under a 55 % dim: ~0.1.
#[test]
fn ac_modal_bg_1_the_page_behind_stays_visible_on_the_gpu_path() {
    let _g = GPU.lock().unwrap_or_else(|e| e.into_inner());
    let Some(mut r) = gpu::renderer() else {
        assert!(
            std::env::var_os("LUCIDRA_REQUIRE_GPU").is_none(),
            "no adapter"
        );
        return;
    };
    common::gpu();
    for mode in [ThemeMode::Dark, ThemeMode::Light] {
        for open in [Message::OpenSettings, Message::FocusSearch] {
            let mut s = state(ThemeId::Sapphire);
            s.settings.appearance.mode = mode;
            s.window_size = SIZE;
            let _ = s.update(Message::Opened(iced::window::Id::unique()));
            let mut kept = Kept::default();
            let _ = draw(&mut r, &s, &mut kept);
            let page = strip_luma(&draw(&mut r, &s, &mut kept));
            let _ = s.update(open.clone());
            let t0 = s.now;
            let mut f = Vec::new();
            for i in 0..=40u64 {
                let _ = s.update(Message::Tick(t0 + Duration::from_millis(i * 16)));
                f = draw(&mut r, &s, &mut kept);
            }
            let behind = strip_luma(&f);
            eprintln!(
                "{mode:?} {open:?}: page {page:.1}, behind the dialog {behind:.1}, ratio {:.2}",
                behind / page
            );
            assert!(
                behind >= page * 0.5,
                "{mode:?}: the page behind is visible ({behind:.1} of {page:.1})"
            );
        }
    }
}
