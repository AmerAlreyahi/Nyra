// Ported from OpenCircle (https://github.com/AmerAlreyahi/OpenCircle), src/shared/kit/modal.rs. MIT License, Copyright (c) 2026 Amer Zuher Alreyahi — see LICENSES/MIT-OpenCircle.txt. Lucidra modifications: GPL-3.0-or-later.
use super::*;

/// Review (motion-rest, High): a dialog that is only fading out takes no press (not on its
/// dim, not on its card) and offers nothing to the keyboard; an open one does.
#[test]
fn a_closing_dialog_is_inert() {
    use iced::advanced::clipboard;
    use iced::{Event, Point, mouse};
    use iced_runtime::user_interface::{Cache, UserInterface};
    #[derive(Debug, Clone, PartialEq)]
    enum M {
        Close,
        Card,
    }
    let presses = |inert: bool, at: Point| {
        let mut r = crate::testing::shot::renderer();
        let card = || -> Element<'static, M> {
            iced::widget::button(iced::widget::Space::new().width(100).height(100))
                .on_press(M::Card) // mouse only: a test
                .into()
        };
        let base: Element<'static, M> = iced::widget::Space::new().width(Fill).height(Fill).into();
        let view = over_fading(
            base,
            card,
            M::Close,
            0.5,
            super::super::fade::Shift::NONE,
            inert,
        );
        let mut ui = UserInterface::build(view, Size::new(400.0, 300.0), Cache::default(), &mut r);
        let mut out = Vec::new();
        let press = Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left));
        let release = Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left));
        let cursor = mouse::Cursor::Available(at);
        for e in [
            Event::Mouse(mouse::Event::CursorMoved { position: at }),
            press,
            release,
        ] {
            let _ = ui.update(&[e], cursor, &mut r, &mut clipboard::Null, &mut out);
        }
        out
    };
    let (on_card, on_dim) = (Point::new(200.0, 150.0), Point::new(10.0, 10.0));
    assert_eq!(presses(false, on_card), vec![M::Card]);
    assert_eq!(presses(false, on_dim), vec![M::Close]);
    assert!(
        presses(true, on_card).is_empty(),
        "a closing card takes no press"
    );
    assert!(
        presses(true, on_dim).is_empty(),
        "a closing dim takes no press"
    );
}
use crate::button::{self, Kind};
use crate::testing::shot;
use iced::Size;

/// Owner 2026-11-27: a dialog's option buttons sit in the middle of the card, not at its end.
#[test]
fn dialog_buttons_are_centred_across_the_card() {
    let size = Size::new(460.0, 60.0);
    let labels = ["Don't save", "Cancel", "Save"];
    let w = button::dialog_width(&labels);
    let row: Element<'_, ()> = buttons(vec![
        button::dialog(labels[0], w, Kind::Elevated, ()),
        button::dialog(labels[1], w, Kind::Elevated, ()),
        button::dialog(labels[2], w, Kind::Accent, ()),
    ]);
    let texts = shot::texts_at(row, size);
    assert_eq!(texts.len(), 3, "{texts:?}");
    // (the labels differ in width: compare the middles of the first and last button's words)
    let mid = |i: usize| texts[i].0.x + texts[i].0.width / 2.0;
    let centre = (mid(0) + mid(2)) / 2.0;
    assert!(
        (centre - size.width / 2.0).abs() < 2.0,
        "buttons off centre: {centre} of {}",
        size.width
    );
}
