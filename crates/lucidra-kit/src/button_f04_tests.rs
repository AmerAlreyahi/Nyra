// Ported from OpenCircle (https://github.com/AmerAlreyahi/OpenCircle), src/shared/kit/button.rs. MIT License, Copyright (c) 2026 Amer Zuher Alreyahi — see LICENSES/MIT-OpenCircle.txt. Lucidra modifications: GPL-3.0-or-later.
use super::*;
use crate::testing::shot;

/// F-04 (design `.send`): the chat's round send button is an accent disc while it can act and the
/// `hover` disc (`.send.dis`) while it cannot.
#[test]
fn f04_the_round_send_button_is_a_disc_accent_when_live_muted_when_not() {
    let colours = crate::themes::c();
    let centre = |live: bool| {
        let px = shot::render(compact_round('\u{e0a2}', 30.0, live.then_some(())), 30, 30);
        let at = |x: usize, y: usize| {
            let i = (y * 30 + x) * 4;
            [px[i], px[i + 1], px[i + 2], px[i + 3]]
        };
        // the disc's edge, clear of the glyph; the window behind it
        (at(3, 15), at(0, 0))
    };
    let over = |fill: Color, back: [u8; 4]| {
        let mix = |f: f32, b: u8| (f * fill.a * 255.0 + b as f32 * (1.0 - fill.a)).round() as u8;
        [
            mix(fill.r, back[0]),
            mix(fill.g, back[1]),
            mix(fill.b, back[2]),
            255,
        ]
    };
    let (live, back) = centre(true);
    assert_eq!(live, colours.accent.into_rgba8());
    let (dead, back_dead) = centre(false);
    // `hover` laid over the window, within one level per channel (rounding)
    let want = over(colours.hover, back_dead);
    assert!(dead.iter().zip(want).all(|(a, b)| a.abs_diff(b) <= 1));
    assert_eq!(back, back_dead); // round: the corner is the window
}
