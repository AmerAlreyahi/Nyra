// Ported from OpenCircle (https://github.com/AmerAlreyahi/OpenCircle), src/shared/kit/popover.rs. MIT License, Copyright (c) 2026 Amer Zuher Alreyahi — see LICENSES/MIT-OpenCircle.txt. Lucidra modifications: GPL-3.0-or-later.
use super::*;
use crate::testing::shot;

/// W90c item 1: every popover has the kit's X at its top end; X, an outside press and
/// (the host's) Esc all send the one `close`.
#[test]
fn w90c_a_popover_has_an_x_and_an_outside_press_closes_it() {
    let size = Size::new(300.0, 200.0);
    let view = || -> Element<'static, u8> {
        over(
            container(iced::widget::text(""))
                .width(Fill)
                .height(Fill)
                .into(),
            iced::widget::text("Position").into(),
            Corner::TopEnd,
            Padding::new(6.0),
            7,
        )
    };
    // the card hangs at the top end: its X is the last thing on its row
    let hits = (0..40)
        .filter(|i| {
            let at = iced::Point::new(size.width - 6.0 - 14.0 - *i as f32 * 0.5, 6.0 + 16.0);
            shot::click(view(), size, at) == vec![7]
        })
        .count();
    assert!(hits > 0, "the X is at the card's top end");
    assert_eq!(
        shot::click(view(), size, iced::Point::new(20.0, 150.0)),
        vec![7]
    );
}

/// Owner 2026-12-15: a press outside a card closes it and is taken, except on a `pass` place (a
/// sibling trigger): there it closes AND goes on, so one press switches to the other trigger.
#[test]
fn owner_2026_12_15_catch_lets_a_press_through_to_another_trigger() {
    use iced::widget::button;
    let size = Size::new(300.0, 100.0);
    // (B's place, as `track` would have written it)
    let anchor = Anchor(Rc::new(Cell::new(Rectangle::new(
        iced::Point::new(80.0, 0.0),
        Size::new(80.0, 40.0),
    ))));
    let view = |pass: &[Anchor]| -> Element<'static, u8> {
        let page = iced::widget::row![
            button("A").width(80).height(40).on_press(1),
            button("B").width(80).height(40).on_press(2),
        ];
        stack![container(page).width(Fill).height(Fill), catch(9, pass)].into()
    };
    let on_b = iced::Point::new(120.0, 20.0);
    assert_eq!(
        shot::click(view(&[]), size, on_b),
        vec![9],
        "taken: only closes"
    );
    assert_eq!(
        shot::click(view(std::slice::from_ref(&anchor)), size, on_b),
        vec![9, 2],
        "closes and presses B"
    );
    assert_eq!(
        shot::click(view(&[anchor]), size, iced::Point::new(250.0, 90.0)),
        vec![9],
        "empty space: only closes"
    );
}
