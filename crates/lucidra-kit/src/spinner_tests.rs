// Ported from OpenCircle (https://github.com/AmerAlreyahi/OpenCircle), src/shared/kit/spinner.rs. MIT License, Copyright (c) 2026 Amer Zuher Alreyahi — see LICENSES/MIT-OpenCircle.txt. Lucidra modifications: GPL-3.0-or-later.
#[test]
fn one_steady_turn_every_turn_length() {
    use super::{TURN, turn};
    assert_eq!(turn(TURN / 4), 0.25);
    assert_eq!(turn(TURN / 2), 0.5);
    assert!(turn(TURN + TURN / 4) - 0.25 < 1e-5, "it goes round again");
}
