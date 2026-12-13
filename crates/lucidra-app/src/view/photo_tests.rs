// SPDX-License-Identifier: GPL-3.0-or-later
use iced::Size;

use super::Photo;
use crate::viewer::zoom;

fn photo(opacity: f32) -> Photo {
    Photo {
        handle: None,
        image: Size::new(100.0, 100.0),
        view: zoom::View::default(),
        turns: 0,
        spin: 0.0,
        scale: 1.0,
        sharp: false,
        hide_pointer: false,
        backdrop: None,
        stage: iced::Color::BLACK,
        dx: 0.0,
        opacity,
        live: true,
    }
}

#[test]
fn review_ss_9_photo_effective_opacity_unchanged_at_rest() {
    // At rest (outside any fade scope), fade::alpha() is 1.0 so Photo opacity is untouched.
    assert_eq!(lucidra_kit::fade::alpha(), 1.0);
    assert_eq!(photo(1.0).effective_opacity(), 1.0);
    assert_eq!(photo(0.5).effective_opacity(), 0.5);

    // Inside a fade scope (used by Crossfade during slideshow), opacity scales by scope alpha.
    let scaled = lucidra_kit::fade::scoped(0.5, || photo(1.0).effective_opacity());
    assert!((scaled - 0.5).abs() < 0.05, "got {scaled}");
}
