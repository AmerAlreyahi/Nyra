// SPDX-License-Identifier: GPL-3.0-or-later
use super::*;
use iced::alignment::Horizontal;

/// AC-FP-10: the end corner is the bottom-right in LTR and the bottom-left in RTL.
#[test]
fn ac_fp_10_the_end_corner_mirrors_in_rtl() {
    {
        let _ltr = dir::scope(false);
        assert_eq!(corner_x(true), Horizontal::Right);
        assert_eq!(corner_x(false), Horizontal::Left);
    }
    let _rtl = dir::scope(true);
    assert_eq!(corner_x(true), Horizontal::Left);
    assert_eq!(corner_x(false), Horizontal::Right);
}

/// Review (narrow window): the row drops parts in order and keeps play and × at every
/// width; the parts it keeps fit (no overlap).
#[test]
fn review_narrow_pill_drops_parts_in_order_and_keeps_play_and_stop() {
    let full = fit(WIDTH);
    assert!(full.art && full.siblings && full.expand && full.words);
    let mut last = full;
    for w in (MIN_WIDTH as u32..=WIDTH as u32).rev() {
        let f = fit(w as f32);
        // (once a part goes it stays gone as the width shrinks, in the stated order)
        assert!(!f.art || last.art);
        assert!(f.art <= f.siblings && f.siblings <= f.expand && f.expand <= f.words);
        let button = crate::tokens::size::ICON_BUTTON;
        let mut fixed = PAD_START + PAD_END + PLAY + button;
        fixed += [
            (f.art, ART + GAP),
            (f.siblings, 2.0 * button),
            (f.expand, button + 1.0 + 2.0 * k::DIVIDER_GAP),
            (f.words, 60.0),
        ]
        .iter()
        .filter(|(on, _)| *on)
        .map(|(_, px)| px)
        .sum::<f32>();
        assert!(fixed <= w as f32 + 0.5, "{w} px: {f:?} needs {fixed}");
        last = f;
    }
    assert_eq!(width_for(1000.0), WIDTH);
    assert_eq!(width_for(300.0), 300.0);
    assert_eq!(width_for(20.0), MIN_WIDTH);
}

/// Review (tooltips): play / pause is a familiar control — no visible tooltip.
#[test]
fn review_play_pause_has_no_visible_tooltip() {
    use crate::tooltip::tests_support::shown;
    let words = Words {
        previous: "Previous",
        play: "Play",
        pause: "Pause",
        next: "Next",
        expand: "Open player",
        stop: "Stop",
    };
    let _ = shown();
    for playing in [true, false] {
        let _: Element<'_, ()> = play_button(playing, words, PLAY, PLAY_GLYPH, Some(()));
    }
    let _: Element<'_, ()> = float_player(
        FloatPlayer {
            size: Size::Pill,
            art: None,
            picture: None,
            title: "Glass Harbour",
            byline: "Nadia Saleh",
            playing: true,
            siblings: (true, true),
            scrub: crate::scrubber::Scrubber::new(1.0, 0.5),
            words,
            width: WIDTH,
        },
        |_| (),
    );
    let tips = shown();
    assert!(
        !tips
            .iter()
            .any(|t| t.starts_with("Pause") || t.starts_with("Play")),
        "{tips:?}"
    );
}

/// AC-FP-6: the page padding is the widget's height + 32 px (96 for the pill).
#[test]
fn ac_fp_6_clearance_is_the_height_plus_32() {
    assert_eq!(Size::Pill.clearance(), 96.0);
    assert_eq!(Size::Card.clearance(), CARD_H + 32.0);
}
