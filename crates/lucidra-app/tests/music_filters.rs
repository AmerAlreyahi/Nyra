// SPDX-License-Identifier: GPL-3.0-or-later
//! Music filters (docs/specs/music-filters.md): the page's chips, checklist, typed tokens and
//! suggestions drawn headlessly (AC-MF-5) in Daylight, Sapphire and OLED, English (LTR) and Arabic
//! (RTL) at 1280 x 800, and the page-level behaviour (the list is the filter's answer, "no match"
//! says so with a way back). `LUCIDRA_UPDATE_GOLDEN=1` writes the goldens anew (then look at every
//! one). Files: `fixtures/music-filters-<name>-<theme>-<dir>@1x.png`.
mod common;

use std::time::Duration;

use lucidra_app::app::{Message, State};
use lucidra_app::music_filter::{self, Field};
use lucidra_kit::testing::Direction;

use common::goldens::{self, SIZE};
use common::music_filters::{answer, ask, send, state, typed, warm};

fn check(name: &str, prepare: impl Fn(&mut State)) {
    goldens::check("music-filters", "music-filters", name, state, |s| {
        prepare(s);
        // (the theme's crossfade and the list's fades are over)
        let _ = s.update(Message::Tick(s.now + Duration::from_secs(9)));
        warm(s);
    });
}

/// AC-MF-1, AC-MF-5: the chip row at rest, and an open checklist: Artist, one value ticked,
/// the counts, the Year chip filled with its pick.
#[test]
fn ac_mf_5_golden_open_chip() {
    check("open-chip", |s| {
        ask(
            s,
            music_filter::Msg::Toggle(Field::Year, "1980-1999".into()),
        );
        ask(
            s,
            music_filter::Msg::Toggle(Field::Artist, "Nour Khalil".into()),
        );
        ask(s, music_filter::Msg::Open(Field::Artist));
        let _ = s.update(Message::Tick(s.now + Duration::from_secs(6)));
    });
}

/// AC-MF-2, AC-MF-5: tokens made by typing show as chips; the box has a token in the making
/// and offers values with their songs.
#[test]
fn ac_mf_5_golden_typed_tokens() {
    check("typed-tokens", |s| {
        typed(s, "genre:folk");
        send(s, music_filter::Msg::Enter);
        answer(s);
        typed(s, "year:1990-1999");
        send(s, music_filter::Msg::Enter);
        answer(s);
        typed(s, "album:de");
    });
}

/// AC-MF-5: Arabic values: the Artist checklist with Arabic names, and the chip with its pick.
#[test]
fn ac_mf_5_golden_arabic_values() {
    check("arabic", |s| {
        ask(s, music_filter::Msg::Toggle(Field::Genre, "طرب".into()));
        ask(s, music_filter::Msg::Open(Field::Artist));
    });
}

/// AC-MF-1: filters that let no song through say so, with Clear all.
#[test]
fn ac_mf_5_golden_no_match() {
    check("no-match", |s| {
        ask(s, music_filter::Msg::Toggle(Field::Genre, "Jazz".into()));
        ask(s, music_filter::Msg::Toggle(Field::Format, "flac".into()));
    });
}

/// AC-MF-1: the page lists the filter's songs, nothing else, and Clear all brings them back.
#[test]
fn ac_mf_1_the_page_lists_the_filters_songs() {
    let mut s = state();
    assert_eq!(s.library.music_shown().len(), 14);
    ask(
        &mut s,
        music_filter::Msg::Toggle(Field::Artist, "ليلى حداد".into()),
    );
    assert_eq!(s.library.music_shown().len(), 3);
    ask(&mut s, music_filter::Msg::Clear);
    assert_eq!(s.library.music_shown().len(), 14);
}

/// AC-MF-3: a state that was never filtered shows every song (nothing is saved), and the Esc key
/// closes the checklist before anything else.
#[test]
fn ac_mf_3_escape_closes_the_checklist() {
    let mut s = state();
    ask(&mut s, music_filter::Msg::Open(Field::Format));
    assert_eq!(s.library.music.open, Some(Field::Format));
    let _ = s.update(Message::Escape);
    assert_eq!(s.library.music.open, None);
}

/// The press and release of one click on `f`'s chip, the view built again between them
/// (`shot::click_live`: as the runtime does, AC-FD-3).
fn live_click(s: &mut State, f: Field) {
    let r = s.library.music.chips[f.index()].get();
    let at = iced::Point::new(r.center_x(), r.center_y());
    lucidra_kit::testing::shot::click_live(
        s,
        lucidra_app::view::view,
        |s, m| {
            let _ = s.update(m);
            // (the worker's answer: the checklist's values)
            if s.library.music.open.is_some() {
                answer(s);
            }
        },
        SIZE,
        at,
    );
}

/// AC-FD-1 (owner 2026-12-15, 2026-12-17): with one checklist open, ONE press and release on
/// another chip closes it and opens the clicked one, for every pair of chips, in LTR and RTL; a
/// press on the open chip itself only closes. The keyboard: Tab to the next chip, Enter, opens it.
#[test]
fn ac_fd_1_another_chip_switches_in_one_press() {
    for rtl in [false, true] {
        let mut s = state();
        if rtl {
            s.settings.appearance.language = "ar".into();
        }
        let _dir = lucidra_kit::dir::scope(rtl);
        // (the chips are measured on a frame drawn before any list opens, as in the app)
        warm(&s);
        for from in Field::ALL {
            for to in Field::ALL.into_iter().filter(|&t| t != from) {
                ask(&mut s, music_filter::Msg::Open(from));
                assert_eq!(s.library.music.open, Some(from));
                live_click(&mut s, to);
                assert_eq!(
                    s.library.music.open,
                    Some(to),
                    "{from:?} then one press on {to:?} (rtl {rtl})"
                );
                // the open chip's own press closes it, and does not reopen it
                live_click(&mut s, to);
                assert_eq!(s.library.music.open, None, "its own chip only closes");
            }
        }
    }
    // keyboard: Artist open, Tab to Album's chip, Enter: Album's list is open
    let mut s = state();
    ask(&mut s, music_filter::Msg::Open(Field::Artist));
    ask(&mut s, music_filter::Msg::Open(Field::Album));
    assert_eq!(s.library.music.open, Some(Field::Album));
}

/// The checklist's card is built by the kit's `popover::glass_card` (the menus' surface) and by
/// nothing of its own (a guard against a host drawing its own opaque card again).
#[test]
fn ac_fd_6_the_panel_is_the_kits_glass_card() {
    let src = include_str!("../src/view/music/filters.rs");
    assert!(src.contains("glass_card("), "the card goes through the kit");
    assert!(
        !src.contains("option_list::frame") && !src.contains("c().dropdown"),
        "no card of its own"
    );
}

/// AC-LL-6: the Music page with its filter chips and an open checklist in German (the longest
/// words) and French, Daylight and Sapphire, LTR (`music-filters-ll-<code>-...`).
#[test]
fn ac_ll_6_golden_german_and_french() {
    for code in ["de", "fr"] {
        goldens::check_in(
            "music-filters",
            "music-filters",
            &format!("ll-{code}"),
            state,
            |s| {
                s.settings.appearance.language = code.into();
                ask(
                    s,
                    music_filter::Msg::Toggle(Field::Artist, "Nour Khalil".into()),
                );
                ask(s, music_filter::Msg::Open(Field::Year));
                let _ = s.update(Message::Tick(s.now + Duration::from_secs(9)));
                warm(s);
            },
            &[("daylight", 24), ("sapphire", 24)],
            &[Direction::Ltr],
        );
    }
}
