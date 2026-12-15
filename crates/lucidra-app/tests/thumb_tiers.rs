// SPDX-License-Identifier: GPL-3.0-or-later
//! Sharp thumbnails at every zoom (docs/specs/thumb-tiers.md AC-TT-6): the Timeline at its Large
//! level, where a tile is ~900 px wide, drawn from the 320 px thumbnail (before: soft) and from the
//! 1280 px tier the grid now asks for (after: sharp), in Daylight, Sapphire and OLED, LTR and RTL.
//! Files: `fixtures/tiers-<before|after>-<theme>-<dir>@1x.png`.
mod common;

use std::time::Duration;

use iced::widget::image::Handle;
use lucidra_app::app::{Message, State};
use lucidra_app::library::Thumb;
use lucidra_core::settings::{Settings, ThemeMode};
use lucidra_core::zoom::Zoom as Level;
use lucidra_kit::testing::{self, Direction, ThemeId};
use lucidra_library::Kind;
use lucidra_media::image::testing::jpeg_of;
use lucidra_media::image::thumb;

use common::goldens::{self, SIZE, fill};

/// A photo of `w × h` full of fine detail (4 px checks, rings, a colour wash): what a 320 px
/// thumbnail loses and a 1280 px one keeps. Pure arithmetic: the same bytes on every machine.
fn detailed(w: u32, h: u32) -> Vec<u8> {
    let mut px = Vec::with_capacity((w * h * 4) as usize);
    let (cx, cy) = (w as f32 / 2.0, h as f32 / 2.0);
    for y in 0..h {
        for x in 0..w {
            let check = ((x / 4 + y / 4) % 2) as f32;
            let d = ((x as f32 - cx).powi(2) + (y as f32 - cy).powi(2)).sqrt();
            let ring = ((d / 24.0).floor() as u32 % 2) as f32;
            let k = 0.25 + 0.5 * check * (0.4 + 0.6 * ring);
            let (r, g, b) = (x as f32 / w as f32, y as f32 / h as f32, 0.55);
            px.extend_from_slice(&[
                (255.0 * (0.2 + 0.7 * r) * k * 1.6).min(255.0) as u8,
                (255.0 * (0.2 + 0.7 * g) * k * 1.6).min(255.0) as u8,
                (255.0 * b * k * 1.6).min(255.0) as u8,
                255,
            ]);
        }
    }
    jpeg_of(&px, w, h)
}

/// The tile's picture at `tier`, through the production pipeline (decode to the tier's size).
fn picture(aspect: f32, tier: u32) -> Thumb {
    thread_local! {
        static SOURCES: std::cell::RefCell<Vec<(u32, Vec<u8>)>> = const { std::cell::RefCell::new(Vec::new()) };
    }
    let (w, h) = match aspect >= 1.0 {
        true => (2560, (2560.0 / aspect).round() as u32),
        false => ((2560.0 * aspect).round() as u32, 2560),
    };
    let bytes = SOURCES.with(|s| {
        let mut s = s.borrow_mut();
        let at = match s.iter().position(|(k, _)| *k == w * 10_000 + h) {
            Some(i) => i,
            None => {
                s.push((w * 10_000 + h, detailed(w, h)));
                s.len() - 1
            }
        };
        s[at].1.clone()
    });
    let px = thumb::from_bytes_fit(bytes, tier).expect("decodes");
    let (w, h) = (px.width, px.height);
    Thumb::Picture {
        handle: Handle::from_rgba(w, h, px.pixels),
        w,
        h,
        final_: true,
        tier,
    }
}

/// The Timeline at Large with every photo drawn from `tier`.
fn state(tier: u32) -> State {
    common::gpu();
    let mut s = State::new(Settings::default());
    s.window_size = SIZE;
    // (a handful of photos: the first screen is what is drawn)
    let mut cat = common::catalog(12);
    for it in cat.items.iter_mut() {
        it.kind = Kind::Image;
    }
    fill(&mut s, cat, false);
    let cat = s.library.catalog.clone().unwrap();
    for it in &cat.items {
        s.library
            .thumbs
            .insert(it.id, picture(it.aspect(), tier), 1000);
    }
    s.settings.library.timeline_zoom = Level::Large;
    let _ = s.update(Message::Tick(s.now + Duration::from_secs(5)));
    s
}

/// The mean absolute step between neighbouring pixels (the picture's crispness) of an RGBA frame.
fn crispness(w: u32, px: &[u8]) -> f64 {
    let (mut sum, mut n) = (0u64, 0u64);
    for row in px.chunks(w as usize * 4) {
        for pair in row.as_chunks::<4>().0.windows(2) {
            sum += (0..3)
                .map(|c| i32::from(pair[0][c]).abs_diff(i32::from(pair[1][c])) as u64)
                .sum::<u64>();
            n += 3;
        }
    }
    sum as f64 / n as f64
}

/// AC-TT-6: drawn from the 1280 tier a zoomed tile keeps the detail the 320 one has lost.
#[test]
fn ac_tt_6_a_zoomed_tile_from_the_1280_tier_is_sharper_than_from_the_320_one() {
    let draw = |tier| {
        let s = state(tier);
        testing::render_rgba_in(
            || lucidra_app::view::view(&s),
            SIZE,
            1.0,
            ThemeId::Daylight.theme(),
            Direction::Ltr,
        )
    };
    let (w, _, before) = {
        let (w, h, px) = draw(320);
        (w, h, px)
    };
    let (_, _, after) = draw(1280);
    let (b, a) = (crispness(w, &before), crispness(w, &after));
    assert!(
        a > b * 1.5,
        "crispness before {b:.2}, after {a:.2}: the sharper tier must show more detail"
    );
}

/// AC-TT-6: the goldens, before and after.
#[test]
fn ac_tt_6_golden_before_the_320_tier_stretched_over_a_zoomed_tile() {
    goldens::check("thumb-tiers", "tiers", "before", || state(320), |_| {});
}

#[test]
fn ac_tt_6_golden_after_the_1280_tier_on_the_same_tile() {
    goldens::check("thumb-tiers", "tiers", "after", || state(1280), |_| {});
}

#[allow(dead_code)]
fn _unused(_: ThemeMode) {}
