// SPDX-License-Identifier: GPL-3.0-or-later
//! `Reactive`: a wrapper that makes a media tile's picture answer the pointer. Nothing moves on
//! hover or press (owner 2026-12-15, `docs/specs/calm-hover.md`): the frame stays still, the
//! picture INSIDE it zooms to `HOVER_ZOOM` over `HOVER` (ease-out, no overshoot), a soft outline
//! appears and the play icon fades in (`.play()`). It needs no state in the app: it reads the
//! pointer itself and asks for its own frames (`Shell::request_redraw_at`, on the shared 16 ms
//! beat) only while it moves, so at rest it is free. Reduced motion: no zoom, the outline only.
//! A `Look::STILL` control needs no wrapper at all (`Look::is_still`). `Track` is its pure state,
//! tested without a window.
// ponytail: the zoomed picture is clipped to the tile's rectangle, so its rounded corners show
// 1 px of square edge while zoomed (the outline covers most of it); a rounded clip needs a mask.
use std::cell::Cell;
use std::time::Instant;

use iced::advanced::layout::{self, Layout};
use iced::advanced::widget::{Operation, Tree, tree};
use iced::advanced::{Clipboard, Shell, Widget, overlay, renderer};
use iced::{
    Border, Color, Element, Event, Length, Point, Rectangle, Size, Transformation, Vector, mouse,
    window,
};

use super::super::fade;
use super::super::motion::{self, Moving, Spring};
use super::go;
use super::pick::{self, Pick};

/// How a `Reactive` answers: the picture's zoom on hover (1 = none).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Look {
    pub zoom: f32,
}

impl Look {
    /// Never moves: hover and press show only in the control's own fill (every button, row and
    /// tile frame; owner 2026-12-13 and 2026-12-15).
    pub const STILL: Look = Look { zoom: 1.0 };
    /// A media tile's picture: zooms `HOVER_ZOOM` inside its still frame.
    pub const MEDIA: Look = Look {
        zoom: motion::HOVER_ZOOM,
    };

    /// Nothing to draw on hover: no wrapper is needed.
    pub fn is_still(&self) -> bool {
        self.zoom == 1.0
    }

    /// The picture's scale for a hover of `h` (0..1); 1 under reduced motion.
    pub fn zoom_at(&self, h: f32) -> f32 {
        match motion::reduced() {
            true => 1.0,
            false => motion::lerp(1.0, self.zoom, h),
        }
    }
}

/// The pure state of one `Reactive`: whether the pointer is over it and the hover spring.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Track {
    over: bool,
    hover: Spring,
}

impl Track {
    pub fn new(now: Instant) -> Track {
        Track {
            over: false,
            hover: Spring::at_rest(0.0, now),
        }
    }

    /// The pointer is (not) over it; `true` when that changed something (a frame is wanted).
    pub fn pointer(&mut self, over: bool, now: Instant) -> bool {
        if over == self.over {
            return false;
        }
        self.over = over;
        let hover = motion::HOVER_PACE;
        go(
            &mut self.hover,
            f32::from(u8::from(over)),
            if over { hover.open } else { hover.close },
            now,
        );
        true
    }

    /// The hover (0..1) at `now`.
    pub fn at(&self, now: Instant) -> f32 {
        self.hover.at(now)
    }
}

impl Moving for Track {
    fn moving(&self, now: Instant) -> bool {
        self.hover.moving(now)
    }
}

pub struct Reactive<'a, M> {
    content: Element<'a, M>,
    look: Look,
    /// A play icon fades in over the picture on hover (videos, albums).
    play: bool,
    /// What a press on the play icon says (an album's tile: it plays, the rest of the tile opens).
    on_play: Option<M>,
    /// The outline's corner radius.
    radius: f32,
    /// Gallery and goldens: draw at this hover instead of the pointer's.
    fixed: Option<f32>,
    /// The selection marks (`pick.rs`).
    pick: Option<Pick<M>>,
}

impl<'a, M: 'a> Reactive<'a, M> {
    pub fn new(content: impl Into<Element<'a, M>>, look: Look) -> Self {
        Reactive {
            content: content.into(),
            look,
            play: false,
            on_play: None,
            radius: 0.0,
            fixed: None,
            pick: None,
        }
    }

    /// The tile wears the selection's marks, and a press on its disc sends `pick.press`.
    pub fn pick(mut self, pick: Pick<M>) -> Self {
        self.pick = Some(pick);
        self
    }

    /// The outline's corner radius (the tile's).
    pub fn radius(mut self, radius: f32) -> Self {
        self.radius = radius;
        self
    }

    /// A play icon fades in over the picture on hover.
    pub fn play(mut self) -> Self {
        self.play = true;
        self
    }

    /// A press on the play icon sends `msg` instead of reaching the picture (also shows the icon).
    pub fn on_play(mut self, msg: M) -> Self {
        self.play = true;
        self.on_play = Some(msg);
        self
    }

    /// `posed`, when there is a hover to pose.
    pub fn posed_if(mut self, hover: Option<f32>) -> Self {
        self.fixed = hover.or(self.fixed);
        self
    }

    /// Draws at this hover (0..1) whatever the pointer does.
    pub fn posed(mut self, hover: f32) -> Self {
        self.fixed = Some(hover);
        self
    }
}

impl<'a, M: Clone + 'a> From<Reactive<'a, M>> for Element<'a, M> {
    fn from(r: Reactive<'a, M>) -> Self {
        Element::new(r)
    }
}

struct State {
    track: Track,
    /// The time of the last frame drawn (what `draw` reads: it has no clock of its own).
    now: Cell<Instant>,
}

impl<M: Clone> Widget<M, iced::Theme, iced::Renderer> for Reactive<'_, M> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State>()
    }
    fn state(&self) -> tree::State {
        let now = Instant::now();
        tree::State::new(State {
            track: Track::new(now),
            now: Cell::new(now),
        })
    }
    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(&self.content)]
    }
    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(std::slice::from_ref(&self.content));
    }
    fn size(&self) -> Size<Length> {
        self.content.as_widget().size()
    }
    fn size_hint(&self) -> Size<Length> {
        self.content.as_widget().size_hint()
    }
    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &iced::Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        self.content
            .as_widget_mut()
            .layout(&mut tree.children[0], renderer, limits)
    }
    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &iced::Renderer,
        operation: &mut dyn Operation,
    ) {
        self.content
            .as_widget_mut()
            .operate(&mut tree.children[0], layout, renderer, operation);
    }
    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &iced::Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, M>,
        viewport: &Rectangle,
    ) {
        // (a press on the play icon is the icon's: the picture under it never sees it)
        if let (Some(msg), Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left))) =
            (&self.on_play, event)
            && cursor.is_over(play_disc(layout.bounds()))
        {
            shell.publish(msg.clone());
            shell.capture_event();
            return;
        }
        // (the selection's disc, while it shows: under the pointer, or in the mode)
        if let (Some(p), Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left))) =
            (&self.pick, event)
            && p.ring
            && cursor.is_over(pick::disc(layout.bounds(), super::super::dir::rtl()))
        {
            shell.publish(p.press.clone());
            shell.capture_event();
            return;
        }
        self.content.as_widget_mut().update(
            &mut tree.children[0],
            event,
            layout,
            cursor,
            renderer,
            clipboard,
            shell,
            viewport,
        );
        if self.fixed.is_some() {
            return;
        }
        let st = tree.state.downcast_mut::<State>();
        match event {
            Event::Window(window::Event::RedrawRequested(now)) => {
                st.now.set(*now);
                if st.track.moving(*now) {
                    shell.request_redraw_at(*now + motion::FRAME);
                }
            }
            Event::Mouse(_) => {
                let over = cursor.is_over(layout.bounds());
                if st.track.pointer(over, Instant::now()) {
                    shell.request_redraw();
                }
            }
            _ => {}
        }
    }
    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut iced::Renderer,
        theme: &iced::Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        fade::note_renderer(renderer);
        let st = tree.state.downcast_ref::<State>();
        // (the CPU renderer has no frame to spare: no zoom and no outline there, the tile as at rest)
        let h = match (self.fixed, fade::cpu()) {
            (Some(fixed), _) => fixed,
            (None, true) => 0.0,
            (None, false) => st.track.at(st.now.get()),
        };
        let zoom = self.look.zoom_at(h);
        let draw = |r: &mut iced::Renderer| {
            self.content.as_widget().draw(
                &tree.children[0],
                r,
                theme,
                style,
                layout,
                cursor,
                viewport,
            );
        };
        use iced::advanced::Renderer as _;
        let bounds = layout.bounds();
        if zoom == 1.0 {
            draw(renderer);
        } else if let Some(clip) = bounds.intersection(viewport) {
            // (the picture grows inside its frame: a layer of the frame's own bounds clips it)
            let c: Point = bounds.center();
            renderer.with_layer(clip, |r| {
                r.with_transformation(
                    Transformation::translate(c.x, c.y)
                        * Transformation::scale(zoom)
                        * Transformation::translate(-c.x, -c.y),
                    draw,
                )
            });
        }
        let h = h.clamp(0.0, 1.0);
        if h > 0.0 {
            outline(renderer, bounds, self.radius, h);
            if self.play {
                play_icon(renderer, bounds, h);
            }
        }
        if let Some(p) = &self.pick {
            // (the CPU renderer has no hover fade: the ring is there while the pointer is)
            let ring = match (fade::cpu(), self.fixed) {
                (true, None) => f32::from(u8::from(cursor.is_over(bounds))),
                _ => h,
            };
            // (a layer of its own: iced draws a layer's quads before its images, so the marks
            // would land under the picture)
            if let Some(clip) = bounds.intersection(viewport) {
                renderer.with_layer(clip, |r| {
                    pick::draw(r, bounds, self.radius, super::super::dir::rtl(), p, ring)
                });
            }
        }
    }
    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &iced::Renderer,
    ) -> mouse::Interaction {
        self.content.as_widget().mouse_interaction(
            &tree.children[0],
            layout,
            cursor,
            viewport,
            renderer,
        )
    }
    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout<'b>,
        renderer: &iced::Renderer,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'b, M, iced::Theme, iced::Renderer>> {
        self.content.as_widget_mut().overlay(
            &mut tree.children[0],
            layout,
            renderer,
            viewport,
            translation,
        )
    }
}

/// The soft outline of a hovered tile: the theme's accent at a third of its strength, `h` in.
fn outline(renderer: &mut iced::Renderer, bounds: Rectangle, radius: f32, h: f32) {
    use iced::advanced::Renderer as _;
    let accent = super::super::themes::c().accent;
    renderer.fill_quad(
        renderer::Quad {
            bounds,
            border: Border {
                color: accent.scale_alpha(OUTLINE_ALPHA * h),
                width: OUTLINE_W,
                radius: radius.into(),
            },
            ..renderer::Quad::default()
        },
        Color::TRANSPARENT,
    );
}

/// How strong and how wide the hover outline is.
const OUTLINE_ALPHA: f32 = 0.55;
const OUTLINE_W: f32 = 2.0;
/// The play icon over a hovered picture: its glyph size and the glass disc behind it.
const PLAY_PX: f32 = 22.0;
const PLAY_DISC: f32 = 44.0;

/// The glass disc behind the play icon, centred in a tile.
fn play_disc(bounds: Rectangle) -> Rectangle {
    let c = bounds.center();
    Rectangle::new(
        Point::new(c.x - PLAY_DISC / 2.0, c.y - PLAY_DISC / 2.0),
        Size::new(PLAY_DISC, PLAY_DISC),
    )
}

/// The play icon (white on the glass disc) fading in with the hover `h`.
fn play_icon(renderer: &mut iced::Renderer, bounds: Rectangle, h: f32) {
    use iced::advanced::Renderer as _;
    use iced::advanced::text::Renderer as _;
    let c = bounds.center();
    let disc = play_disc(bounds);
    renderer.fill_quad(
        renderer::Quad {
            bounds: disc,
            border: Border::default().rounded(PLAY_DISC / 2.0),
            ..renderer::Quad::default()
        },
        super::super::themes::glass().scale_alpha(h),
    );
    renderer.fill_text(
        iced::advanced::Text {
            content: super::super::icon::Icon::Play.glyph().to_string(),
            bounds: disc.size(),
            size: PLAY_PX.into(),
            line_height: iced::widget::text::LineHeight::default(),
            font: super::super::icon::FONT,
            align_x: iced::widget::text::Alignment::Center,
            align_y: iced::alignment::Vertical::Center,
            shaping: iced::widget::text::Shaping::Basic,
            wrapping: iced::widget::text::Wrapping::None,
        },
        c,
        super::super::tokens::media::ON_GLASS.scale_alpha(h),
        disc,
    );
}

#[cfg(test)]
#[path = "reactive_tests.rs"]
mod tests;
