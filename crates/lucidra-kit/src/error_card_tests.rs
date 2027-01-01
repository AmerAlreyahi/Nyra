// Ported from OpenCircle (https://github.com/AmerAlreyahi/OpenCircle), src/shared/kit/error_card.rs. MIT License, Copyright (c) 2026 Amer Zuher Alreyahi — see LICENSES/MIT-OpenCircle.txt. Lucidra modifications: GPL-3.0-or-later.
use super::*;

#[test]
fn a_long_detail_shows_two_lines_until_opened() {
    let long = "HTTP 404: This model models/old-model is no longer available. Please update \
                your code to use a newer model for the latest features and improvements.";
    let short = clamp(long, 300.0).expect("longer than two lines at 300 px");
    assert!(short.ends_with('…') && short.len() < long.len(), "{short}");
    let (size, font) = (super::text::size(Role::NOTE), text::font(Role::NOTE));
    assert_eq!(text::lines(&short, size, font, 300.0), LINES);
    assert_eq!(clamp("HTTP 503", 300.0), None, "fits: shown whole");
    // its card: the cut detail and Show details, then (opened) the whole one
    let card = |open| {
        let card = error_card(ErrorCard {
            mark: crate::icon::Icon::Alert,
            headline: "This model isn't available".into(),
            hint: String::new(),
            detail: long.into(),
            width: 300.0 + 2.0 * PAD + size::ICON + ICON_GAP,
            open,
            on_details: (),
            fix: Some(("Choose another model", ())),
            retry: Some(()),
            words: Words {
                show: "Show details",
                hide: "Hide details",
                retry: "Retry",
            },
        });
        super::super::testing::shot::texts(card)
    };
    let closed = card(false);
    assert!(
        closed.contains(&short) && closed.iter().any(|t| t == "Show details"),
        "{closed:?}"
    );
    assert!(
        closed.iter().any(|t| t == "Choose another model") && closed.iter().any(|t| t == "Retry")
    );
    let open = card(true);
    assert!(
        open.iter().any(|t| t == long) && open.iter().any(|t| t == "Hide details"),
        "{open:?}"
    );
}
