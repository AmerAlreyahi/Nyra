// SPDX-License-Identifier: GPL-3.0-or-later
//! Owner, 2026-12-13: the sidebar's rows must not jump on hover ("no jumping, make it normal").
//! A hovered or pressed sidebar control keeps its place and size; only its fill changes.
use lucidra_kit::anim::Look;

/// AC-CH-2: nothing moves on hover or press: the one look of a control is still, and only a
/// media tile's picture zooms (inside its frame).
#[test]
fn the_still_look_never_zooms() {
    for h in [0.0, 1.0, 1.2] {
        assert_eq!(Look::STILL.zoom_at(h), 1.0, "hover {h}");
    }
    assert!(Look::STILL.is_still() && !Look::MEDIA.is_still());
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
