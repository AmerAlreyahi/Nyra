// Ported from OpenCircle (https://github.com/AmerAlreyahi/OpenCircle), src/shared/kit/scale.rs. MIT License, Copyright (c) 2026 Amer Zuher Alreyahi — see LICENSES/MIT-OpenCircle.txt. Lucidra modifications: GPL-3.0-or-later.
use super::*;

/// W02-1: outside a scope nothing changes, at any value.
#[test]
fn w02_1_outside_a_scope_the_value_is_untouched() {
    for x in [0.0, 2.0, 7.5, 11.5, 33.3] {
        assert_eq!((len(x), half(x)), (x, x));
    }
    assert!(!open());
}

/// W02-2: lengths round to whole px, radii and text to 0.5 px, scopes nest and end.
#[test]
fn w02_2_len_rounds_to_px_and_half_to_half_px() {
    scoped(115, || {
        assert!(open());
        assert_eq!((len(34.0), half(9.0), half(11.5)), (39.0, 10.5, 13.0));
        scoped(100, || assert_eq!(len(34.0), 34.0));
        assert_eq!(len(34.0), 39.0);
    });
    assert_eq!(len(34.0), 34.0);
}

/// W02-21: a panic inside a scope puts the percent back (a guard, not a line after the build).
#[test]
fn w02_21_a_panic_in_a_scope_restores_the_percent() {
    let caught = std::panic::catch_unwind(|| scoped(130, || panic!("in a scope")));
    assert!(caught.is_err());
    assert!(!open() && percent() == 100);
}
