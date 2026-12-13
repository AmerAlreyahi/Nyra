// SPDX-License-Identifier: GPL-3.0-or-later
//! Owner, 2026-12-13: the sidebar's rows must not jump on hover ("no jumping, make it normal").
//! A hovered or pressed sidebar control keeps its place and size; only its fill changes.
use lucidra_kit::anim::Look;

#[test]
fn the_still_look_never_moves_or_scales() {
    for (h, p) in [(0.0, 0.0), (1.0, 0.0), (0.0, 1.0), (1.0, 1.0), (1.2, 1.1)] {
        assert_eq!(Look::STILL.pose(h, p), (1.0, 0.0), "hover {h}, press {p}");
    }
    // (the other looks still move: the change is the sidebar's alone)
    assert_ne!(Look::BUTTON.pose(1.0, 0.0), (1.0, 0.0));
}

#[test]
fn every_sidebar_press_is_still() {
    let src = include_str!("../src/sidebar.rs");
    let code = src.split("#[cfg(test)]").next().unwrap_or(src);
    let presses = code.matches("focus::press(").count();
    let still = code.matches(".look(Look::STILL)").count();
    assert!(presses > 0, "the sidebar has its presses");
    assert_eq!(
        presses, still,
        "every focus::press in the sidebar answers the pointer with Look::STILL"
    );
}
