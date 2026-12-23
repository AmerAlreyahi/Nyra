// SPDX-License-Identifier: GPL-3.0-or-later
//! The accent glows (one module, two uses).
//!
//! [`glow`]: a soft radial glow of the theme's accent behind its content (Settings › About: the logo's halo).
//! It falls off on a smooth curve (flat in the middle, flat at the rim: no visible edge, owner
//! 2026-12-16 "fade smoothly with the bg"). One quad: a small dithered texture of the curve, built
//! once per look and cached, stretched by the GPU's linear filter (piled 8-bit discs lost the faint
//! levels: the tint came out in one channel only).
//!
//! [`window`]: the Viewer's glow behind a transparent image (owner, 2026-12-15): no checkerboard;
//! the theme's own background keeps the window and a very soft accent glow fades across all of it,
//! strongest at the centre, nothing at the corners. One quad: a small dithered texture stretched
//! by the GPU's linear filter, built once per look and cached: nothing per frame while still.
use iced::advanced::layout::Layout;
use iced::advanced::widget::Tree;
use iced::advanced::{mouse, renderer};
use iced::{Color, Element, Fill, Point, Rectangle, Size};
use std::sync::Mutex;

use iced::ContentFit;
use iced::widget::image::{FilterMethod, Handle};

use super::themes::{OLED, base, c};
use super::wrap::{Hook, wrap};

/// The glow's strength at `t` (0 = the middle, 1 = the rim), out of its peak: 1 - smoothstep, so
/// the fade has no slope at either end (a linear cone shows its rim and its tip).
pub(crate) fn falloff(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    1.0 - t * t * (3.0 - 2.0 * t)
}

struct Halo {
    /// The glow's whole radius, the height of its centre from the content's top, its peak alpha.
    radius: f32,
    centre_y: f32,
    peak: f32,
}

impl<Message> Hook<Message> for Halo {
    fn draw(
        &self,
        content: &Element<'_, Message>,
        tree: &Tree,
        renderer: &mut iced::Renderer,
        theme: &iced::Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        use iced::advanced::image::Renderer as _;
        let b = layout.bounds();
        let (cx, cy, r) = (b.x + b.width / 2.0, b.y + self.centre_y, self.radius);
        let image = iced::advanced::image::Image {
            handle: halo_handle(c().accent, self.peak),
            filter_method: FilterMethod::Linear,
            rotation: iced::Radians(0.0),
            border_radius: Default::default(),
            opacity: super::fade::alpha(),
            snap: false,
        };
        let at = Rectangle::new(Point::new(cx - r, cy - r), Size::new(2.0 * r, 2.0 * r));
        renderer.draw_image(image, at, *viewport);
        (content.as_widget()).draw(tree, renderer, theme, style, layout, cursor, viewport);
    }
}

/// The halo texture's side: smooth once stretched over a few hundred px, 64 KB.
const HALO: u32 = 128;

/// The halo's bytes: straight RGBA, `peak * falloff(r)` from the middle to the inscribed circle's
/// rim, the alpha dithered (triangular noise of one level) so the faint 8-bit steps do not band.
pub(crate) fn halo_pixels(colour: Color, peak: f32) -> Vec<u8> {
    let [r, g, b, _] = colour.into_rgba8();
    let mut out = Vec::with_capacity((HALO * HALO * 4) as usize);
    let mut seed = 0x2545_f491u32;
    let mut noise = || {
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        (seed >> 8) as f32 / (1u32 << 24) as f32
    };
    for j in 0..HALO {
        let y = (j as f32 + 0.5) / HALO as f32 * 2.0 - 1.0;
        for i in 0..HALO {
            let x = (i as f32 + 0.5) / HALO as f32 * 2.0 - 1.0;
            let t = x.hypot(y);
            let a = match t < 1.0 {
                true => peak * falloff(t) * 255.0 + noise() - noise(),
                false => 0.0,
            };
            out.extend_from_slice(&[r, g, b, a.round().clamp(0.0, 255.0) as u8]);
        }
    }
    out
}

/// The halo for this colour and peak, built again only when either changes.
fn halo_handle(colour: Color, peak: f32) -> Handle {
    static CACHE: Mutex<Option<([u8; 4], u32, Handle)>> = Mutex::new(None);
    let key = colour.into_rgba8();
    let p = (peak * 10_000.0).round() as u32;
    let mut slot = CACHE.lock().unwrap_or_else(|e| e.into_inner());
    match &*slot {
        Some((k, q, h)) if *k == key && *q == p => h.clone(),
        _ => {
            let h = crate::upload::handle(HALO, HALO, halo_pixels(colour, peak));
            *slot = Some((key, p, h.clone()));
            h
        }
    }
}

/// `content` over a glow of the accent: `peak` alpha in its middle, fading to nothing at `radius`
/// px; the middle `centre_y` px below the content's top edge, centred across.
pub fn glow<'a, Message: 'a>(
    content: impl Into<Element<'a, Message>>,
    peak: f32,
    radius: f32,
    centre_y: f32,
) -> Element<'a, Message> {
    wrap(
        content,
        Halo {
            radius,
            centre_y,
            peak,
        },
    )
}

/// The texture's size: smooth enough once stretched, 160 KB.
const W: u32 = 256;
const H: u32 = 160;

/// The accent and its strength at the centre for the theme in use (Sapphire 7 %, Daylight 5 %,
/// OLED white 3.5 % so its corners stay true black; any other dark theme 7 %, light 5 %).
pub fn window_look() -> (iced::Color, f32) {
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
    let (colour, peak) = window_look();
    let key = {
        let [r, g, b, _] = colour.into_rgba8();
        [r, g, b, (peak * 1000.0).round() as u8]
    };
    let mut slot = CACHE.lock().unwrap_or_else(|e| e.into_inner());
    match &*slot {
        Some((k, h)) if *k == key => h.clone(),
        _ => {
            let h = crate::upload::handle(W, H, pixels(colour, peak));
            *slot = Some((key, h.clone()));
            h
        }
    }
}

/// The window glow, filling its space (a layer over the stage, under the picture).
pub fn window<'a, M: 'a>() -> Element<'a, M> {
    super::fade::picture(handle())
        .width(Fill)
        .height(Fill)
        .content_fit(ContentFit::Fill)
        .filter_method(FilterMethod::Linear)
        .into()
}

#[cfg(test)]
#[path = "glow_tests.rs"]
mod tests;
