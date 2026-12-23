// SPDX-License-Identifier: GPL-3.0-or-later
//! The one grab-and-drag: press a thumb, move, release anywhere. `step` is the whole logic, used
//! by both scroll bars (`scroll.rs`); `vertical` wraps any content with it (the Timeline year
//! rail), so a drag has no third copy.
use iced::advanced::layout::{self, Layout};
use iced::advanced::widget::{Operation, Tree, tree};
use iced::advanced::{Clipboard, Shell, Widget, overlay, renderer};
use iced::{Element, Event, Point, Rectangle, Size, Vector, mouse};

pub use super::drag_area::{SLOP, Sweep, area};

/// The pointer over something that can be dragged. Windows has no open hand: winit shows its
/// four-way "move" arrow, which reads as a plus (owner 2026-12-23), so it is the hand there.
pub fn grab() -> mouse::Interaction {
    match cfg!(windows) {
        true => mouse::Interaction::Pointer,
        false => mouse::Interaction::Grab,
    }
}

/// The pointer while dragging ([`grab`]'s rule).
pub fn grabbing() -> mouse::Interaction {
    match cfg!(windows) {
        true => mouse::Interaction::Pointer,
        false => mouse::Interaction::Grabbing,
    }
}

/// What one event did to a drag; the `f32` is the thumb's wanted top, in window coordinates.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Step {
    Start(f32),
    Move(f32),
    End,
}

/// Feeds one event to a drag whose grab (the press's distance from the thumb's top) is `grab`.
/// `press` is the cursor when it is over the draggable lane (`None`: a press starts nothing);
/// a press on `thumb` holds it there, one beside it centres a thumb `len` tall there. Moves and
/// the release count anywhere, outside the lane and the window included.
pub fn step(
    grab: &mut Option<f32>,
    event: &Event,
    press: Option<Point>,
    thumb: Option<Rectangle>,
    len: f32,
) -> Option<Step> {
    match event {
        Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
            let at = press?;
            let held = thumb
                .filter(|t| t.contains(at))
                .map_or(len / 2.0, |t| at.y - t.y);
            *grab = Some(held);
            Some(Step::Start(at.y - held))
        }
        Event::Mouse(mouse::Event::CursorMoved { position }) => {
            grab.map(|held| Step::Move(position.y - held))
        }
        Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) => {
            grab.take().map(|_| Step::End)
        }
        _ => None,
    }
}

/// `content` made draggable: a press on it (that nothing inside takes, so a year label keeps its
/// own click) grabs the thumb at `thumb` (`(top, height)` from the content's top); while held,
/// every move sends `on(top)`, the thumb's wanted top from the content's top, and the release
/// anywhere lets go. Grab cursor over the thumb, grabbing while held.
pub fn vertical<'a, Message: 'a>(
    content: impl Into<Element<'a, Message>>,
    thumb: (f32, f32),
    on: impl Fn(f32) -> Message + 'a,
) -> Element<'a, Message> {
    Element::new(Vertical {
        content: content.into(),
        thumb,
        on: Box::new(on),
    })
}

struct Vertical<'a, Message> {
    content: Element<'a, Message>,
    thumb: (f32, f32),
    on: Box<dyn Fn(f32) -> Message + 'a>,
}

type R = iced::Renderer;
type T = iced::Theme;

impl<Message> Vertical<'_, Message> {
    fn thumb_in(&self, area: Rectangle) -> Rectangle {
        Rectangle {
            y: area.y + self.thumb.0,
            height: self.thumb.1,
            ..area
        }
    }
}

impl<Message> Widget<Message, T, R> for Vertical<'_, Message> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<Option<f32>>()
    }
    fn state(&self) -> tree::State {
        tree::State::new(None::<f32>)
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
        self.content
            .as_widget_mut()
            .layout(&mut tree.children[0], renderer, limits)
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
        self.content.as_widget().draw(
            &tree.children[0],
            renderer,
            theme,
            style,
            layout,
            cursor,
            viewport,
        );
    }
    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &R,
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
        renderer: &R,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        viewport: &Rectangle,
    ) {
        // children first: a year's own press keeps its jump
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
        if shell.is_event_captured() {
            return;
        }
        let area = layout.bounds();
        let grab = tree.state.downcast_mut::<Option<f32>>();
        let thumb = self.thumb_in(area);
        let press = cursor.position_over(area);
        match step(grab, event, press, Some(thumb), thumb.height) {
            Some(Step::Start(top) | Step::Move(top)) => {
                shell.publish((self.on)(top - area.y));
                shell.capture_event();
            }
            Some(Step::End) => shell.capture_event(),
            None => {}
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
        if tree.state.downcast_ref::<Option<f32>>().is_some() {
            return grabbing();
        }
        if cursor.is_over(self.thumb_in(layout.bounds())) {
            return grab();
        }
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
        renderer: &R,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'b, Message, T, R>> {
        self.content.as_widget_mut().overlay(
            &mut tree.children[0],
            layout,
            renderer,
            viewport,
            translation,
        )
    }
}

#[cfg(test)]
#[path = "drag_tests.rs"]
mod tests;
