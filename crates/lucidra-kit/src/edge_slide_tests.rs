// Ported from OpenCircle (https://github.com/AmerAlreyahi/OpenCircle), src/shared/kit/edge_slide.rs. MIT License, Copyright (c) 2026 Amer Zuher Alreyahi — see LICENSES/MIT-OpenCircle.txt. Lucidra modifications: GPL-3.0-or-later.
use super::*;
use iced::Size;

/// The panel's text is at its place at t = 1, a whole width out at t = 0, and halfway
/// at 0.5, from either edge.
#[test]
fn the_panel_comes_in_from_its_edge_by_the_time() {
    use crate::testing::shot;
    crate::text::load();
    let size = Size::new(200.0, 40.0);
    let x_at = |t: f32, right: bool| -> f32 {
        let word: Element<'static, ()> = iced::widget::text("steps").width(200.0).into();
        let texts = shot::texts_at(slide_in(word, 200.0, t, right), size);
        texts.into_iter().find(|(_, s)| s == "steps").unwrap().0.x
    };
    for right in [true, false] {
        assert_eq!(x_at(1.0, right), 0.0, "in place, right {right}");
        let sign = if right { 1.0 } else { -1.0 };
        assert_eq!(x_at(0.0, right), sign * 200.0, "out, right {right}");
        assert_eq!(x_at(0.5, right), sign * 100.0, "halfway, right {right}");
    }
}
