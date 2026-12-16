// SPDX-License-Identifier: GPL-3.0-or-later
use super::*;
use crate::search_window::{Act, Pick};

fn shell() -> State {
    let mut s = State::new(settings::Settings::default());
    s.library.show(crate::library::tests::catalog(50));
    s
}

fn open(s: &mut State) {
    let _ = s.update(Message::FocusSearch);
    assert_eq!(s.modal, Modal::Search);
}

/// AC-SA2-1: Ctrl+K / Ctrl+F (`FocusSearch`) and a press on the field open the window; a
/// dialog or a page without the bar leaves it shut.
#[test]
fn ac_sa2_1_the_field_ctrl_k_and_ctrl_f_open_the_window() {
    let mut s = shell();
    open(&mut s);
    let _ = s.update(Message::CloseModal);
    assert_eq!(s.modal, Modal::None);
    let _ = s.update(Message::OpenSearch);
    assert_eq!(s.modal, Modal::Search, "a press on the field");
    // (a key while it is open stays: the text is selected again)
    let _ = s.update(Message::FocusSearch);
    assert_eq!(s.modal, Modal::Search);
    let mut v = shell();
    v.viewer.shown = true;
    let _ = v.update(Message::FocusSearch);
    assert_eq!(v.modal, Modal::None, "the Viewer has no bar");
    let mut d = shell();
    let _ = d.update(Message::OpenSettings);
    let _ = d.update(Message::OpenSearch);
    assert!(
        matches!(d.modal, Modal::Settings(_)),
        "a dialog is not replaced"
    );
}

/// AC-SA2-3: a chip puts its filter in the field and runs the search.
#[test]
fn ac_sa2_3_a_chip_types_its_filter_and_searches() {
    let mut s = shell();
    open(&mut s);
    let _ = s.update(Message::SearchPick(Pick::Chip(3)));
    assert_eq!(s.search, "is:favorite");
    assert_eq!(s.library.hits.query, "is:favorite", "the library was asked");
    assert_eq!(s.modal, Modal::Search, "the window stays, now with results");
    assert!(s.searching());
}

/// Bug (screenshots, 2026-12-16): results shown in the open search window are the grid on screen,
/// so their thumbnails are asked (they stayed blank until another page had made them); the page
/// under the window is not, and neither is a window without results.
#[test]
fn bug_search_window_results_are_the_grid_whose_thumbnails_are_asked() {
    let mut s = shell();
    open(&mut s);
    assert_eq!(
        s.library_grid(),
        None,
        "no query: the page under the window is covered"
    );
    let _ = s.update(Message::SearchPick(Pick::Chip(3)));
    assert_eq!(s.library_grid(), None, "no results yet");
    s.library.hits.ord.order = (0..5).collect();
    assert_eq!(s.modal, Modal::Search);
    assert_eq!(s.library_grid(), Some(Which::Search));
    let _ = s.update(Message::OpenSettings);
    assert_eq!(s.library_grid(), None, "a dialog still covers it");
}

/// AC-SA2-4: Enter keeps the search (newest first, no copies, at most 8), closes the window
/// on its results; a recent search re-runs; ✕ and Clear forget.
#[test]
fn ac_sa2_4_recent_searches_are_kept_on_enter_and_rerun_from_the_list() {
    let mut s = shell();
    for q in ["a", "b", "a"] {
        open(&mut s);
        let _ = s.update(Message::Search(q.into()));
        let _ = s.update(Message::SearchSubmit);
        assert_eq!(s.modal, Modal::None, "Enter closes on the results");
        assert_eq!(s.search, q, "the query stays");
        let _ = s.update(Message::Search(String::new()));
    }
    assert_eq!(s.settings.general.recent_searches, ["a", "b"]);
    open(&mut s);
    let _ = s.update(Message::SearchPick(Pick::Recent(1)));
    assert_eq!(s.search, "b");
    let _ = s.update(Message::Search(String::new()));
    let _ = s.update(Message::SearchForget(0));
    assert_eq!(s.settings.general.recent_searches, ["b"]);
    let _ = s.update(Message::SearchForgetAll);
    assert!(s.settings.general.recent_searches.is_empty());
    // blank is not a search
    let _ = s.update(Message::Search("  ".into()));
    let _ = s.update(Message::SearchSubmit);
    assert!(s.settings.general.recent_searches.is_empty());
}

/// AC-SA2-4: results opened (a photo from the grid) keep the search.
#[test]
fn ac_sa2_4_opening_a_result_keeps_the_search() {
    let mut s = shell();
    open(&mut s);
    let _ = s.update(Message::Search("beach".into()));
    s.viewer.shown = true;
    s.follow_search_opened(false);
    assert_eq!(s.settings.general.recent_searches, ["beach"]);
    assert_eq!(s.modal, Modal::None, "the photo has the screen");
}

/// AC-SA2-7: ↑ / ↓ light a row, Enter acts on it; the first Esc clears the text, the second
/// closes; a press on the dim closes and keeps the text.
#[test]
fn ac_sa2_7_keyboard_selection_enter_and_escape() {
    let mut s = shell();
    open(&mut s);
    let _ = s.update(Message::SearchMove(1));
    let _ = s.update(Message::SearchMove(1));
    assert_eq!(s.search_sel, Some(1));
    let _ = s.update(Message::SearchSubmit);
    assert_eq!(s.search, "type:video", "Enter on the second chip");
    assert_eq!(s.search_sel, None);
    let _ = s.update(Message::EscapeCaptured);
    assert_eq!(
        (s.search.as_str(), s.modal),
        ("", Modal::Search),
        "Esc 1: the text"
    );
    let _ = s.update(Message::EscapeCaptured);
    assert_eq!(s.modal, Modal::None, "Esc 2: the window");
    open(&mut s);
    let _ = s.update(Message::Search("x".into()));
    let _ = s.update(Message::CloseModal);
    assert_eq!((s.modal, s.search.as_str()), (Modal::None, "x"));
}

/// AC-SA2-9: the actions run the existing messages.
#[test]
fn ac_sa2_9_the_actions_do_what_they_say() {
    let mut s = shell();
    open(&mut s);
    let _ = s.update(Message::SearchPick(Pick::Do(Act::OpenSettings)));
    assert!(matches!(s.modal, Modal::Settings(_)));
    let mut s = shell();
    open(&mut s);
    let _ = s.update(Message::SearchPick(Pick::Do(Act::ShowFavorites)));
    assert_eq!((s.modal, s.route()), (Modal::None, Route::Favorites));
    let mut s = shell();
    open(&mut s);
    let _ = s.update(Message::SearchPick(Pick::Do(Act::AddFolder)));
    assert_eq!(s.modal, Modal::None, "the folder dialog is the system's");
}

/// AC-SA2-8: it fades over `CHROME` (opacity only, in 150 ms), and is at rest where nothing
/// moves; leaving, it is a copy fading out, and a page opening over it ends it at once.
#[test]
fn ac_sa2_8_the_window_fades_in_150_ms_without_scale() {
    lucidra_kit::fade::set_cpu(false);
    lucidra_kit::motion::set_reduced(false);
    let mut s = shell();
    open(&mut s);
    let t0 = Instant::now();
    assert!(s.fades.search.moving() || s.fades.search_look(s.modal).is_some());
    let (alpha, ghost) = s.fades.search_look(s.modal).expect("it shows");
    assert!(!ghost);
    assert!((0.0..1.0).contains(&alpha), "starts clear: {alpha}");
    s.fades.tick(t0 + Duration::from_millis(400));
    assert_eq!(s.fades.search_look(s.modal), Some((1.0, false)));
    let _ = s.update(Message::CloseModal);
    let (_, ghost) = s.fades.search_look(s.modal).expect("a copy leaves");
    assert!(ghost);
    // a photo opened from the results: gone at once, no copy over the Viewer
    let mut v = shell();
    open(&mut v);
    v.viewer.shown = true;
    let _ = v.update(Message::Search("x".into()));
    v.follow_search_opened(false);
    let before = crate::fades::Targets::of(&v);
    v.fades.follow(before, before, None, Instant::now());
    assert!(v.fades.search_look(v.modal).is_none());
    lucidra_kit::fade::set_cpu(true);
}

/// AC-SA2-6: the sections and the results turn into each other, one after the other.
#[test]
fn ac_sa2_6_typing_turns_the_sections_into_results() {
    lucidra_kit::fade::set_cpu(false);
    let mut s = shell();
    open(&mut s);
    assert!(!*s.search_find.key());
    let _ = s.update(Message::Search("a".into()));
    assert!(*s.search_find.key(), "results");
    assert!(
        lucidra_kit::motion::Moving::moving(&s.search_find, s.now),
        "a move, not a jump"
    );
    lucidra_kit::fade::set_cpu(true);
}

/// AC-SA2-6 / AC-SA2-2: drawn, an empty field shows the sections (and no second field); text
/// shows the Search page's head in their place.
#[test]
fn ac_sa2_6_the_card_draws_sections_then_results() {
    crate::i18n::set(crate::i18n::Lang::EN);
    let s = crate::i18n::s();
    let size = iced::Size::new(1280.0, 800.0);
    let words = |st: &State| -> Vec<String> {
        lucidra_kit::testing::shot::texts_at(crate::view::view(st), size)
            .into_iter()
            .map(|(_, t)| t)
            .collect()
    };
    let mut st = shell();
    open(&mut st);
    let w = words(&st);
    for want in ["QUICK FILTERS", "TYPE TO FILTER", "DO", "Shuffle all music"] {
        assert!(w.iter().any(|t| t == want), "{want} in {w:?}");
    }
    let _ = st.update(Message::Search("a".into()));
    // (at rest at once: the CPU renderer's fades are instant)
    let w = words(&st);
    assert!(!w.iter().any(|t| t == "QUICK FILTERS"), "{w:?}");
    assert!(
        w.iter().any(|t| t == s.search_label),
        "the results page: {w:?}"
    );
}
