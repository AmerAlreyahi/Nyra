// Ported from OpenCircle (https://github.com/AmerAlreyahi/OpenCircle), src/shared/kit/spinner.rs. MIT License, Copyright (c) 2026 Amer Zuher Alreyahi — see LICENSES/MIT-OpenCircle.txt. Lucidra modifications: GPL-3.0-or-later.
#[test]
fn one_steady_turn_every_turn_length() {
    use super::{TURN, turn};
    assert_eq!(turn(TURN / 4), 0.25);
    assert_eq!(turn(TURN / 2), 0.5);
    assert!(turn(TURN + TURN / 4) - 0.25 < 1e-5, "it goes round again");
}

/// The pulse never moves or resizes the logo and its opacity stays in DIM..=1.
#[test]
fn pulse_keeps_size_and_opacity_in_range() {
    use super::{DIM, opacity, spinner};
    use iced::Length;
    let logo = crate::logo::logo(24);
    for i in 0..=120 {
        let o = opacity(i as f32 / 120.0, false);
        assert!((DIM - 1e-5..=1.0 + 1e-5).contains(&o), "{o}");
        let el: iced::Element<'_, ()> = spinner(logo.clone(), 24.0, i as f32 / 120.0, false);
        let s = el.as_widget().size();
        assert_eq!(
            (s.width, s.height),
            (Length::Fixed(24.0), Length::Fixed(24.0))
        );
    }
    assert!((opacity(0.5, false) - DIM).abs() < 1e-5 && (opacity(0.0, false) - 1.0).abs() < 1e-5);
    assert_eq!(opacity(0.5, true), 1.0, "reduced motion: full opacity");
}
