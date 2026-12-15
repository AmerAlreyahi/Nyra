// SPDX-License-Identifier: GPL-3.0-or-later
//! The Viewer's glow behind a transparent image (owner, 2026-12-15): no checkerboard; the theme's
//! own background keeps the window and a very soft glow in the accent fades across the whole of
//! it, strongest at the centre, nothing at the corners.
//!
//! One quad: a small texture (an elliptical radial fade, dithered so it does not band) stretched
//! over the window by the GPU's linear filter. The texture is built once per look (theme, accent)
//! and cached: drawing it costs no allocation and no work while the picture is still.

use std::sync::Mutex;

use iced::widget::image::{FilterMethod, Handle};
use iced::{ContentFit, Element, Fill};

use super::themes::{OLED, base};

/// The texture's size: smooth enough once stretched, 160 KB.
const W: u32 = 256;
const H: u32 = 160;

/// The accent and its strength at the centre for the theme in use (Sapphire 7 %, Daylight 5 %,
/// OLED white 3.5 % so its corners stay true black; any other dark theme 7 %, light 5 %).
pub fn look() -> (iced::Color, f32) {
    // (the theme as set, not a fade scope's faded copy: the texture is built once per look)
    let t = base();
    match (t.id == OLED.id, t.light) {
        (true, _) => (iced::Color::WHITE, 0.035),
        (false, true) => (t.c.accent, 0.05),
        (false, false) => (t.c.accent, 0.07),
    }
}

/// The glow's alpha (0..=1) at `(x, y)`, each in -1..=1 across the window: `peak` at the centre,
/// 0 at the corners, a cosine ease between (no slope at either end: no visible ring or edge).
pub fn alpha_at(x: f32, y: f32, peak: f32) -> f32 {
    let t = (x.hypot(y) / std::f32::consts::SQRT_2).min(1.0);
    peak * 0.5 * (1.0 + (std::f32::consts::PI * t).cos())
}

/// The texture's bytes: straight RGBA, the alpha dithered (triangular noise of one level) so the
/// 8-bit steps of so faint a fade do not show as bands.
pub fn pixels(colour: iced::Color, peak: f32) -> Vec<u8> {
    let [r, g, b, _] = colour.into_rgba8();
    let mut out = Vec::with_capacity((W * H * 4) as usize);
    let mut seed = 0x9e37_79b9u32;
    let mut noise = || {
        // (xorshift: the same texture every time)
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        (seed >> 8) as f32 / (1u32 << 24) as f32
    };
    for j in 0..H {
        let y = (j as f32 + 0.5) / H as f32 * 2.0 - 1.0;
        for i in 0..W {
            let x = (i as f32 + 0.5) / W as f32 * 2.0 - 1.0;
            let a = alpha_at(x, y, peak) * 255.0 + noise() - noise();
            out.extend_from_slice(&[r, g, b, a.round().clamp(0.0, 255.0) as u8]);
        }
    }
    out
}

/// The texture for the theme in use, built again only when the look changes.
fn handle() -> Handle {
    static CACHE: Mutex<Option<([u8; 4], Handle)>> = Mutex::new(None);
    let (colour, peak) = look();
    let key = {
        let [r, g, b, _] = colour.into_rgba8();
        [r, g, b, (peak * 1000.0).round() as u8]
    };
    let mut slot = CACHE.lock().unwrap_or_else(|e| e.into_inner());
    match &*slot {
        Some((k, h)) if *k == key => h.clone(),
        _ => {
            let h = Handle::from_rgba(W, H, pixels(colour, peak));
            *slot = Some((key, h.clone()));
            h
        }
    }
}

/// The glow, filling its space (a layer over the stage, under the picture).
pub fn glow<'a, M: 'a>() -> Element<'a, M> {
    iced::widget::image(handle())
        .width(Fill)
        .height(Fill)
        .content_fit(ContentFit::Fill)
        .filter_method(FilterMethod::Linear)
        .into()
}

#[cfg(test)]
#[path = "glow_tests.rs"]
mod tests;
