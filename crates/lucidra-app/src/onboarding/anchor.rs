// SPDX-License-Identifier: GPL-3.0-or-later
//! The anchor registry (AC-ONBOARD-9c, guard 3): every tour target carries one widget id from
//! [`Anchor::id`]. A view sets it with [`anchor`] (or already has it: the search field, the
//! sidebar rows); [`find`] reads where each one is drawn, once per mark and per window resize —
//! nothing runs while the tour waits.
use iced::advanced::widget::{self, Id, Operation, operation};
use iced::widget::container;
use iced::{Element, Rectangle, Task};

use super::tour::Anchor;

/// `el` marked as the tour's `target` (no change to its layout).
pub fn anchor<'a, M: 'a>(target: Anchor, el: impl Into<Element<'a, M>>) -> Element<'a, M> {
    container(el).id(Id::new(target.id())).into()
}

/// What an operation over a window found.
#[derive(Default)]
pub struct Collect {
    pub found: Vec<(Anchor, Rectangle)>,
}

impl Collect {
    fn note(&mut self, id: Option<&Id>, bounds: Rectangle) {
        let Some(id) = id else { return };
        let hit = Anchor::ALL.into_iter().find(|a| *id == Id::new(a.id()));
        if let Some(a) = hit
            && !self.found.iter().any(|(x, _)| *x == a)
        {
            self.found.push((a, bounds));
        }
    }
}

impl<T> Operation<T> for Collect {
    fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation<T>)) {
        operate(self);
    }

    fn container(&mut self, id: Option<&Id>, bounds: Rectangle) {
        self.note(id, bounds);
    }

    fn focusable(&mut self, id: Option<&Id>, bounds: Rectangle, _: &mut dyn operation::Focusable) {
        self.note(id, bounds);
    }

    fn text_input(&mut self, id: Option<&Id>, bounds: Rectangle, _: &mut dyn operation::TextInput) {
        self.note(id, bounds);
    }
}

/// [`Collect`] handing back what it found (a `Task` wants the operation's result).
struct Report(Collect);

impl Operation<Vec<(Anchor, Rectangle)>> for Report {
    fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation<Vec<(Anchor, Rectangle)>>)) {
        operate(self);
    }

    fn container(&mut self, id: Option<&Id>, bounds: Rectangle) {
        Operation::<()>::container(&mut self.0, id, bounds);
    }

    fn focusable(&mut self, id: Option<&Id>, bounds: Rectangle, s: &mut dyn operation::Focusable) {
        Operation::<()>::focusable(&mut self.0, id, bounds, s);
    }

    fn text_input(&mut self, id: Option<&Id>, bounds: Rectangle, s: &mut dyn operation::TextInput) {
        Operation::<()>::text_input(&mut self.0, id, bounds, s);
    }

    fn finish(&self) -> operation::Outcome<Vec<(Anchor, Rectangle)>> {
        operation::Outcome::Some(self.0.found.clone())
    }
}

/// Where the container with one id is.
struct One(Id, Option<Rectangle>);

impl Operation<Option<Rectangle>> for One {
    fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation<Option<Rectangle>>)) {
        operate(self);
    }

    fn container(&mut self, id: Option<&Id>, bounds: Rectangle) {
        if id == Some(&self.0) {
            self.1.get_or_insert(bounds);
        }
    }

    fn finish(&self) -> operation::Outcome<Option<Rectangle>> {
        operation::Outcome::Some(self.1)
    }
}

/// Where the container `id` is now (window px), if it is on screen.
pub fn find_one(id: &'static str) -> Task<Option<Rectangle>> {
    widget::operate(One(Id::new(id), None))
}

/// Where every anchor on screen is now (window px).
pub fn find<M: Send + 'static>(
    to: impl Fn(Vec<(Anchor, Rectangle)>) -> M + Send + 'static,
) -> Task<M> {
    widget::operate(Report(Collect::default())).map(to)
}
