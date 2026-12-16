// SPDX-License-Identifier: GPL-3.0-or-later
//! Two parts side by side (`start` fills, `end` keeps its own width, both centred across), or,
//! when `start` would get less than `floor` px, `end` under `start` at the start side. A setting
//! row's text and control: in a narrow window the text keeps its room instead of collapsing.
use iced::advanced::layout::{self, Layout};
use iced::advanced::widget::{Operation, Tree};
use iced::advanced::{Clipboard, Shell, Widget, overlay, renderer};
use iced::{Element, Event, Length, Rectangle, Size, Vector, mouse};

type R = iced::Renderer;
type T = iced::Theme;

/// `start` then `end`, `gap` px apart (across or down); stacked under `floor` px of `start`.
pub fn side_or_under<'a, Message: 'a>(
    start: impl Into<Element<'a, Message>>,
    end: impl Into<Element<'a, Message>>,
    gap: f32,
    floor: f32,
) -> Element<'a, Message> {
    Element::new(SideOrUnder {
        parts: [start.into(), end.into()],
        gap,
        floor,
    })
}

struct SideOrUnder<'a, Message> {
    parts: [Element<'a, Message>; 2],
    gap: f32,
    floor: f32,
}

impl<Message> Widget<Message, T, R> for SideOrUnder<'_, Message> {
    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Shrink)
    }

    fn children(&self) -> Vec<Tree> {
        self.parts.iter().map(Tree::new).collect()
    }

    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(&self.parts);
    }

    fn layout(&mut self, tree: &mut Tree, renderer: &R, limits: &layout::Limits) -> layout::Node {
        let w = limits.max().width;
        let room = |w: f32| layout::Limits::new(Size::ZERO, Size::new(w, f32::INFINITY));
        let [start, end] = &mut self.parts;
        let [ts, te] = &mut tree.children[..] else {
            unreachable!("two parts, two trees")
        };
        let e = end.as_widget_mut().layout(te, renderer, &room(w));
        let ew = e.size().width;
        let side = w - ew - self.gap >= self.floor;
        let sw = if side { w - ew - self.gap } else { w };
        let s = start.as_widget_mut().layout(ts, renderer, &room(sw));
        let (sh, eh) = (s.size().height, e.size().height);
        let rtl = crate::dir::rtl();
        // (x of a part `pw` wide at the start side, or at the end side)
        let at_start = |pw: f32| if rtl { w - pw } else { 0.0 };
        let at_end = |pw: f32| if rtl { 0.0 } else { w - pw };
        let (h, s, e) = if side {
            let h = sh.max(eh);
            let s = s.move_to((at_start(sw), (h - sh) / 2.0));
            (h, s, e.move_to((at_end(ew), (h - eh) / 2.0)))
        } else {
            let s = s.move_to((0.0, 0.0));
            (
                sh + self.gap + eh,
                s,
                e.move_to((at_start(ew), sh + self.gap)),
            )
        };
        layout::Node::with_children(Size::new(w, h), vec![s, e])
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
        for ((part, tree), layout) in self.parts.iter().zip(&tree.children).zip(layout.children()) {
            (part.as_widget()).draw(tree, renderer, theme, style, layout, cursor, viewport);
        }
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &R,
        operation: &mut dyn Operation,
    ) {
        operation.container(None, layout.bounds());
        operation.traverse(&mut |operation| {
            for ((part, tree), layout) in (self.parts.iter_mut())
                .zip(&mut tree.children)
                .zip(layout.children())
            {
                (part.as_widget_mut()).operate(tree, layout, renderer, operation);
            }
        });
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
        for ((part, tree), layout) in (self.parts.iter_mut())
            .zip(&mut tree.children)
            .zip(layout.children())
        {
            (part.as_widget_mut()).update(
                tree, event, layout, cursor, renderer, clipboard, shell, viewport,
            );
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
        (self.parts.iter().zip(&tree.children).zip(layout.children()))
            .map(|((part, tree), layout)| {
                (part.as_widget()).mouse_interaction(tree, layout, cursor, viewport, renderer)
            })
            .max()
            .unwrap_or_default()
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout<'b>,
        renderer: &R,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'b, Message, T, R>> {
        overlay::from_children(
            &mut self.parts,
            tree,
            layout,
            renderer,
            viewport,
            translation,
        )
    }
}

#[cfg(test)]
#[path = "side_or_under_tests.rs"]
mod tests;
