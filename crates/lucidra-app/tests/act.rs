// SPDX-License-Identifier: GPL-3.0-or-later
//! ACT (docs/specs/activity-and-storage.md): the status pill, the two cards, the banner and the
//! Storage row on the real view, in both directions. Tests carry the criterion in their name.
mod common;

use std::path::PathBuf;
use std::time::{Duration, Instant};

use iced::{Rectangle, Size};
use lucidra_app::activity::notices::{Action, Key, New, Severity, What};
use lucidra_app::activity::{Card, Indexing, Msg, Run, Stage, StageKind, StageState};
use lucidra_app::app::{Message, State};
use lucidra_app::view::activity::{content_rect, pill, words};
use lucidra_core::settings::Settings;
use lucidra_kit::testing::shot;

pub const SIZE: Size = Size::new(1280.0, 800.0);

pub fn state(rtl: bool, size: Size) -> State {
    state_in(rtl, size, true)
}

/// `maximised` false: the window's 1 px rim is there (the boards' 281 / 1267 numbers).
pub fn state_in(rtl: bool, size: Size, maximised: bool) -> State {
    common::gpu();
    let mut settings = Settings::default();
    settings.window.maximized = maximised;
    settings.appearance.language = if rtl { "ar" } else { "en" }.into();
    let mut s = State::new(settings);
    s.window_size = size;
    common::goldens::fill(&mut s, common::catalog(60), false);
    let _ = lucidra_app::view::view(&s); // applies the language and direction
    s
}

/// A run in progress at `share`, with Files 100 %, Thumbnails, Categories, Faces (the board's).
pub fn run(share: f32, run: Run) -> Indexing {
    let mut i = Indexing::new(Instant::now());
    let stage = |kind, share: f32, state| Stage {
        kind,
        done: (share * 3470.0) as u64,
        total: 3470,
        share,
        state,
    };
    i.stages = vec![
        stage(StageKind::Files, 1.0, StageState::Done),
        stage(StageKind::Thumbnails, 0.84, StageState::Working),
        stage(StageKind::Categories, 0.41, StageState::Working),
        stage(StageKind::Faces, 0.12, StageState::Working),
    ];
    i.folders = (2, 3);
    i.share = share;
    i.run = run;
    i.eta = Some(Duration::from_secs(18 * 60));
    i
}

pub fn set_run(s: &mut State, i: Indexing) {
    s.index_share.set([i.share], s.now);
    let _ = s.update(Message::Tick(s.now + Duration::from_secs(3)));
    s.activity.indexing = Some(i);
}

/// Lets every motion finish (an update stamps the real clock: the settled time is after it).
pub fn settle(s: &mut State) {
    let _ = s.update(Message::Tick(Instant::now() + Duration::from_secs(5)));
}

/// A text that is exactly `word` (the first one found, in the order the view draws).
fn exact_rect(s: &State, word: &str) -> Option<Rectangle> {
    shot::texts_at(lucidra_app::view::view(s), s.window_size)
        .into_iter()
        .find(|(_, t)| t == word)
        .map(|(r, _)| r)
}

fn text_rect(s: &State, word: &str) -> Option<Rectangle> {
    shot::texts_at(lucidra_app::view::view(s), s.window_size)
        .into_iter()
        .find(|(_, t)| t.contains(word))
        .map(|(r, _)| r)
}

/// The pill's words with the left-to-right marks taken out (they are checked in 7c).
fn words_of(s: &State) -> String {
    pill::words(s, lucidra_app::i18n::s()).replace(['\u{2066}', '\u{2069}'], "")
}

fn error(s: &mut State) {
    s.notify(New {
        what: What::IndexingStopped { done: 1426 },
        severity: Severity::Error,
        key: Some(Key::Indexing),
        action: Some(Action::TryAgain),
        paths: vec![],
    });
}

/// AC-ACT-1a: the pill's words, and so its tooltip and accessible name, for each headline.
#[test]
fn ac_act_1a_the_pill_says_what_is_happening() {
    let mut s = state(false, SIZE);
    assert_eq!(words_of(&s), "All caught up");
    s.notify(New::info(What::SaverOn));
    assert_eq!(words_of(&s), "1 notice", "idle with history (D5)");
    s.notify(New::info(What::Copied));
    assert_eq!(words_of(&s), "2 notices");
    s.activity.notices.clear();
    set_run(&mut s, run(0.59, Run::Running));
    assert_eq!(words_of(&s), "Indexing 2 of 3 folders · 59%");
    set_run(&mut s, run(0.59, Run::Paused));
    assert!(
        words_of(&s).starts_with("Indexing paused · "),
        "{}",
        words_of(&s)
    );
    set_run(&mut s, run(0.59, Run::SaverPaused));
    assert_eq!(words_of(&s), "Paused to save battery");
    let done = run(1.0, Run::Done { at: Instant::now() });
    set_run(&mut s, done);
    assert_eq!(words_of(&s), "Indexing done");
    set_run(&mut s, run(0.59, Run::Running));
    error(&mut s);
    assert_eq!(words_of(&s), "Indexing stopped · 1 problem");
}

/// The search field's left and right edges at a row inside it, read off the real render by
/// walking out from the window's centre until the pane's colour comes back.
fn field_edges(s: &State, rtl: bool) -> (usize, usize) {
    let dir = match rtl {
        true => lucidra_kit::testing::Direction::Rtl,
        false => lucidra_kit::testing::Direction::Ltr,
    };
    let (w, _, px) = lucidra_kit::testing::render_rgba(
        || lucidra_app::view::view(s),
        s.window_size,
        1.0,
        lucidra_kit::testing::ThemeId::Sapphire,
        dir,
    );
    let w = w as usize;
    let y = 14;
    let at = |x: usize| {
        let i = (y * w + x) * 4;
        [px[i], px[i + 1], px[i + 2]]
    };
    let pane = at(0);
    let differs = |x: usize| at(x).iter().zip(pane).any(|(a, b)| a.abs_diff(b) > 3);
    let mid = w / 2;
    assert!(differs(mid), "the field is under the window's centre");
    let left = (0..mid).rev().find(|&x| !differs(x)).expect("left edge") + 1;
    let right = (mid..w).find(|&x| !differs(x)).expect("right edge");
    (left, right)
}

/// AC-ACT-1c: the search field's place is identical in every pill state, in both directions, at
/// 1280, 1000 and 760 px, and it is centred on the window.
#[test]
fn ac_act_1c_the_search_field_never_moves_and_is_centred() {
    for rtl in [false, true] {
        for w in [1280.0, 1000.0, 760.0] {
            let size = Size::new(w, 800.0);
            let mut s = state(rtl, size);
            let idle = field_edges(&s, rtl);
            let (l, r) = idle;
            assert!(
                (l as f32 - (w - r as f32)).abs() <= 1.5,
                "centred on the window: {l}..{r} of {w}"
            );
            let mut seen = vec![];
            set_run(&mut s, run(0.59, Run::Running));
            seen.push(field_edges(&s, rtl));
            set_run(&mut s, run(0.59, Run::Paused));
            seen.push(field_edges(&s, rtl));
            set_run(&mut s, run(0.59, Run::SaverPaused));
            seen.push(field_edges(&s, rtl));
            set_run(&mut s, run(1.0, Run::Done { at: Instant::now() }));
            seen.push(field_edges(&s, rtl));
            set_run(&mut s, run(0.59, Run::Running));
            error(&mut s);
            seen.push(field_edges(&s, rtl));
            for e in seen {
                assert_eq!(e, idle, "rtl {rtl} at {w}");
            }
        }
    }
}

/// AC-ACT-1e / 2b: a press opens the Activity card, a second press or Esc closes it, and the
/// other card replaces it.
#[test]
fn ac_act_1e_open_close_and_one_card_at_a_time() {
    let mut s = state(false, SIZE);
    let _ = s.update(Message::Activity(Msg::Toggle(Card::Activity)));
    assert_eq!(s.card, Some(Card::Activity));
    let _ = s.update(Message::Activity(Msg::Toggle(Card::Activity)));
    assert_eq!(s.card, None);
    let _ = s.update(Message::Activity(Msg::Toggle(Card::Activity)));
    let _ = s.update(Message::Escape);
    assert_eq!(s.card, None, "Esc closes");
    let _ = s.update(Message::Activity(Msg::Toggle(Card::Activity)));
    let _ = s.update(Message::Activity(Msg::Toggle(Card::Storage)));
    assert_eq!(
        s.card,
        Some(Card::Storage),
        "opening the other closes this one"
    );
    let _ = s.update(Message::Activity(Msg::Close));
    assert_eq!(s.card, None, "an outside press");
}

/// AC-ACT-2a: the content card's rectangle: the sidebar open (start edge 281) or collapsed
/// (89), 1280 x 800 and 760 x 600.
#[test]
fn ac_act_2a_content_rect_follows_the_sidebar() {
    let mut s = state_in(false, SIZE, false);
    let (r, _) = content_rect(&s);
    assert_eq!(
        (r.x + 1.0, r.y + 49.0, r.x + r.width + 1.0),
        (281.0, 59.0, 1267.0)
    );
    let _ = s.update(Message::ToggleSidebar);
    let _ = s.update(Message::Tick(s.now + Duration::from_secs(5)));
    let (r, body) = content_rect(&s);
    assert_eq!(r.x + 1.0, 89.0, "collapsed: 89 px from the window's start");
    assert_eq!(r.y + r.height + 49.0, 787.0, "the card's bottom: {body:?}");
    let small = state_in(false, Size::new(760.0, 600.0), false);
    let (r, _) = content_rect(&small);
    assert_eq!(r.x + r.width + 1.0, 760.0 - 13.0);
    assert_eq!(r.y + r.height + 49.0, 600.0 - 13.0);
}

/// AC-ACT-2a: laid out, the Activity card is flush with the content card's top end and the
/// Storage card with its bottom start; mirrored in Arabic; sidebar open and collapsed.
#[test]
fn ac_act_2a_cards_are_laid_out_on_the_corners() {
    for rtl in [false, true] {
        for collapsed in [false, true] {
            let mut s = state_in(rtl, SIZE, false);
            // (a notice, so the card is the 440 px one and not the empty state's 380)
            s.notify(New::info(What::SaverOn));
            if collapsed {
                let _ = s.update(Message::ToggleSidebar);
                let _ = s.update(Message::Tick(s.now + Duration::from_secs(5)));
            }
            settle(&mut s);
            let (c, _) = content_rect(&s);
            // (window coordinates: the body starts 49 px down and 1 px in)
            let (cx, cy) = (c.x + 1.0, c.y + 49.0);
            let (right, bottom) = (cx + c.width, cy + c.height);
            let tag = format!("rtl {rtl} collapsed {collapsed}");
            let _ = s.update(Message::Activity(Msg::Toggle(Card::Activity)));
            settle(&mut s);
            let head = text_rect(&s, lucidra_app::i18n::s().act_title).expect("header");
            // header text sits after the 20 px padding and the 12 px glyph + 8 gap
            let want = match rtl {
                false => right - 440.0 + 20.0 + 12.0 + 8.0,
                true => cx + 440.0 - 20.0 - 12.0 - 8.0 - head.width,
            };
            assert!(
                (head.x - want).abs() < 3.0,
                "{tag}: header {head:?} want x {want}"
            );
            assert!((head.y - (cy + 20.0)).abs() < 6.0, "{tag}: top {head:?}");
            let _ = s.update(Message::Activity(Msg::Toggle(Card::Storage)));
            settle(&mut s);
            let manage = text_rect(&s, lucidra_app::i18n::s().sto_manage).expect("last row");
            assert!(
                manage.y + manage.height < bottom,
                "{tag}: inside {manage:?}"
            );
            assert!(
                manage.y + manage.height > bottom - 40.0,
                "{tag}: at the bottom {manage:?}"
            );
            let want_x = match rtl {
                false => cx + 20.0,
                true => right - 20.0 - manage.width,
            };
            assert!(
                (manage.x - want_x).abs() < 3.0,
                "{tag}: start edge {manage:?} want {want_x}"
            );
        }
    }
}

/// AC-ACT-2c: a card with more in it than the content card holds is held to the content card:
/// it reaches the card's bottom and not past it (its body scrolls under the fixed header).
#[test]
fn ac_act_2c_a_tall_card_is_held_to_the_content_card() {
    let size = Size::new(760.0, 420.0);
    let mut s = state_in(false, size, false);
    for _ in 0..30 {
        s.notify(New::info(What::PathCopied));
    }
    let _ = s.update(Message::Activity(Msg::Toggle(Card::Activity)));
    settle(&mut s);
    let (c, _) = content_rect(&s);
    let (w, _, px) = lucidra_kit::testing::render_rgba(
        || lucidra_app::view::view(&s),
        size,
        1.0,
        lucidra_kit::testing::ThemeId::Sapphire,
        lucidra_kit::testing::Direction::Ltr,
    );
    let (x, bottom) = (
        (c.x + c.width - 30.0) as usize,
        (c.y + 49.0 + c.height) as usize,
    );
    let at = |y: usize| {
        let i = (y * w as usize + x) * 4;
        [px[i], px[i + 1], px[i + 2]]
    };
    let pane = at(bottom + 4);
    let card = at(bottom - 6);
    assert!(
        card.iter().zip(pane).any(|(a, b)| a.abs_diff(b) > 3),
        "the card reaches the content card's bottom: {card:?} vs the pane {pane:?}"
    );
}

/// AC-ACT-5a: a drive that went away: the banner says so with its action; ✕ hides the banner but
/// the history keeps the entry.
#[test]
fn ac_act_5a_the_banner_names_the_drive_and_the_history_keeps_it() {
    let mut s = state(false, SIZE);
    s.notify(New {
        what: What::DriveOffline {
            drive: "D".into(),
            photos: 2140,
        },
        severity: Severity::Warning,
        key: Some(Key::DriveOffline(1)),
        action: Some(Action::Show(1)),
        paths: vec![],
    });
    assert!(text_rect(&s, "Drive").is_some());
    assert!(text_rect(&s, "2,140").is_some());
    assert!(text_rect(&s, "Show").is_some());
    let id = s.activity.notices.banner().unwrap().id;
    let _ = s.update(Message::Activity(Msg::HideBanner(id)));
    assert!(text_rect(&s, "2,140").is_none(), "banner gone");
    assert_eq!(s.activity.notices.len(), 1, "history stays");
}

/// AC-ACT-5d/e: the card shows the notices newest first with Clear all; with nothing to say it
/// is the empty state.
#[test]
fn ac_act_5d_history_and_the_empty_state() {
    let mut s = state(false, SIZE);
    let _ = s.update(Message::Activity(Msg::Toggle(Card::Activity)));
    assert!(text_rect(&s, "All caught up").is_some());
    assert!(text_rect(&s, "Library up to date").is_some());
    assert!(text_rect(&s, "Notices").is_none());
    s.notify(New::info(What::PathCopied));
    s.notify(New::info(What::SaverOn));
    assert!(text_rect(&s, "Notices").is_some());
    assert!(text_rect(&s, "Clear all").is_some());
    let saver = text_rect(&s, "Saver mode on").unwrap();
    let copied = text_rect(&s, "Path copied").unwrap();
    assert!(saver.y < copied.y, "newest first");
    let _ = s.update(Message::Activity(Msg::ClearAll));
    assert!(text_rect(&s, "All caught up").is_some());
}

/// AC-ACT-6a: the row says the library's weight; collapsed, only the glyph.
#[test]
fn ac_act_6a_the_storage_row_says_the_library_weight() {
    let mut s = state(false, SIZE);
    let mut cat = common::catalog(60);
    cat.sizes.by_kind = [412 << 30, 0, 0];
    cat.sizes.by_root = vec![412 << 30];
    s.library.show(cat);
    assert!(text_rect(&s, "412 GB library").is_some());
    let _ = s.update(Message::ToggleSidebar);
    let _ = s.update(Message::Tick(s.now + Duration::from_secs(5)));
    assert!(text_rect(&s, "412 GB library").is_none());
}

/// AC-ACT-6c: the card's sections, in order, and "—" for what is not read yet.
#[test]
fn ac_act_6c_the_storage_card_sections() {
    let mut s = state(false, SIZE);
    let mut cat = common::catalog(60);
    cat.sizes.by_kind = [224 << 30, 124 << 30, 48 << 30];
    cat.sizes.by_root = vec![396 << 30];
    s.library.show(cat);
    let _ = s.update(Message::Activity(Msg::Toggle(Card::Storage)));
    settle(&mut s);
    let y = |w: &str| exact_rect(&s, w).unwrap_or_else(|| panic!("{w}")).y;
    let order = [
        "396 GB",
        "224 GB",
        "Nyra's own data",
        "Thumbnail cache",
        "Library database",
        "Where your library lives",
        "Manage in Settings › Library",
    ];
    for pair in order.windows(2) {
        assert!(y(pair[0]) < y(pair[1]), "{} above {}", pair[0], pair[1]);
    }
    // (the sidebar's own Trash row is under the card: the card has none of its own, TRASH-1)
    assert!(
        exact_rect(&s, "Empty Trash…").is_none(),
        "no Trash row in the card"
    );
    assert!(text_rect(&s, "—").is_some(), "not read yet: a dash");
}

/// AC-ACT-6g: Clear cache… closes the card and asks first; confirming closes the question.
#[test]
fn ac_act_6g_clear_cache_asks_first() {
    use lucidra_app::app::Modal;
    use lucidra_app::storage;
    let mut s = state(false, SIZE);
    let _ = s.update(Message::Activity(Msg::Toggle(Card::Storage)));
    let _ = s.update(Message::Storage(storage::Msg::AskClear));
    assert_eq!((s.card, s.modal), (None, Modal::ClearCache));
    assert!(text_rect(&s, "Clear the thumbnail cache?").is_some());
    let _ = s.update(Message::ClearCacheConfirmed);
    assert_eq!(s.modal, Modal::None);
}

/// AC-ACT-7c: every new string is written in Arabic (not left as the English), and the Arabic
/// pill reads its figures left to right.
#[test]
fn ac_act_7c_arabic_words_and_ltr_figures() {
    let mut s = state(true, SIZE);
    set_run(&mut s, run(0.59, Run::Paused));
    let w = pill::words(&s, lucidra_app::i18n::s());
    assert!(w.contains("الفهرسة"), "{w}");
    assert!(
        w.contains("\u{2066}59%\u{2069}"),
        "the % stays with its number: {w:?}"
    );
    assert_eq!(words::ltr("59"), "\u{2066}59\u{2069}");
    let ar = lucidra_app::i18n::s();
    let en = lucidra_app::i18n::LANGUAGES[0].strings;
    for (key, a) in ar.all() {
        if key.starts_with("act_") || key.starts_with("sto_") {
            let e = en.all().into_iter().find(|(k, _)| *k == key).unwrap().1;
            assert!(
                !a.is_empty()
                    && (a != e
                        || key.ends_with("_few")
                        || key.ends_with("_many")
                        || a.chars().all(|c| !c.is_alphabetic())),
                "{key}: {a}"
            );
        }
    }
}

/// AC-ACT-8a: at rest the model asks for no timer (nothing runs, no toast, no finished run).
#[test]
fn ac_act_8a_idle_asks_for_no_timer() {
    let mut s = state(false, SIZE);
    let _ = s.update(Message::Tick(s.now + Duration::from_secs(5)));
    assert!(!s.activity.needs_beat() && !s.animating());
    s.notify(New::info(What::Copied));
    assert!(s.activity.needs_beat(), "a toast wants the slow beat");
    let _ = s.update(Message::Activity(Msg::Beat(
        Instant::now() + Duration::from_secs(60),
    )));
    assert!(!s.activity.needs_beat());
    let _: PathBuf = PathBuf::new();
}
