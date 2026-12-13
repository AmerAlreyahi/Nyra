// Ported from OpenCircle (https://github.com/AmerAlreyahi/OpenCircle), src/shared/kit/slide_pages.rs. MIT License, Copyright (c) 2026 Amer Zuher Alreyahi — see LICENSES/MIT-OpenCircle.txt. Lucidra modifications: GPL-3.0-or-later.
use super::*;

/// W90d.8: the first page is at the panel's edge at t = 0, the second at t = 1, both
/// halfway between (English and Arabic).
#[test]
fn the_pages_slide_by_the_time() {
    use crate::testing::shot;
    crate::text::load();
    let size = Size::new(200.0, 40.0);
    let page = |s: &'static str| -> Element<'static, ()> {
        iced::widget::text(s).width(Length::Fixed(200.0)).into()
    };
    let texts = |t: f32, rtl: bool| -> Vec<(String, f32)> {
        let view = pages(page("one"), page("two"), 200.0, t, rtl);
        (shot::texts_at(view, size).into_iter())
            .map(|(r, s)| (s, r.x))
            .collect()
    };
    let at = |v: &[(String, f32)], w: &str| v.iter().find(|(s, _)| s == w).map(|(_, x)| *x);
    for rtl in [false, true] {
        assert_eq!(at(&texts(0.0, rtl), "one"), Some(0.0), "rtl {rtl}");
        assert_eq!(at(&texts(1.0, rtl), "two"), Some(0.0), "rtl {rtl}");
        let mid = texts(0.5, rtl);
        let (one, two) = (at(&mid, "one").unwrap(), at(&mid, "two").unwrap());
        assert_eq!((one - two).abs(), 200.0, "{one} {two}");
        assert_eq!(one.abs().min(two.abs()), 100.0, "halfway: {one} {two}");
    }
}
