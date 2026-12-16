// SPDX-License-Identifier: GPL-3.0-or-later
//! AC-FG-1 on the GPU (lavapipe in CI, drawn as hardware on purpose): the floating player over the
//! library is real glass over a snapshot of the window (`glass::live`), in Daylight, Sapphire and
//! OLED, retaken when the page under it moves (at most every `RETAKE_GAP`), kept while nothing
//! moves, and the flat face with Reduce transparency.
//! `LUCIDRA_REQUIRE_GPU=1`: a missing adapter fails instead of skipping.
//! `LUCIDRA_GLASS_PNG=1`: writes the renders to `docs/design/glass/float-*.png`.
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

mod common;
use common::floating::{film_in_card, settle, song};
use common::mock_library::{SIZE, state};
use lucidra_app::app::{Message, State};
use lucidra_app::library::{Msg, Which};
use lucidra_kit::glass::{RETAKE_GAP, STATS};
use lucidra_kit::testing::gpu::{self, Kept};
use lucidra_kit::testing::{self, Direction, ThemeId};

/// (the glass counters are the process's: the tests of this file take turns)
static TURN: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn snaps() -> u64 {
    STATS.snapshots.load(Ordering::Relaxed)
}

/// Mean absolute RGB difference of two frames inside the bottom-end corner where the card is.
fn corner_diff(a: &[u8], b: &[u8], w: u32) -> f64 {
    let (mut sum, mut n) = (0u64, 0u64);
    for y in 560..SIZE.height as u32 {
        for x in 780..SIZE.width as u32 - 20 {
            let i = ((y * w + x) * 4) as usize;
            sum += (0..3)
                .map(|k| u64::from(a[i + k].abs_diff(b[i + k])))
                .sum::<u64>();
            n += 3;
        }
    }
    sum as f64 / n as f64
}

#[test]
fn ac_fg_1_the_floating_player_is_glass_over_the_library_on_the_gpu() {
    let _turn = TURN.lock().unwrap_or_else(|e| e.into_inner());
    let Some(mut r) = gpu::renderer() else {
        assert!(
            std::env::var_os("LUCIDRA_REQUIRE_GPU").is_none(),
            "LUCIDRA_REQUIRE_GPU: no wgpu adapter"
        );
        eprintln!("float_glass_gpu: no wgpu adapter, skipped");
        return;
    };
    common::gpu();
    for (id, theme) in [
        ("daylight", ThemeId::Daylight.theme()),
        ("sapphire", ThemeId::Sapphire.theme()),
        ("oled", &lucidra_kit::themes::OLED),
    ] {
        for film in [false, true] {
            let mut s = state(ThemeId::Sapphire);
            s.settings.appearance.mode = match id {
                "daylight" => lucidra_core::settings::ThemeMode::Light,
                "sapphire" => lucidra_core::settings::ThemeMode::Dark,
                _ => lucidra_core::settings::ThemeMode::Oled,
            };
            match film {
                true => film_in_card(&mut s),
                false => song(&mut s),
            }
            settle(&mut s);
            let mut kept = Kept::default();
            let mut draw = |r: &mut iced::Renderer, s: &State| {
                gpu::frame_in(
                    r,
                    &mut kept,
                    || lucidra_app::view::view(s),
                    SIZE,
                    1.0,
                    theme,
                    Direction::Ltr,
                )
            };
            let _ = draw(&mut r, &s);
            let before = snaps();
            let (w, _, glassy, _) = draw(&mut r, &s);
            let _ = draw(&mut r, &s);
            assert!(
                snaps() - before <= 1,
                "{id} film={film}: a still page is captured at most once, then kept"
            );
            assert!(
                lucidra_kit::glass::support() == Some(true),
                "the glass pipeline was made"
            );
            // the flat face, in the same place: the glass differs from it only at the card
            s.settings.appearance.reduce_transparency = true;
            let (_, _, flat, _) = draw(&mut r, &s);
            s.settings.appearance.reduce_transparency = false;
            let d = corner_diff(&flat, &glassy, w);
            assert!(
                d > 1.0,
                "AC-FG-1 {id} film={film}: glass, not the flat face ({d:.2})"
            );
            // the page moves: one retake, once the gap has passed
            let _ = draw(&mut r, &s);
            let n = snaps();
            let _ = s.update(Message::Library(Msg::Scrolled(
                Which::Timeline,
                300.0,
                700.0,
                900.0,
            )));
            let _ = draw(&mut r, &s);
            // (inside the gap the older picture is kept; a slow software frame may be past it)
            assert!(snaps() <= n + 1);
            std::thread::sleep(RETAKE_GAP + Duration::from_millis(30));
            let _ = draw(&mut r, &s);
            assert_eq!(snaps(), n + 1, "{id}: the scrolled page is captured again");
            let t = Instant::now();
            let _ = draw(&mut r, &s);
            assert_eq!(snaps(), n + 1, "still again: kept ({:?})", t.elapsed());
            if std::env::var_os("LUCIDRA_GLASS_PNG").is_some() {
                let dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                    .join("../../docs/design/glass");
                std::fs::create_dir_all(&dir).unwrap();
                let kind = if film { "card" } else { "pill" };
                testing::write_png(
                    &dir.join(format!("float-{kind}-glass-{id}-1280x800.png")),
                    w,
                    SIZE.height as u32,
                    &glassy,
                )
                .unwrap();
                testing::write_png(
                    &dir.join(format!("float-{kind}-flat-{id}-1280x800.png")),
                    w,
                    SIZE.height as u32,
                    &flat,
                )
                .unwrap();
            }
        }
    }
}

/// `LUCIDRA_GLASS_MEASURE=<n>`: what one `glass::live` retake costs (capture, upload, blur) on
/// this adapter at 1280x800 and 2560x1440, best of `n`, against a frame that retakes nothing.
#[test]
fn measure_a_retake() {
    let Some(n) = std::env::var("LUCIDRA_GLASS_MEASURE")
        .ok()
        .and_then(|n| n.parse::<usize>().ok())
    else {
        return;
    };
    let _turn = TURN.lock().unwrap_or_else(|e| e.into_inner());
    let Some(mut r) = gpu::renderer() else { return };
    common::gpu();
    for (w, h, scale) in [(1280.0, 800.0, 1.0), (1280.0, 720.0, 2.0)] {
        let size = iced::Size::new(w, h);
        let mut s = state(ThemeId::Sapphire);
        s.window_size = size;
        song(&mut s);
        settle(&mut s);
        let mut kept = Kept::default();
        let mut draw = |r: &mut iced::Renderer, s: &State| {
            gpu::frame_in(
                r,
                &mut kept,
                || lucidra_app::view::view(s),
                size,
                scale,
                ThemeId::Sapphire.theme(),
                Direction::Ltr,
            )
            .3
        };
        let _ = draw(&mut r, &s);
        let _ = draw(&mut r, &s);
        // (each round: scroll, wait the gap out, draw: that frame retakes the picture; draw the
        // same page again: no retake)
        let mut kept_t = Duration::MAX;
        let mut best = (Duration::MAX, 0u64);
        for i in 0..n {
            let _ = s.update(Message::Library(Msg::Scrolled(
                Which::Timeline,
                10.0 * (i + 1) as f32,
                700.0,
                900.0,
            )));
            std::thread::sleep(RETAKE_GAP + Duration::from_millis(20));
            let t = draw(&mut r, &s);
            best = best.min((t, STATS.snapshot_us.load(Ordering::Relaxed)));
            kept_t = kept_t.min(draw(&mut r, &s));
        }
        let still = kept_t;
        println!(
            "float_glass measure {}x{} (physical): same page, no retake {:.1} ms, retake frame {:.1} ms (retake +{:.1} ms, capture alone {:.1} ms)",
            (w * scale) as u32,
            (h * scale) as u32,
            still.as_secs_f64() * 1e3,
            best.0.as_secs_f64() * 1e3,
            (best.0.as_secs_f64() - still.as_secs_f64()) * 1e3,
            best.1 as f64 / 1e3
        );
    }
}
