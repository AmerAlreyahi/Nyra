// SPDX-License-Identifier: GPL-3.0-or-later
use super::*;
use crate::testing::shot;
use crate::themes::{self, DAYLIGHT, SAPPHIRE};

fn at(px: &[u8], w: usize, x: usize, y: usize) -> [u8; 3] {
    let i = (y * w + x) * 4;
    [px[i], px[i + 1], px[i + 2]]
}

/// AC-UXF-9 (owner 2026-12-13): the toolbar is ONE capsule: one face under every button and
/// between the groups (no raised capsule per group, no darker tray round them), and a group
/// with no button draws neither itself nor a divider.
#[test]
fn ac_uxf_9_the_toolbar_is_one_pill_of_one_face() {
    for t in [&DAYLIGHT, &SAPPHIRE] {
        themes::set(t);
        let (w, h) = (200usize, 44usize);
        let space =
            |n: f32| -> Element<'_, ()> { iced::widget::Space::new().width(n).height(34).into() };
        let v: Element<'_, ()> = bar(vec![vec![space(60.0)], vec![], vec![space(60.0)]]);
        let px = shot::render(v, w as u32, h as u32);
        // (the pill is 44 tall: its padding, a button's middle and the gap between groups)
        let pad = at(&px, w, 12, 22);
        assert_eq!(at(&px, w, 40, 22), pad, "{}: under a group", t.id);
        assert_eq!(at(&px, w, 12 + 60 + 4, 40), pad, "{}: between groups", t.id);
        // two groups, ONE divider: one line of another colour inside the pill's padding
        let end = 120; // (the pill's right end is further out)
        let marks: Vec<usize> = (14..end).filter(|&x| at(&px, w, x, 22) != pad).collect();
        // (the line is anti-aliased: a cluster of a few columns, not two)
        assert!(
            !marks.is_empty() && marks[marks.len() - 1] - marks[0] < 3,
            "{}: one divider ({marks:?})",
            t.id
        );
    }
    themes::set(&SAPPHIRE);
}
