// SPDX-License-Identifier: GPL-3.0-or-later
//! The loading sign over a film that waits for its data (approved design 2026-12-23, idea A
//! "Slow drive"): a turning accent arc on a round glass surface.
use iced::widget::canvas::{Canvas, Frame, Geometry, LineCap, Path, Program, Stroke, path::Arc};
use iced::widget::container;
use iced::{Element, Point, Radians, Rectangle, mouse};

use super::scale::len;
use super::themes::c;
use super::{chrome, fade, motion};

/// The glass, the ring in it and the ring's line, px.
const SIDE: f32 = 72.0;
const RING: f32 = 32.0;
const LINE: f32 = 3.0;

/// The sign, `turn` (0..1) of the way round; `still` (reduced motion, Saver): the arc at the top.
pub fn loading_ring<'a, M: 'a>(turn: f32, still: bool) -> Element<'a, M> {
    let turn = match still || !motion::loops() {
        true => 0.0,
        false => turn,
    };
    let ring = Canvas::new(Ring(turn)).width(len(RING)).height(len(RING));
    chrome::round(container(ring).center(len(SIDE)))
}

struct Ring(f32);

impl<M> Program<M> for Ring {
    type State = ();

    fn draw(
        &self,
        _: &(),
        renderer: &iced::Renderer,
        _: &iced::Theme,
        bounds: Rectangle,
        _: mouse::Cursor,
    ) -> Vec<Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        let line = len(LINE);
        let centre = Point::new(bounds.width / 2.0, bounds.height / 2.0);
        let radius = (bounds.width - line) / 2.0;
        let stroke = |colour| {
            Stroke::default()
                .with_width(line)
                .with_color(fade::apply(colour))
        };
        frame.stroke(
            &Path::circle(centre, radius),
            stroke(c().text.scale_alpha(0.2)),
        );
        let from = std::f32::consts::TAU * (self.0 - 0.25);
        let arc = Path::new(|b| {
            b.arc(Arc {
                center: centre,
                radius,
                start_angle: Radians(from),
                end_angle: Radians(from + std::f32::consts::FRAC_PI_2),
            })
        });
        frame.stroke(&arc, stroke(c().accent).with_line_cap(LineCap::Round));
        vec![frame.into_geometry()]
    }
}
