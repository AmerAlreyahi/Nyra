// SPDX-License-Identifier: GPL-3.0-or-later
use super::*;
use crate::testing::shot;
use crate::themes::{self, DAYLIGHT, SAPPHIRE};

/// AC-UXF-10: a menu has no outer rim in a light and a dark theme (its outermost pixel row
/// is the face, as the row just inside it).
#[test]
fn ac_uxf_10_a_menu_has_no_outer_rim() {
    for t in [&DAYLIGHT, &SAPPHIRE] {
        themes::set(t);
        let (w, h) = (120usize, 80usize);
        let v: Element<'_, ()> = menu(
            w as f32,
            vec![iced::widget::Space::new().width(10).height(60).into()],
        );
        let px = shot::render(v, w as u32, h as u32);
        let at = |x: usize, y: usize| px[(y * w + x) * 4..(y * w + x) * 4 + 3].to_vec();
        assert_eq!(at(w / 2, 0), at(w / 2, 3), "{}: top rim", t.id);
        assert_eq!(at(0, 30), at(3, 30), "{}: side rim", t.id);
    }
    themes::set(&SAPPHIRE);
}
