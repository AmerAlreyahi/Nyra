// SPDX-License-Identifier: GPL-3.0-or-later
//! `drag::area`: the grab in two dimensions. A press on the empty space of `content` (one nothing
//! inside took: a tile keeps its own click) followed by a move past [`SLOP`] draws a rectangle
//! (accent 1 px edge, `accent_soft` fill) from where the press was to the pointer, until the
//! button is let go anywhere. The widget only reports the points, from the area's top start
//! corner and in the reading direction (right-to-left views are mirrored here, once); what the
//! rectangle selects is the app's (`select::drag`, on the grid's maths, never on built widgets).
use iced::advanced::layout::{self, Layout};
use iced::advanced::widget::{Operation, Tree, tree};
use iced::advanced::{Clipboard, Shell, Widget, overlay, renderer};
use iced::{Border, Element, Event, Point, Rectangle, Size, Vector, mouse};

use super::themes::c;

/// How far the pointer must move before a press is a drag, not a click (logical px).
pub const SLOP: f32 = 4.0;

/// What the pointer did, as points from the area's top start corner.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Sweep {
    /// The drag began where the press was.
    Start(Point),
    /// The pointer is here now.
    Move(Point),
    /// The button was let go.
    End,
}

/// `content` with a rectangle drag on its empty space. `rect` is the rectangle to draw now
/// (`(from, to)`, from the top start corner, in the area's own coordinates: the caller keeps the
/// ends where they belong while the content scrolls); `on` turns a [`Sweep`] into a message.
pub fn area<'a, Message: 'a>(
    content: impl Into<Element<'a, Message>>,
    rect: Option<(Point, Point)>,
    on: impl Fn(Sweep) -> Message + 'a,
) -> Element<'a, Message> {
    Element::new(Area {
        content: content.into(),
        rect,
        on: Box::new(on),
    })
}

struct Area<'a, Message> {
    content: Element<'a, Message>,
    rect: Option<(Point, Point)>,
    on: Box<dyn Fn(Sweep) -> Message + 'a>,
}

/// The press, where it was and whether it has become a drag.
#[derive(Debug, Default)]
struct Grab(Option<(Point, bool)>);

type R = iced::Renderer;
type T = iced::Theme;

/// `p` (window coordinates) from `bounds`' top start corner, in the reading direction.
fn local(bounds: Rectangle, p: Point, rtl: bool) -> Point {
    let x = if rtl {
        bounds.x + bounds.width - p.x
    } else {
        p.x - bounds.x
    };
    Point::new(x, p.y - bounds.y)
}

impl<Message> Widget<Message, T, R> for Area<'_, Message> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<Grab>()
    }
    fn state(&self) -> tree::State {
        tree::State::new(Grab::default())
    }
    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(&self.content)]
    }
    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(&[&self.content]);
    }
    fn size(&self) -> Size<iced::Length> {
        self.content.as_widget().size()
    }
    fn layout(&mut self, tree: &mut Tree, renderer: &R, limits: &layout::Limits) -> layout::Node {
        (self.content.as_widget_mut()).layout(&mut tree.children[0], renderer, limits)
    }
    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut R,
        theme: &T,
        style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        use iced::advanced::Renderer as _;
        self.content.as_widget().draw(
            &tree.children[0],
            renderer,
            theme,
            style,
            layout,
            cursor,
            viewport,
        );
        let Some((a, b)) = self.rect else { return };
        let bounds = layout.bounds();
        let rtl = super::dir::rtl();
        let abs = |p: Point| {
            let x = if rtl {
                bounds.x + bounds.width - p.x
            } else {
                bounds.x + p.x
            };
            Point::new(x, bounds.y + p.y)
        };
        let (a, b) = (abs(a), abs(b));
        let r = Rectangle::new(
            Point::new(a.x.min(b.x), a.y.min(b.y)),
            Size::new((a.x - b.x).abs(), (a.y - b.y).abs()),
        );
        // (never outside the area: the part of the rectangle scrolled away is cut)
        let Some(r) = r.intersection(&bounds) else {
            return;
        };
        renderer.with_layer(bounds, |renderer| {
            renderer.fill_quad(
                renderer::Quad {
                    bounds: r,
                    border: Border {
                        color: c().accent,
                        width: 1.0,
                        radius: 2.0.into(),
                    },
                    ..renderer::Quad::default()
                },
                c().accent_soft,
            );
        });
    }
    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &R,
        operation: &mut dyn Operation,
    ) {
        (self.content.as_widget_mut()).operate(&mut tree.children[0], layout, renderer, operation);
    }
    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &R,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        viewport: &Rectangle,
    ) {
        // children first: a tile keeps its own press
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
        let bounds = layout.bounds();
        let rtl = super::dir::rtl();
        let grab = &mut tree.state.downcast_mut::<Grab>().0;
        match event {
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left))
                if !shell.is_event_captured() =>
            {
                *grab = cursor.position_over(bounds).map(|p| (p, false));
            }
            Event::Mouse(mouse::Event::CursorMoved { position }) => {
                let Some((from, moved)) = grab.as_mut() else {
                    return;
                };
                let far = position.distance(*from) >= SLOP;
                if !*moved && far {
                    *moved = true;
                    shell.publish((self.on)(Sweep::Start(local(bounds, *from, rtl))));
                }
                if *moved {
                    shell.publish((self.on)(Sweep::Move(local(bounds, *position, rtl))));
                }
            }
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) => {
                if let Some((_, true)) = grab.take() {
                    shell.publish((self.on)(Sweep::End));
                    shell.capture_event();
                }
            }
            _ => {}
        }
    }
    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &R,
    ) -> mouse::Interaction {
        (self.content.as_widget()).mouse_interaction(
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
        renderer: &R,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'b, Message, T, R>> {
        (self.content.as_widget_mut()).overlay(
            &mut tree.children[0],
            layout,
            renderer,
            viewport,
            translation,
        )
    }
}

#[cfg(test)]
#[path = "drag_area_tests.rs"]
mod tests;
