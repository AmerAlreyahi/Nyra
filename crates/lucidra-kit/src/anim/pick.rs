// SPDX-License-Identifier: GPL-3.0-or-later
//! The selection marks of a media tile (`design/canvas/LibrarySelection.dc.html`, lines 46-47;
//! `docs/specs/selection.md` AC-SEL-1, AC-SEL-7): the 3 px accent outline of a selected tile, its
//! accent check (22 px, 8 px in from the start corner), and the empty ring every tile wears while
//! a selection is open. Outside the mode the ring shows only under the pointer (the hover check).
//! `Reactive` draws them (`Reactive::pick`), so the outline, ring and check are built once, here,
//! for every grid, and a press on the disc is the tile's own toggle (it never opens the tile).
use iced::advanced::renderer;
use iced::{Border, Color, Point, Rectangle, Size};

use super::super::icon::Icon;
use super::super::themes::{c, on};
use super::super::tokens::media as m;

/// The check's disc and its distance from the tile's start corner, top edge.
pub const DISC: f32 = 22.0;
pub const INSET: f32 = 8.0;
/// The empty ring (the board's 18 px circle, 2 px edge), centred in the disc's place.
const RING: f32 = 18.0;
const RING_EDGE: f32 = 2.0;
/// The selected tile's outline.
const OUTLINE: f32 = 3.0;
/// The glyph inside the check.
const TICK: f32 = 13.0;

/// What a tile shows of the selection and what its disc says when pressed.
#[derive(Debug, Clone)]
pub struct Pick<M> {
    /// A selection is open: every tile wears its ring.
    pub selecting: bool,
    /// This tile is selected.
    pub selected: bool,
    /// The level has badges (false: Tiny: the outline only, no ring and no check).
    pub ring: bool,
    /// What a press on the disc sends.
    pub press: M,
}

/// The disc's place in a tile `bounds` (at the top end in a right-to-left view).
pub fn disc(bounds: Rectangle, rtl: bool) -> Rectangle {
    let x = match rtl {
        true => bounds.x + bounds.width - INSET - DISC,
        false => bounds.x + INSET,
    };
    Rectangle::new(Point::new(x, bounds.y + INSET), Size::new(DISC, DISC))
}

/// Draws the outline, the ring or the check of a tile; `hover` (0..1) is how much of the hover
/// ring shows when no selection is open.
pub fn draw(
    renderer: &mut iced::Renderer,
    bounds: Rectangle,
    radius: f32,
    rtl: bool,
    p: &Pick<impl Clone>,
    hover: f32,
) {
    use iced::advanced::Renderer as _;
    use iced::advanced::text::Renderer as _;
    let accent = c().accent;
    if p.selected {
        renderer.fill_quad(
            renderer::Quad {
                bounds,
                border: Border {
                    color: accent,
                    width: OUTLINE,
                    radius: radius.into(),
                },
                ..renderer::Quad::default()
            },
            Color::TRANSPARENT,
        );
    }
    if !p.ring {
        return;
    }
    let d = disc(bounds, rtl);
    if p.selected {
        renderer.fill_quad(
            renderer::Quad {
                bounds: d,
                border: Border::default().rounded(DISC / 2.0),
                ..renderer::Quad::default()
            },
            accent,
        );
        renderer.fill_text(
            iced::advanced::Text {
                content: Icon::Check.glyph().to_string(),
                bounds: d.size(),
                size: TICK.into(),
                line_height: iced::widget::text::LineHeight::default(),
                font: super::super::icon::FONT,
                align_x: iced::widget::text::Alignment::Center,
                align_y: iced::alignment::Vertical::Center,
                shaping: iced::widget::text::Shaping::Basic,
                wrapping: iced::widget::text::Wrapping::None,
            },
            d.center(),
            on(accent),
            d,
        );
        return;
    }
    let alpha = if p.selecting {
        1.0
    } else {
        hover.clamp(0.0, 1.0)
    };
    if alpha > 0.0 {
        let c0 = d.center();
        renderer.fill_quad(
            renderer::Quad {
                bounds: Rectangle::new(
                    Point::new(c0.x - RING / 2.0, c0.y - RING / 2.0),
                    Size::new(RING, RING),
                ),
                border: Border {
                    color: m::ON_GLASS.scale_alpha(0.9 * alpha),
                    width: RING_EDGE,
                    radius: (RING / 2.0).into(),
                },
                ..renderer::Quad::default()
            },
            m::PICK_RING_FILL.scale_alpha(alpha),
        );
    }
}
