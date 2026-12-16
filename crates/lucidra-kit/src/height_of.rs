// Ported from OpenCircle (https://github.com/AmerAlreyahi/OpenCircle), src/shared/kit/height_of.rs. MIT License, Copyright (c) 2026 Amer Zuher Alreyahi — see LICENSES/MIT-OpenCircle.txt. Lucidra modifications: GPL-3.0-or-later.
//! A stand-in as tall as another element would be, drawing nothing: a column beside another
//! that must start where something of the other begins (Settings' preview column under the
//! page heading's height) measures it instead of knowing a number.
use iced::advanced::layout::{self, Layout};
use iced::advanced::widget::Tree;
use iced::advanced::{Widget, mouse, renderer};
use iced::{Element, Length, Rectangle, Size};

/// A zero-width, nothing-drawn box as tall as `of` laid out `wrap` px wide.
pub fn height_of<'a, Message: 'a>(of: Element<'a, Message>, wrap: f32) -> Element<'a, Message> {
    Element::new(HeightOf { of, wrap })
}

struct HeightOf<'a, Message> {
    of: Element<'a, Message>,
    wrap: f32,
}

impl<Message> Widget<Message, iced::Theme, iced::Renderer> for HeightOf<'_, Message> {
    fn size(&self) -> Size<Length> {
        Size::new(Length::Shrink, Length::Shrink)
    }

    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(&self.of)]
    }

    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(std::slice::from_ref(&self.of));
    }

    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &iced::Renderer,
        _: &layout::Limits,
    ) -> layout::Node {
        let limits = layout::Limits::new(Size::ZERO, Size::new(self.wrap, f32::INFINITY));
        let node = self
            .of
            .as_widget_mut()
            .layout(&mut tree.children[0], renderer, &limits);
        layout::Node::new(Size::new(0.0, node.size().height))
    }

    fn draw(
        &self,
        _: &Tree,
        _: &mut iced::Renderer,
        _: &iced::Theme,
        _: &renderer::Style,
        _: Layout<'_>,
        _: mouse::Cursor,
        _: &Rectangle,
    ) {
    }
}

#[cfg(test)]
#[path = "height_of_tests.rs"]
mod tests;
