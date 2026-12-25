// SPDX-License-Identifier: GPL-3.0-or-later
use iced::widget::container;
use lucidra_kit::{scale, segmented, testing::shot};

use crate::app::Message;

/// How tall `el` is drawn (its rows that differ from the ground).
fn tall(el: iced::Element<'_, Message>) -> usize {
    const W: usize = 260;
    const H: usize = 60;
    let el = container(el).width(W as f32).height(H as f32);
    let px = shot::render(el.into(), W as u32, H as u32);
    let ground = &px[px.len() - 4..];
    // (an outline's soft edge spills a hair past its box)
    let ink = |p: &[u8]| p.iter().zip(ground).any(|(a, b)| a.abs_diff(*b) > 4);
    let rows = px.chunks(4 * W).filter(|row| row.chunks(4).any(ink));
    rows.count()
}

/// AC-PF-14: the Open button is as tall as the switch beside it, at every text size (it stood out: 36 beside 33).
#[test]
fn ac_pf_14_the_open_button_is_as_tall_as_the_switch() {
    let s = crate::i18n::s();
    for size in [100, 125, 150] {
        let button = scale::scoped(size, || tall(super::open_button(s)));
        let switch = scale::scoped(size, || {
            let two = [(0, "Covers"), (1, "Songs")];
            tall(segmented::inline(&two, 0, 0, 1.0, |_| Message::OpenMenu))
        });
        assert_eq!(button, switch, "at {size} %");
    }
}
