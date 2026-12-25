// SPDX-License-Identifier: GPL-3.0-or-later
//! The Music filter list is the menus' real glass (AC-FD-6), drawn on the GPU in a process of its
//! own (the glass switches are the process's). Goldens: `fixtures/music-filters-glass-*`.
mod common;

use std::time::Duration;

use lucidra_app::app::State;
use lucidra_app::music_filter::{self, Field};
use lucidra_core::settings::ThemeMode;
use lucidra_kit::testing::{Direction, ThemeId};

use common::goldens::{self, SIZE};
use common::music_filters::{ask, state, warm};

/// The open Artist list's glass, on the GPU (lavapipe in CI, drawn as hardware on purpose): at rest
/// and 90 ms into its drop, Daylight, Sapphire and OLED, LTR and RTL. The card is the menus' real
/// glass surface (owner 2026-12-17: "no real glass"): it differs from the flat face (Reduce
/// transparency) inside the card and nowhere else (Daylight, Sapphire; OLED's menus are plain
/// black by AC-OLED-4), and mid-drop the whole card fades and slides together. The renders are
/// the goldens `music-filters-glass-<rest|drop>-<theme>-<dir>@1x.png` (the card's crop).
/// `LUCIDRA_REQUIRE_GPU=1`: a missing adapter fails instead of skipping.
#[test]
fn ac_fd_6_the_open_list_is_menu_glass_at_rest_and_mid_drop_on_the_gpu() {
    use lucidra_kit::testing::gpu::{self, Kept};
    let Some(mut r) = gpu::renderer() else {
        assert!(
            std::env::var_os("LUCIDRA_REQUIRE_GPU").is_none(),
            "LUCIDRA_REQUIRE_GPU: no wgpu adapter"
        );
        eprintln!("music_filters: no wgpu adapter, glass goldens skipped");
        return;
    };
    // (the card, a little more: x, y, w, h)
    let (cx, cy, cw, ch) = (290u32, 150u32, 430u32, 330u32);
    // (from the right, the card's end is its chip's: where that is, the words before it say)
    let from = std::cell::Cell::new(cx);
    let crop = |px: &[u8], w: u32, rtl: bool| -> Vec<u8> {
        let cx = if rtl { from.get() } else { cx };
        let mut out = Vec::with_capacity((cw * ch * 4) as usize);
        for y in cy..cy + ch {
            let i = ((y * w + cx) * 4) as usize;
            out.extend_from_slice(&px[i..i + (cw * 4) as usize]);
        }
        out
    };
    let mut failed = Vec::new();
    for (id, theme, mode, slack) in [
        ("daylight", ThemeId::Daylight.theme(), ThemeMode::Light, 24),
        ("sapphire", ThemeId::Sapphire.theme(), ThemeMode::Dark, 24),
        ("oled", &lucidra_kit::themes::OLED, ThemeMode::Oled, 0),
    ] {
        for dir in Direction::ALL {
            let mut s = state();
            s.settings.appearance.mode = mode;
            s.settings.appearance.language = if dir == Direction::Rtl { "ar" } else { "en" }.into();
            warm(&s);
            let chip = s.library.music.chips[Field::Artist.index()].get();
            from.set((chip.x + chip.width) as u32 - 393);
            ask(&mut s, music_filter::Msg::Open(Field::Artist));
            lucidra_kit::fade::set_cpu(false);
            let mut kept = Kept::default();
            let mut draw = |r: &mut iced::Renderer, s: &State| {
                gpu::frame_in(
                    r,
                    &mut kept,
                    || lucidra_app::view::view(s),
                    SIZE,
                    1.0,
                    theme,
                    dir,
                )
            };
            let _ = draw(&mut r, &s);
            let _ = draw(&mut r, &s);
            lucidra_kit::fade::set_cpu(false);
            let t0 = std::time::Instant::now();
            for (name, at) in [("drop", 90u64), ("rest", 9000)] {
                s.library.music.restart_drop(t0);
                s.now = t0 + Duration::from_millis(at);
                let (w, _, glassy, _) = draw(&mut r, &s);
                let glassy = crop(&glassy, w, dir == Direction::Rtl);
                if name == "drop" {
                    // the page under the card changes (Songs instead of Covers: other text, other
                    // pictures) and a NEW snapshot is taken: the card's pixels must not follow it,
                    // at the halfway frame (the glass is at full strength from the first frame, so
                    // no page text shows through the card)
                    let covers = s.settings.library.music_view;
                    s.settings.library.music_view = lucidra_core::music_view::MusicView::Songs;
                    let mut other = Kept::default();
                    let mut frame = |r: &mut iced::Renderer| {
                        gpu::frame_in(
                            r,
                            &mut other,
                            || lucidra_app::view::view(&s),
                            SIZE,
                            1.0,
                            theme,
                            dir,
                        )
                    };
                    let _ = frame(&mut r);
                    let (_, _, again, _) = frame(&mut r);
                    s.settings.library.music_view = covers;
                    // (inside the card only, 8 px in from its edge: the crop holds page around it)
                    let (x0, x1) = if dir == Direction::Rtl {
                        (101, 383)
                    } else {
                        (120, 404)
                    };
                    let again = crop(&again, w, dir == Direction::Rtl);
                    let d = (0..ch)
                        .filter(|y| (40..294).contains(y))
                        .flat_map(|y| (x0..x1).map(move |x| ((y * cw + x) * 4) as usize))
                        .filter(|&i| {
                            (0..3).map(|k| glassy[i + k].abs_diff(again[i + k])).max() > Some(40)
                        })
                        .count();
                    println!("{id} {dir:?}: {d} px of the card follow the page");
                    assert!(
                        d < 200,
                        "{id} {dir:?}: the page shows through the card mid-drop ({d} px)"
                    );
                }
                if name == "rest" && id != "oled" {
                    // the same frame with the flat face: the glass is the card's difference
                    s.settings.appearance.reduce_transparency = true;
                    let (_, _, flat, _) = draw(&mut r, &s);
                    s.settings.appearance.reduce_transparency = false;
                    let d = glassy
                        .chunks(4)
                        .zip(crop(&flat, w, dir == Direction::Rtl).chunks(4))
                        .map(|(a, b)| (0..3).map(|k| u64::from(a[k].abs_diff(b[k]))).sum::<u64>())
                        .sum::<u64>() as f64
                        / (glassy.len() as f64 / 4.0 * 3.0);
                    assert!(d > 1.0, "{id} {dir:?}: glass, not the flat face ({d:.2})");
                }
                let file =
                    goldens::file(&format!("music-filters-glass-{name}-{id}-{}@1x", dir.id()));
                if lucidra_kit::testing::goldens_comparable()
                    && let Err(e) = lucidra_kit::testing::golden::compare_within(
                        &file,
                        "music-filters",
                        &format!("glass-{name}-{id}-{}", dir.id()),
                        cw,
                        ch,
                        &glassy,
                        slack,
                    )
                {
                    failed.push(e);
                }
            }
        }
    }
    assert!(failed.is_empty(), "{}", failed.join("\n"));
}
