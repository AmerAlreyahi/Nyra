// Ported from OpenCircle (https://github.com/AmerAlreyahi/OpenCircle), src/shared/kit/error_card.rs. MIT License, Copyright (c) 2026 Amer Zuher Alreyahi — see LICENSES/MIT-OpenCircle.txt. Lucidra modifications: GPL-3.0-or-later.
use super::*;

/// F12-1: with a hint the card is the one failure card: headline, what to
/// do, the fix button; the system's own text stays folded until Show details.
#[test]
fn f12_the_system_text_is_folded_behind_show_details() {
    let card = |open| {
        let card = error_card(ErrorCard {
            mark: crate::icon::Icon::Alert,
            headline: "Download could not finish".into(),
            hint: "Try again in a minute.".into(),
            detail: "response 1 (cancelled)".into(),
            width: 400.0,
            open,
            on_details: (),
            fix: Some(("Try again", ())),
            retry: None,
            words: Words {
                show: "Show details",
                hide: "Hide details",
                retry: "Retry",
            },
        });
        super::super::testing::shot::texts(card)
    };
    let has = |t: &[String], s: &str| t.iter().any(|x| x == s);
    let closed = card(false);
    for want in [
        "Download could not finish",
        "Try again in a minute.",
        "Try again",
        "Show details",
    ] {
        assert!(has(&closed, want), "{want}: {closed:?}");
    }
    assert!(!has(&closed, "response 1 (cancelled)"), "{closed:?}");
    let open = card(true);
    assert!(has(&open, "response 1 (cancelled)"), "{open:?}");
    assert!(has(&open, "Hide details"), "{open:?}");
}
