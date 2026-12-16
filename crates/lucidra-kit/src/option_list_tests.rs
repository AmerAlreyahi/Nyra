// Ported from OpenCircle (https://github.com/AmerAlreyahi/OpenCircle), src/shared/kit/option_list.rs. MIT License, Copyright (c) 2026 Amer Zuher Alreyahi — see LICENSES/MIT-OpenCircle.txt. Lucidra modifications: GPL-3.0-or-later.
use super::*;
use crate::testing::shot;
use iced::advanced::widget::{Id, Operation};
use iced::{Rectangle, Size};

/// Every text's bounds in a row, laid out in `size`.
fn texts(view: Element<'_, ()>, size: Size) -> Vec<(String, Rectangle)> {
    struct Collect(Vec<(String, Rectangle)>);
    impl Operation for Collect {
        fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation)) {
            operate(self);
        }
        fn text(&mut self, _: Option<&Id>, bounds: Rectangle, text: &str) {
            self.0.push((text.to_string(), bounds));
        }
    }
    let mut renderer = shot::renderer();
    let mut ui = iced_runtime::user_interface::UserInterface::build(
        view,
        size,
        iced_runtime::user_interface::Cache::default(),
        &mut renderer,
    );
    let mut c = Collect(Vec::new());
    ui.operate(&renderer, &mut c);
    c.0
}

/// A 60-character id and its tag in the narrowest list: the id is one
/// line, cut in the middle with its end kept, and stops before the tag;
/// the row keeps its height (the Settings list once wrapped long ids onto
/// the next row and its tag).
#[test]
fn a_long_id_stays_on_one_line_clear_of_its_tag() {
    let id = "nvidia/nemotron-3-ultra-550b-a55b-instruct-extra-long-id:free";
    assert!(id.len() >= 60);
    let width = size::CONTROL_COLUMN - 2.0 * 4.0 - 6.0 - 2.0;
    let row = option(
        id.to_string(),
        Some("Free at OpenRouter".to_string()),
        false,
        (width, 30.0),
        (),
    );
    let got = texts(row, Size::new(width, 60.0));
    let (label, at) = got.iter().find(|(t, _)| t.contains('…')).expect("cut");
    let (_, tag) = got.iter().find(|(t, _)| t == "Free at OpenRouter").unwrap();
    assert!(label.ends_with(":free"), "{label}");
    assert!(at.height < 2.0 * Role::CONTROL.size, "one line: {at:?}");
    assert!(at.x + at.width <= tag.x, "{at:?} runs into {tag:?}");
    assert!(at.y + at.height <= 30.0, "{at:?} leaves the row");
}
