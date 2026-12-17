// Ported from OpenCircle (https://github.com/AmerAlreyahi/OpenCircle), src/shared/kit/popover.rs. MIT License, Copyright (c) 2026 Amer Zuher Alreyahi — see LICENSES/MIT-OpenCircle.txt. Lucidra modifications: GPL-3.0-or-later.
use super::*;
use crate::testing::shot;
use iced::widget::{opaque, pin};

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

/// A host of two chips (A, B) over a page; the list of chip `.0` is open (`Some`) or all closed.
/// `stable`: through [`layers`]; else the obvious wrong way (`base` alone when closed).
#[derive(Default)]
struct Host {
    open: Option<u8>,
    stable: bool,
}

fn host_view(h: &Host) -> Element<'_, u8> {
    use iced::widget::button;
    let page: Element<'_, u8> = container(iced::widget::row![
        button("A").width(80).height(40).on_press(1),
        button("B").width(80).height(40).on_press(2),
    ])
    .width(Fill)
    .height(Fill)
    .into();
    let Some(open) = h.open else {
        return match h.stable {
            true => layers(page, None, None, None),
            false => page,
        };
    };
    let (a, b) = (
        Anchor(Rc::new(Cell::new(Rectangle::new(
            iced::Point::ORIGIN,
            Size::new(80.0, 40.0),
        )))),
        Anchor(Rc::new(Cell::new(Rectangle::new(
            iced::Point::new(80.0, 0.0),
            Size::new(80.0, 40.0),
        )))),
    );
    let other = if open == 1 { b } else { a };
    let card: Element<'_, u8> = iced::widget::text("list").into();
    layers(
        page,
        Some(catch(9, &[other])),
        Some(
            pin(opaque(card))
                .position(iced::Point::new(10.0, 50.0))
                .into(),
        ),
        None,
    )
}

fn host_update(h: &mut Host, m: u8) {
    h.open = match (m, h.open) {
        (9, _) => None,
        (n, Some(o)) if n == o => None,
        (n, _) => Some(n),
    };
}

/// AC-FD-1, AC-FD-2, AC-FD-3: with list A open, one press and release on B (the view built again
/// between them) leaves B open when the host goes through `layers`; the obvious host that
/// returns `base` alone when closed only closes A (the bug of 2026-12-17).
#[test]
fn ac_fd_1_layers_keep_the_press_a_host_without_them_loses_it() {
    let size = Size::new(300.0, 100.0);
    let on_b = iced::Point::new(120.0, 20.0);
    for (stable, want) in [(true, Some(2)), (false, None)] {
        let mut h = Host {
            open: Some(1),
            stable,
        };
        shot::click_live(&mut h, host_view, host_update, size, on_b);
        assert_eq!(h.open, want, "stable: {stable}");
    }
}

/// AC-FD-4: opening and closing a list keeps the page's own widget state (a scroll offset) when
/// the host goes through `layers`; the wrong host resets it.
#[test]
fn ac_fd_4_the_pages_scroll_survives_opening_and_closing() {
    use iced::advanced::widget::{Id, Operation, operation::scrollable::scroll_to};
    use iced::widget::scrollable::AbsoluteOffset;
    use iced_runtime::user_interface::{Cache, UserInterface};
    struct Read(f32);
    impl Operation for Read {
        fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation)) {
            operate(self);
        }
        fn scrollable(
            &mut self,
            _: Option<&Id>,
            _: Rectangle,
            _: Rectangle,
            translation: iced::Vector,
            _: &mut dyn iced::advanced::widget::operation::Scrollable,
        ) {
            self.0 = translation.y;
        }
    }
    let size = Size::new(300.0, 100.0);
    let page = || -> Element<'static, u8> {
        iced::widget::scrollable(iced::widget::column(
            (0..40).map(|i| iced::widget::text(i).into()),
        ))
        .id("page")
        .into()
    };
    for (stable, kept) in [(true, true), (false, false)] {
        let mut renderer = shot::renderer();
        let mut cache = Cache::default();
        // closed, scrolled; then open; then closed again
        for step in 0..3 {
            let open = (step == 1).then_some(1u8);
            let view: Element<'static, u8> = match (open, stable) {
                (None, false) => page(),
                (None, true) => layers(page(), None, None, None),
                (Some(_), _) => layers(
                    page(),
                    Some(catch(9, &[])),
                    Some(
                        pin(iced::widget::text("list"))
                            .position(iced::Point::ORIGIN)
                            .into(),
                    ),
                    None,
                ),
            };
            let mut ui = UserInterface::build(view, size, cache, &mut renderer);
            if step == 0 {
                ui.operate(
                    &renderer,
                    &mut scroll_to(
                        Id::new("page"),
                        AbsoluteOffset {
                            x: Some(0.0),
                            y: Some(120.0),
                        },
                    ),
                );
            }
            if step == 2 {
                let mut read = Read(-1.0);
                ui.operate(&renderer, &mut read);
                assert_eq!(read.0 == 120.0, kept, "stable: {stable}, offset {}", read.0);
            }
            cache = ui.into_cache();
        }
    }
}
