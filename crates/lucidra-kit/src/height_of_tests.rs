// Ported from OpenCircle (https://github.com/AmerAlreyahi/OpenCircle), src/shared/kit/height_of.rs. MIT License, Copyright (c) 2026 Amer Zuher Alreyahi — see LICENSES/MIT-OpenCircle.txt. Lucidra modifications: GPL-3.0-or-later.
use super::*;
use crate::testing::shot;
use iced::widget::{column, container};

#[test]
fn the_next_element_starts_one_height_down() {
    let tall: Element<'_, ()> = container(iced::widget::Space::new().height(30)).into();
    let v: Element<'_, ()> = container(column![
        height_of(tall, 100.0),
        container(iced::widget::Space::new().height(5)).id("x")
    ])
    .into();
    let r = shot::containers(v, Size::new(300.0, 300.0), "x");
    assert_eq!(r[0].y, 30.0);
}
