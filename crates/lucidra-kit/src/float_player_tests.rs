// SPDX-License-Identifier: GPL-3.0-or-later
use super::*;
use crate::testing::shot;
use iced::alignment::Horizontal;
use iced::widget::Space;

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
            picture_h: crate::float_player::PICTURE.1,
            close: 0.0,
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

/// A card whose picture is not there keeps its room: the row stays at the card's foot (it jumped
/// to the top of an empty card as the film's card left; owner 2027-01-01).
#[test]
fn owner_2027_01_01_a_card_without_its_picture_keeps_its_row_at_the_foot() {
    use crate::testing::{self, Direction, ThemeId};
    let shot = |picture: bool| {
        let card = || {
            let picture: Option<Element<'_, ()>> = match picture {
                true => Some(Space::new().into()),
                false => None,
            };
            float_player(
                FloatPlayer {
                    size: Size::Card,
                    art: None,
                    picture,
                    title: "Glass Harbour",
                    byline: "Nadia Saleh",
                    playing: true,
                    siblings: (true, true),
                    scrub: crate::scrubber::Scrubber::new(1.0, 0.5),
                    words: Words {
                        previous: "Previous",
                        play: "Play",
                        pause: "Pause",
                        next: "Next",
                        expand: "Open player",
                        stop: "Stop",
                    },
                    width: WIDTH,
                    picture_h: PICTURE.1,
                    close: 0.0,
                },
                |_| (),
            )
        };
        let size = iced::Size::new(WIDTH, CARD_H);
        testing::render_rgba(card, size, 1.0, ThemeId::Sapphire, Direction::Ltr).2
    };
    let (with, without) = (shot(true), shot(false));
    // the row under the picture is the same, to the pixel
    let row = (WIDTH as usize * 4) * (PICTURE_INSET + PICTURE.1 + 1.0) as usize;
    assert!(with.len() == without.len() && with[row..] == without[row..]);
    assert!(
        with[..row] != without[..row],
        "the black behind a picture is there only with one"
    );
}

/// AC-FP-6: the page padding is the widget's height + 32 px (96 for the pill).
#[test]
fn ac_fp_6_clearance_is_the_height_plus_32() {
    assert_eq!(Size::Pill.clearance(), 96.0);
    assert_eq!(Size::Card.clearance(), CARD_H + 32.0);
}

// ---- the video card (owner, 2026-12-15) ----

const ROOM: f32 = 420.0;

/// The card's shape follows the film's: its picture is the film's own aspect, so there are no
/// bars; 16:9 is the old card, a landscape film keeps the width, a tall one is clamped in height
/// and narrower.
#[test]
fn owner_2026_12_15_the_card_follows_the_films_shape_without_bars() {
    for (name, aspect) in [
        ("16:9", 16.0 / 9.0),
        ("4:3", 4.0 / 3.0),
        ("9:16", 9.0 / 16.0),
        ("1:1", 1.0),
    ] {
        let c = card_for(ROOM, 900.0, aspect);
        let across = c.width - 2.0 * PICTURE_INSET;
        assert!(
            (across / c.picture - aspect).abs() < 0.01,
            "{name}: picture {across} x {} is not {aspect}",
            c.picture
        );
        assert!(c.height() <= TALL * CARD_H + 0.5, "{name}: {}", c.height());
    }
    let wide = card_for(ROOM, 900.0, 16.0 / 9.0);
    assert_eq!(
        (wide.width, wide.picture),
        (WIDTH, PICTURE.1),
        "16:9 is the old card"
    );
    assert_eq!(
        card_for(ROOM, 900.0, 4.0 / 3.0).width,
        WIDTH,
        "landscape keeps the width"
    );
    let tall = card_for(ROOM, 900.0, 9.0 / 16.0);
    assert!(tall.width < WIDTH && tall.height() > wide.height());
    // a short window: 55 % of it, but never below the 16:9 card
    let short = card_for(ROOM, 500.0, 9.0 / 16.0);
    assert!(short.height() <= (0.55 * 500.0f32).max(CARD_H) + 0.5);
    // not known: 16:9
    assert_eq!(card_for(ROOM, 900.0, f32::NAN), wide);
}

fn card_view<'a>(close: f32) -> Element<'a, Press> {
    let c = card_for(ROOM, 900.0, 4.0 / 3.0);
    float_player(
        FloatPlayer {
            size: Size::Card,
            art: None,
            picture: Some(Space::new().width(Fill).height(Fill).into()),
            title: "Film",
            byline: "Media",
            playing: true,
            siblings: (false, false),
            scrub: crate::scrubber::Scrubber::new(1.0, 0.5),
            words: Words {
                previous: "Previous",
                play: "Play",
                pause: "Pause",
                next: "Next",
                expand: "Open",
                stop: "Stop",
            },
            width: c.width,
            picture_h: c.picture,
            close,
        },
        |p| p,
    )
}

/// A press on the picture is the widget's own press (the app tells a click, which opens the
/// Player, from a drag); the ✕ keeps its own; the corner announces the pointer.
#[test]
fn owner_2026_12_15_the_picture_presses_like_the_widget_and_the_x_is_its_own() {
    let size = iced::Size::new(WIDTH, 400.0);
    let on = |x, y| shot::click(card_view(1.0), size, iced::Point::new(x, y));
    assert_eq!(
        on(100.0, 100.0),
        vec![Press::Grab],
        "the picture: a click or a drag"
    );
    // the ✕ at the picture's end corner
    let x = WIDTH - PICTURE_INSET - CLOSE_ZONE / 2.0;
    let y = PICTURE_INSET + CLOSE_ZONE / 2.0;
    assert!(on(x, y).contains(&Press::Stop), "{:?}", on(x, y));
    assert!(
        !on(x, y).contains(&Press::Grab),
        "a button does not start a drag"
    );
    assert_eq!(
        shot::hover(card_view(0.0), size, iced::Point::new(x, y)),
        vec![Press::CloseZone(true)],
        "the hot corner"
    );
    assert!(
        shot::hover(card_view(0.0), size, iced::Point::new(60.0, 100.0)).is_empty(),
        "elsewhere on the picture: nothing"
    );
}

/// The card's row has no ⌃ and no ✕ (the picture opens the Player, the corner closes), and the
/// ✕ is drawn only as far as `close` says.
#[test]
fn owner_2026_12_15_no_expand_or_close_in_the_row_and_the_x_fades() {
    let c = card_for(ROOM, 900.0, 4.0 / 3.0);
    let size = iced::Size::new(WIDTH, c.height());
    let hidden = shot::render(card_view(0.0), WIDTH as u32, c.height() as u32);
    let shown = shot::render(card_view(1.0), WIDTH as u32, c.height() as u32);
    assert_ne!(hidden, shown, "the ✕ appears");
    // the bottom row's end holds nothing but the transport: a press there is a Grab
    let y = c.height() - 30.0;
    assert_eq!(
        shot::click(card_view(0.0), size, iced::Point::new(WIDTH - 20.0, y)),
        vec![Press::Grab]
    );
}

/// Enter on the focused widget opens the Player.
#[test]
fn owner_2026_12_15_enter_on_the_focused_card_expands() {
    let size = iced::Size::new(WIDTH, 400.0);
    use iced::keyboard::key::Named;
    let events = [
        shot::named(Named::Tab, false)[1].clone(),
        shot::named(Named::Enter, false)[1].clone(),
    ];
    let (msgs, _) = shot::focus_walk(|| crate::focus::scope(card_view(0.0)), size, &events);
    assert!(msgs.contains(&Press::Expand), "{msgs:?}");
}

/// The progress line keeps `LINE_SIDE` (14) from the card's bottom edge, as from its sides.
#[test]
fn owner_2026_12_15_the_card_line_keeps_its_side_inset_from_the_bottom() {
    assert_eq!(CARD_EXTRA, LINE_SIDE - LINE_BOTTOM);
    assert_eq!(card_for(ROOM, 900.0, 16.0 / 9.0).height(), CARD_H);
}

/// The ✕ is always in the tab order (it only fades while the pointer is away).
#[test]
fn owner_2026_12_15_the_x_is_reachable_by_keyboard() {
    use iced::keyboard::key::Named;
    let size = iced::Size::new(WIDTH, 400.0);
    let tab = shot::named(Named::Tab, false)[1].clone();
    let enter = shot::named(Named::Enter, false)[1].clone();
    let found = (1..8).any(|n| {
        let mut events = vec![tab.clone(); n];
        events.push(enter.clone());
        let (msgs, _) = shot::focus_walk(|| crate::focus::scope(card_view(0.0)), size, &events);
        msgs.contains(&Press::Stop)
    });
    assert!(found, "no Tab stop closes the card");
}
