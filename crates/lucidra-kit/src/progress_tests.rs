// Ported from OpenCircle (https://github.com/AmerAlreyahi/OpenCircle), src/shared/kit/progress.rs. MIT License, Copyright (c) 2026 Amer Zuher Alreyahi — see LICENSES/MIT-OpenCircle.txt. Lucidra modifications: GPL-3.0-or-later.
use crate::testing::shot;
use crate::themes::c;

/// An empty bar shows no fill and a full one is filled to its end (iced
/// lays out a `FillPortion(0)` as if it had none: the two were swapped).
#[test]
fn an_empty_bar_is_empty_and_a_full_one_full() {
    let accent = c().accent.into_rgba8();
    // the bar's middle line, a quarter and three quarters across
    let at = |share: f32, x: usize| {
        let px = shot::render(super::bar::<()>(share), 200, 18);
        let i = (9 * 200 + x) * 4;
        px[i..i + 4] == accent
    };
    assert!(!at(0.0, 50) && !at(0.0, 150), "empty");
    assert!(at(1.0, 50) && at(1.0, 150), "full");
    // (2026-12-25: a sync at 3,083 of 3,084 showed an empty bar)
    assert!(at(0.9997, 50) && at(0.9997, 150), "nearly full");
    assert!(!at(0.0003, 50) && !at(0.0003, 150), "nearly empty");
    assert!(at(0.5, 50) && !at(0.5, 150), "half");
}
