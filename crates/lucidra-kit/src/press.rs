// SPDX-License-Identifier: GPL-3.0-or-later
//! `pressed`: tells the app that a field was clicked, before the field takes the click (a text
//! field captures its own presses, so a `mouse_area` round it never hears them).
use iced::advanced::layout::Layout;
use iced::advanced::widget::Tree;
use iced::advanced::{Clipboard, Shell};
use iced::{Element, Event, Rectangle, mouse};

use super::wrap::{Hook, wrap};

/// `content`, publishing `message` when the left button is pressed over it; the content still
/// gets the press.
pub fn pressed<'a, Message: Clone + 'a>(
    content: impl Into<Element<'a, Message>>,
    message: Message,
) -> Element<'a, Message> {
    wrap(content, Pressed(message))
}

struct Pressed<M>(M);

impl<M: Clone> Hook<M> for Pressed<M> {
    fn update(
        &mut self,
        content: &mut Element<'_, M>,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &iced::Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, M>,
        viewport: &Rectangle,
    ) {
        if matches!(
            event,
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left))
        ) && cursor.is_over(layout.bounds())
        {
            shell.publish(self.0.clone());
        }
        content.as_widget_mut().update(
            tree, event, layout, cursor, renderer, clipboard, shell, viewport,
        );
    }
}
