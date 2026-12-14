// SPDX-License-Identifier: GPL-3.0-or-later
#[test]
fn ac_video_6_the_readout_shows_the_speed() {
    assert_eq!(super::speed_label(1.0), "1×");
    assert_eq!(super::speed_label(1.25), "1.25×");
    assert_eq!(super::speed_label(0.5), "0.5×");
    assert_eq!(super::speed_label(4.0), "4×");
}

#[test]
fn review_ab_1_chip_matches_design_height_and_uses_measured_width() {
    let px = lucidra_kit::testing::shot::render(
        iced::widget::container(super::status_chip(
            "A–B",
            "Clear A-B loop",
            crate::video::Msg::AbLoop(crate::video::abloop::Action::ClearAb),
        ))
        .width(200)
        .height(40)
        .into(),
        200,
        40,
    );
    let bg = &px[(39 * 200) * 4..(39 * 200) * 4 + 4];
    // Find the vertical span of pixels drawn by the chip pill (different from background).
    let rows: Vec<usize> = (0..40)
        .filter(|&y| (0..200).any(|x| &px[(y * 200 + x) * 4..(y * 200 + x) * 4 + 4] != bg))
        .collect();
    let h = rows.last().copied().unwrap_or(0) + 1 - rows.first().copied().unwrap_or(0);
    // Design ab_chip is Role::CONTROL (~13 px line height) + 2*4 px padding = 24..28 px,
    // not chip::chip's 20 px fixed height.
    assert!(
        h >= 23,
        "expected design ab_chip height >= 23 px (Role::CONTROL + 4x10 pad), got {h} px"
    );
    let w = lucidra_kit::chip::ab_chip_width("A–B");
    let without = super::title_room(1200.0, false, 0.0);
    let with = super::title_room(1200.0, false, w + 4.0);
    assert!((without - with - (w + 4.0)).abs() < 0.01);
}
