// SPDX-License-Identifier: GPL-3.0-or-later
//! A soft radial glow of the theme's accent behind its content (Settings › About: the logo's halo,
//! `radial-gradient(circle, accent 18 % -> transparent)`). Neither renderer has a radial
//! gradient, so it is `RINGS` stacked discs, each with the alpha that makes the pile up to the
//! gradient's line: no image, no blur, nothing per frame but `RINGS` quads.
use iced::advanced::layout::Layout;
use iced::advanced::widget::Tree;
use iced::advanced::{Renderer as _, mouse, renderer};
use iced::{Border, Color, Element, Point, Rectangle, Size};

use super::themes::c;
use super::wrap::{Hook, wrap};

/// The discs: 24 rings of ~4 px, each step ~2 levels of 255 (finer steps would round to nothing).
pub(crate) const RINGS: usize = 24;

/// The alpha of each disc (disc `k` has radius `(k + 1) / RINGS` of the whole), so that the discs
/// piled up give a pixel in ring `i` (covered by discs `i..`) the gradient's alpha at the ring's
/// middle, `peak * (RINGS - i - 0.5) / RINGS`.
pub(crate) fn alphas(peak: f32) -> [f32; RINGS] {
    let mut out = [0.0; RINGS];
    // what is left (the product of `1 - a`) of the discs outside the ring
    let mut left = 1.0;
    for i in (0..RINGS).rev() {
        // (the gradient's line: `peak` in the middle, nothing at the rim)
        let want = peak * (RINGS as f32 - i as f32 - 0.5) / RINGS as f32;
        let keep = (1.0 - want) / left;
        out[i] = 1.0 - keep;
        left *= keep;
    }
    out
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
        let b = layout.bounds();
        let (cx, cy) = (b.x + b.width / 2.0, b.y + self.centre_y);
        let accent = c().accent;
        let alpha = alphas(self.peak);
        // the biggest disc first: each smaller one lies over it
        for k in (0..RINGS).rev() {
            let r = self.radius * (k + 1) as f32 / RINGS as f32;
            renderer.fill_quad(
                renderer::Quad {
                    bounds: Rectangle::new(Point::new(cx - r, cy - r), Size::new(2.0 * r, 2.0 * r)),
                    border: Border::default().rounded(r),
                    ..renderer::Quad::default()
                },
                Color {
                    a: accent.a * alpha[k],
                    ..accent
                },
            );
        }
        (content.as_widget()).draw(tree, renderer, theme, style, layout, cursor, viewport);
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

#[cfg(test)]
#[path = "glow_tests.rs"]
mod tests;
