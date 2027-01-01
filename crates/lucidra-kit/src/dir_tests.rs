// Ported from OpenCircle (https://github.com/AmerAlreyahi/OpenCircle), src/shared/kit/dir.rs. MIT License, Copyright (c) 2026 Amer Zuher Alreyahi — see LICENSES/MIT-OpenCircle.txt. Lucidra modifications: GPL-3.0-or-later.
use super::*;

#[test]
fn a_scope_sets_and_restores_the_direction() {
    assert!(!rtl());
    {
        let _ar = scope(true);
        assert!(rtl());
        assert_eq!(order(vec![1, 2, 3]), [3, 2, 1]);
        assert_eq!(pad(Padding::ZERO.left(8.0)).right, 8.0);
        assert_eq!(start(), Horizontal::Right);
        {
            let _en = scope(false);
            assert!(!rtl());
        }
        assert!(rtl());
    }
    assert!(!rtl());
    assert_eq!(order(vec![1, 2]), [1, 2]);
}

/// A paragraph takes the direction of its first letter, not of the UI.
#[test]
fn a_text_has_the_direction_of_its_first_strong_letter() {
    assert!(first_strong_rtl("مرحبا hello"));
    assert!(
        first_strong_rtl("  123 «مرحبا»"),
        "digits and signs are neutral"
    );
    assert!(!first_strong_rtl("hello مرحبا"));
    assert!(!first_strong_rtl("1234"), "no letter: the UI decides");
    assert_eq!(content_start("שלום"), Horizontal::Right);
    assert_eq!(content_start("Hello"), Horizontal::Left);
}

/// The app language's direction is its own thread's, as the theme and the language are: an Arabic
/// app drawn on another thread turns nothing here.
#[test]
fn another_threads_direction_is_its_own() {
    set_default(false);
    std::thread::spawn(|| {
        set_default(true);
        assert!(rtl());
    })
    .join()
    .unwrap();
    assert!(!rtl());
    set_default(true);
    assert!(rtl() && !std::thread::spawn(rtl).join().unwrap());
}
