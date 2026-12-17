// SPDX-License-Identifier: GPL-3.0-or-later
//! docs/specs/onboarding.md, AC-ONBOARD-2..12 and the guards, on the shell's state.
use std::path::{Path, PathBuf};

use lucidra_core::folders::{Found as Detected, Standard};
use lucidra_core::settings::{self, Settings};
use lucidra_library::Cmd;

use super::*;
use crate::onboarding::count::Count;
use crate::onboarding::{Anchor, Msg as G, Step};

fn state() -> State {
    State::new(Settings::default())
}

fn go(s: &mut State, m: G) {
    let _ = s.update(Message::Guide(m));
}

fn step(s: &State) -> Step {
    s.guide.as_ref().expect("the guide is open").step
}

fn detected(name: &str, kind: Standard) -> Detected {
    Detected {
        kind,
        path: PathBuf::from(format!("/home/sara/{name}")),
        shown: format!("~/{name}"),
        ticked: true,
    }
}

/// The guide at step 1 on a first run, the boards' three folders found.
fn first_run() -> State {
    let mut s = state();
    let _ = s.open_guide(true, false);
    go(
        &mut s,
        G::Detected(vec![
            detected("Pictures", Standard::Pictures),
            detected("Videos", Standard::Videos),
            detected("Music", Standard::Music),
        ]),
    );
    s
}

fn next(s: &mut State, times: usize) {
    for _ in 0..times {
        go(s, G::Next);
    }
}

fn dir(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("nyra-guide-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

/// A state that saves to a file in a folder of its own (made from its settings first).
fn saving(s: &mut State, name: &str) -> PathBuf {
    let path = dir(name).join("settings.toml");
    settings::save(&path, &s.settings).unwrap();
    s.saver = Some(Saver::spawn(path.clone(), Duration::from_millis(5), false));
    path
}

fn flush(s: &State) {
    if let Some(saver) = &s.saver {
        saver.flush(Duration::from_secs(2));
    }
}

fn added(s: &State) -> Vec<PathBuf> {
    (s.library.sent_cmds().into_iter())
        .filter_map(|c| match c {
            Cmd::AddRoot(p) => Some(p),
            _ => None,
        })
        .collect()
}

fn texts(s: &State) -> Vec<String> {
    lucidra_kit::testing::shot::texts(crate::view::view(s))
}

fn has(s: &State, words: &str) -> bool {
    texts(s).iter().any(|t| t.contains(words))
}

// ---- AC-ONBOARD-1: when it shows ----

/// AC-ONBOARD-1b: with `done` nothing of the guide is built.
#[test]
fn ac_onboard_1_a_done_profile_builds_nothing() {
    let mut settings = Settings::default();
    settings.onboarding.done = true;
    let s = State::new(settings);
    assert!(s.guide.is_none() && s.news.is_none() && s.tour.is_none());
    assert_eq!(s.modal, Modal::None);
    assert!(!s.onboarding_open());
}

/// AC-ONBOARD-1a: the guide opens at step 1 as a dialog; the first-run draft is on / on / off.
#[test]
fn ac_onboard_1_the_guide_opens_at_step_one() {
    let s = first_run();
    assert_eq!(s.modal, Modal::Welcome);
    assert_eq!(step(&s), Step::Welcome);
    let d = s.guide.as_ref().unwrap().draft;
    assert!(d.categories && d.background && !d.faces && d.update_check);
}

// ---- AC-ONBOARD-2: steps and buttons ----

#[test]
fn ac_onboard_2_next_and_back_move_one_step_and_back_on_step_one_is_inert() {
    let mut s = first_run();
    go(&mut s, G::Back);
    assert_eq!(step(&s), Step::Welcome);
    next(&mut s, 3);
    assert_eq!(step(&s), Step::Look);
    go(&mut s, G::Back);
    assert_eq!(step(&s), Step::Smart);
    next(&mut s, 3);
    assert_eq!(step(&s), Step::Ready);
    // (Next past the last step does nothing; Start closes)
    go(&mut s, G::Next);
    assert_eq!(step(&s), Step::Ready);
}

/// AC-ONBOARD-2, AC-ONBOARD-12: the card says its step in words ("n / 6 · Step name").
#[test]
fn ac_onboard_2_the_header_names_the_step() {
    let mut s = first_run();
    assert!(has(&s, "1 / 6 · Welcome"));
    next(&mut s, 2);
    assert!(has(&s, "3 / 6 · Smart organising"));
    next(&mut s, 3);
    assert!(has(&s, "6 / 6 · Ready"));
    // (Start on the last step, Next elsewhere)
    assert!(has(&s, "Start") && has(&s, "Back"));
}

// ---- AC-ONBOARD-3: folders ----

/// AC-ONBOARD-3a: while the detection runs the list is three skeleton rows, then the folders.
#[test]
fn ac_onboard_3_detection_fills_the_rows() {
    let mut s = state();
    let _ = s.open_guide(true, false);
    assert!(s.guide.as_ref().unwrap().detecting && s.guide.as_ref().unwrap().rows.is_empty());
    go(
        &mut s,
        G::Detected(vec![detected("Pictures", Standard::Pictures)]),
    );
    let g = s.guide.as_ref().unwrap();
    assert!(!g.detecting);
    assert_eq!(g.rows.len(), 1);
    assert!(g.rows[0].ticked && g.rows[0].count == Count::Pending);
}

/// AC-ONBOARD-3b, 3c: a count lands on its row; an answer of an older walk is ignored; a folder
/// that cannot be read is unticked.
#[test]
fn ac_onboard_3_counts_land_on_their_rows() {
    let mut s = first_run();
    let path = PathBuf::from("/home/sara/Pictures");
    go(
        &mut s,
        G::Counted(
            0,
            path.clone(),
            Count::Known {
                n: 2914,
                capped: false,
            },
        ),
    );
    go(
        &mut s,
        G::Counted(
            9,
            PathBuf::from("/home/sara/Videos"),
            Count::Known {
                n: 1,
                capped: false,
            },
        ),
    );
    go(
        &mut s,
        G::Counted(0, PathBuf::from("/home/sara/Music"), Count::Unreadable),
    );
    let rows = &s.guide.as_ref().unwrap().rows;
    assert_eq!(
        rows[0].count,
        Count::Known {
            n: 2914,
            capped: false
        }
    );
    assert_eq!(
        rows[1].count,
        Count::Pending,
        "a stale walk's answer is ignored"
    );
    assert!(
        !rows[2].ticked,
        "a folder that cannot be read shows unticked"
    );
    next(&mut s, 1);
    assert!(has(&s, "2,914 photos") && has(&s, "Can't read this folder"));
}

/// AC-ONBOARD-3d: an added folder is a ticked row; the same folder or one inside another is not
/// listed twice; a press on a row toggles its tick.
#[test]
fn ac_onboard_3_add_folder_and_ticks() {
    let mut s = first_run();
    go(&mut s, G::Added(Some(PathBuf::from("/media/photos"))));
    go(&mut s, G::Added(Some(PathBuf::from("/media/photos"))));
    go(
        &mut s,
        G::Added(Some(PathBuf::from("/home/sara/Pictures/2024"))),
    );
    go(&mut s, G::Added(None));
    let g = s.guide.as_ref().unwrap();
    assert_eq!(g.rows.len(), 4);
    assert!(g.rows[3].ticked);
    go(&mut s, G::Toggle(PathBuf::from("/home/sara/Videos")));
    assert!(!s.guide.as_ref().unwrap().rows[1].ticked);
}

/// AC-ONBOARD-3e: nothing is added before Start; Start adds the ticked folders and no other.
#[test]
fn ac_onboard_3_nothing_is_added_before_start() {
    let mut s = first_run();
    next(&mut s, 1);
    go(&mut s, G::Toggle(PathBuf::from("/home/sara/Videos")));
    go(&mut s, G::Added(Some(PathBuf::from("/media/photos"))));
    next(&mut s, 4);
    assert!(added(&s).is_empty());
    go(&mut s, G::Start);
    assert_eq!(
        added(&s),
        [
            PathBuf::from("/home/sara/Pictures"),
            PathBuf::from("/home/sara/Music"),
            PathBuf::from("/media/photos")
        ]
    );
    assert_eq!(s.settings.onboarding.declined, ["/home/sara/Videos"]);
}

// ---- AC-ONBOARD-4: smart organising ----

/// AC-ONBOARD-4: the faces switch flips only after "Turn on face grouping"; Cancel leaves it off;
/// Next records the three values.
#[test]
fn ac_onboard_4_faces_go_through_the_confirm() {
    let mut s = first_run();
    next(&mut s, 2);
    assert_eq!(step(&s), Step::Smart);
    go(&mut s, G::Faces(true));
    assert!(s.guide.as_ref().unwrap().confirm_faces && !s.guide.as_ref().unwrap().draft.faces);
    assert!(has(&s, "Group photos by face?"));
    go(&mut s, G::FacesCancelled);
    assert!(!s.guide.as_ref().unwrap().draft.faces && !s.guide.as_ref().unwrap().confirm_faces);
    go(&mut s, G::Faces(true));
    go(&mut s, G::FacesConfirmed);
    assert!(s.guide.as_ref().unwrap().draft.faces);
    go(&mut s, G::Background(false));
    assert!(!s.settings.smart.faces, "nothing is taken until Next");
    go(&mut s, G::Next);
    assert!(s.settings.smart.faces && !s.settings.smart.background && s.settings.smart.categories);
    // (turning it off needs no confirm)
    go(&mut s, G::Back);
    go(&mut s, G::Faces(false));
    assert!(!s.guide.as_ref().unwrap().draft.faces);
}

/// AC-ONBOARD-4: the categories row says its one-time download.
#[test]
fn ac_onboard_4_the_categories_row_says_the_download() {
    let mut s = first_run();
    next(&mut s, 2);
    assert!(has(&s, "Downloads 32 MB once."));
}

// ---- AC-ONBOARD-5: look ----

/// AC-ONBOARD-5: a click applies live (a dark theme sets mode Dark); the file keeps the look until
/// the guide closes, whatever else is saved meanwhile; Skip keeps the shown look.
#[test]
fn ac_onboard_5_a_preview_is_live_and_not_saved_until_the_guide_closes() {
    let mut s = first_run();
    let path = saving(&mut s, "look");
    let before = std::fs::read_to_string(&path).unwrap();
    next(&mut s, 3);
    assert_eq!(step(&s), Step::Look);
    go(&mut s, G::Theme("amethyst"));
    assert_eq!(s.theme().id, "amethyst");
    assert_eq!(s.settings.appearance.dark_theme, "amethyst");
    go(&mut s, G::Glass(lucidra_core::settings::GlassStyle::Smoked));
    assert_eq!(
        s.settings.appearance.glass,
        Some(lucidra_core::settings::GlassStyle::Smoked)
    );
    // (something else is saved meanwhile: a window move)
    s.settings.window.x = Some(40);
    s.remember();
    flush(&s);
    let during = std::fs::read_to_string(&path).unwrap();
    assert!(during.contains("x = 40"));
    assert!(
        !during.contains("amethyst") && !during.contains("smoked"),
        "{during}"
    );
    let _ = before;
    // Skip keeps what is shown
    go(&mut s, G::Skip);
    flush(&s);
    let after = std::fs::read_to_string(&path).unwrap();
    assert!(after.contains("amethyst") && after.contains("smoked"));
}

/// AC-ONBOARD-5: a light theme sets mode Light; ← / → walk the eight previews, light group first,
/// and mirror in a right-to-left view; Enter elsewhere is Next.
#[test]
fn ac_onboard_5_arrows_walk_the_previews() {
    let mut s = first_run();
    next(&mut s, 3);
    go(&mut s, G::Theme("sandstone"));
    assert_eq!(
        s.settings.appearance.mode,
        lucidra_core::settings::ThemeMode::Light
    );
    assert_eq!(s.settings.appearance.light_theme, "sandstone");
    go(&mut s, G::Arrow(-1));
    assert_eq!(s.theme().id, "daylight");
    go(&mut s, G::Arrow(-1));
    assert_eq!(s.theme().id, "daylight", "the first preview is the end");
    go(&mut s, G::Arrow(1));
    go(&mut s, G::Arrow(1));
    // (the light group first: after Sandstone the first dark theme, Sapphire)
    assert_eq!(s.theme().id, "sapphire");
    // (right to left: → goes back)
    s.settings.appearance.language = "ar".into();
    go(&mut s, G::Arrow(1));
    assert_eq!(s.theme().id, "sandstone");
    // (on any other step the arrows do nothing)
    go(&mut s, G::Next);
    go(&mut s, G::Arrow(1));
    assert_eq!(s.theme().id, "sandstone");
}

// ---- AC-ONBOARD-6: updates and privacy ----

/// AC-ONBOARD-6: the switch is the update setting (taken at Next); the model row shows only while
/// Smart categories is on in the draft.
#[test]
fn ac_onboard_6_the_update_switch_and_the_model_row() {
    let mut s = first_run();
    next(&mut s, 4);
    assert_eq!(step(&s), Step::Updates);
    assert!(has(&s, "Smart categories model"));
    go(&mut s, G::UpdateCheck(false));
    assert!(s.settings.general.update_check);
    go(&mut s, G::Next);
    assert!(!s.settings.general.update_check);
    go(&mut s, G::Back);
    go(&mut s, G::Back);
    go(&mut s, G::Back);
    go(&mut s, G::Categories(false));
    next(&mut s, 2);
    assert!(!has(&s, "Smart categories model"));
}

/// AC-ONBOARD-6: the link applies as Skip, then opens Settings › Network & privacy.
#[test]
fn ac_onboard_6_the_link_ends_the_guide_and_opens_settings() {
    let mut s = first_run();
    next(&mut s, 4);
    go(&mut s, G::NetworkLink);
    assert!(s.guide.is_none());
    assert!(s.settings.onboarding.done);
    assert_eq!(s.modal, Modal::Settings(SettingsPage::Network));
}

// ---- AC-ONBOARD-7: skip ----

/// AC-ONBOARD-7: Skip or Esc at any step closes the guide, keeps every choice made so far
/// including the current step's, adds folders only if step 2 was shown, sets `done`.
#[test]
fn ac_onboard_7_skip_keeps_choices_and_closes() {
    // on step 1 nothing was seen: no folders, the rest as it is
    let mut s = first_run();
    go(&mut s, G::Skip);
    assert!(s.guide.is_none() && s.modal == Modal::None);
    assert!(s.settings.onboarding.done);
    assert_eq!(s.settings.onboarding.last_seen_version, VERSION);
    assert!(added(&s).is_empty());
    assert!(
        !s.settings.smart.background,
        "step 3 never shown: left as it is"
    );

    // on step 3 with a change: the step's own choice counts, the folders of step 2 too
    let mut s = first_run();
    next(&mut s, 2);
    go(&mut s, G::Background(true));
    go(&mut s, G::Categories(false));
    go(&mut s, G::Skip);
    assert!(s.settings.smart.background && !s.settings.smart.categories);
    assert_eq!(added(&s).len(), 3);
}

/// AC-ONBOARD-7, AC-ONBOARD-12: Esc is Skip; on the last step it is Start.
#[test]
fn ac_onboard_7_escape_is_skip() {
    let mut s = first_run();
    let _ = s.update(Message::Escape);
    assert!(s.guide.is_none() && s.settings.onboarding.done);
    let mut s = first_run();
    next(&mut s, 5);
    let _ = s.update(Message::Escape);
    assert!(s.guide.is_none() && s.settings.onboarding.done);
}

/// AC-ONBOARD-12: Esc in the faces confirm cancels it only; Enter is Next (Start on step 6).
#[test]
fn ac_onboard_12_escape_in_the_confirm_and_enter() {
    let mut s = first_run();
    next(&mut s, 2);
    go(&mut s, G::Faces(true));
    let _ = s.update(Message::Escape);
    assert!(s.guide.is_some() && !s.guide.as_ref().unwrap().confirm_faces);
    go(&mut s, G::Enter);
    assert_eq!(step(&s), Step::Look);
    next(&mut s, 2);
    go(&mut s, G::Enter);
    assert!(s.guide.is_none() && s.settings.onboarding.done);
}

/// AC-ONBOARD-12: while the guide is open no other dialog or page opens under it.
#[test]
fn ac_onboard_12_the_guide_traps_the_keyboard() {
    let mut s = first_run();
    for m in [
        Message::OpenSettings,
        Message::ToggleShortcuts,
        Message::FocusSearch,
        Message::Go(Route::Music),
    ] {
        let _ = s.update(m);
        assert_eq!(s.modal, Modal::Welcome);
    }
    assert_eq!(s.route(), Route::Timeline);
}

// ---- AC-ONBOARD-8: reopen ----

/// AC-ONBOARD-8: "Show the welcome guide again" closes Settings and opens step 1 with the current
/// settings, not the defaults; the library's folders are ticked and locked; finishing shows no
/// coach mark and removes no folder.
#[test]
fn ac_onboard_8_reopen_is_prefilled_and_removes_nothing() {
    let mut settings = Settings::default();
    settings.onboarding.done = true;
    settings.smart.background = false;
    settings.smart.categories = false;
    settings.general.update_check = false;
    let mut s = State::new(settings);
    let _ = s.update(Message::OpenSettings);
    assert!(matches!(s.modal, Modal::Settings(_)));
    let _ = s.update(Message::ShowWelcome);
    assert_eq!(s.modal, Modal::Welcome);
    assert_eq!(step(&s), Step::Welcome);
    let g = s.guide.as_ref().unwrap();
    assert!(!g.draft.categories && !g.draft.background && !g.draft.faces && !g.draft.update_check);
    assert!(g.reopened);
    go(
        &mut s,
        G::Detected(vec![detected("Pictures", Standard::Pictures)]),
    );
    next(&mut s, 5);
    go(&mut s, G::Start);
    assert!(
        s.guide.is_none() && s.tour.is_none(),
        "no coach mark after a reopen"
    );
    assert!(
        !s.library
            .sent_cmds()
            .iter()
            .any(|c| matches!(c, Cmd::RemoveRoot(_)))
    );
    // (nothing changed: the drafts were the settings)
    assert!(!s.settings.smart.categories && !s.settings.general.update_check);
}

// ---- AC-ONBOARD-9: coach mark and tour ----

fn rect(x: f32, y: f32) -> iced::Rectangle {
    iced::Rectangle::new(iced::Point::new(x, y), iced::Size::new(40.0, 20.0))
}

fn found_all() -> Vec<(Anchor, iced::Rectangle)> {
    Anchor::ALL
        .iter()
        .map(|a| (*a, rect(100.0, 100.0)))
        .collect()
}

/// AC-ONBOARD-9a: after Start the coach mark (the pill alone) begins; Got it sets `coach_seen`.
#[test]
fn ac_onboard_9_the_coach_mark_after_start() {
    let mut s = first_run();
    go(&mut s, G::Skip);
    assert!(
        s.tour.as_ref().is_some_and(|t| t.coach),
        "the coach mark begins"
    );
    go(&mut s, G::Anchors(found_all()));
    let t = s.tour.as_ref().unwrap();
    assert_eq!(t.marks, [Anchor::Pill]);
    assert!(!s.settings.onboarding.coach_seen);
    go(&mut s, G::TourEnd);
    assert!(s.tour.is_none() && s.settings.onboarding.coach_seen);
    // (seen once: the next guide's Start shows none)
    let _ = s.open_guide(false, false);
    go(&mut s, G::Skip);
    assert!(s.tour.is_none());
}

/// AC-ONBOARD-9a: with no pill on screen the coach mark has nothing to point at: nothing shows and
/// it is not marked seen.
#[test]
fn ac_onboard_9_a_coach_mark_without_a_target_shows_nothing() {
    let mut s = first_run();
    go(&mut s, G::Skip);
    let mut found = found_all();
    found.retain(|(a, _)| *a != Anchor::Pill);
    go(&mut s, G::Anchors(found));
    assert!(s.tour.is_none() && !s.settings.onboarding.coach_seen);
}

/// AC-ONBOARD-9b: Take the tour: the marks in order, "n of m", Next, Back (from 2), Got it on the
/// last; Enter is Next; Esc is Skip tour; the end sets `coach_seen`.
#[test]
fn ac_onboard_9_the_tour_walks_its_marks() {
    let mut s = first_run();
    next(&mut s, 5);
    go(&mut s, G::TakeTour);
    assert!(s.settings.onboarding.done && s.guide.is_none());
    assert!(s.tour.as_ref().is_some_and(|t| !t.coach));
    let mut found = found_all();
    found.retain(|(a, _)| *a != Anchor::Rail);
    go(&mut s, G::Anchors(found));
    assert_eq!(s.tour.as_ref().unwrap().count(), (1, 5));
    assert!(has(&s, "1 of 5"));
    go(&mut s, G::Enter);
    go(&mut s, G::TourBack);
    go(&mut s, G::TourBack);
    assert_eq!(s.tour.as_ref().unwrap().at, 0);
    go(&mut s, G::TourNext);
    go(&mut s, G::TourNext);
    assert_eq!(s.tour.as_ref().unwrap().current(), Some(Anchor::Sidebar));
    // (the tour ran on the Timeline, and the keys under it do nothing)
    assert_eq!(s.route(), Route::Timeline);
    go(&mut s, G::TourNext);
    go(&mut s, G::TourNext);
    assert!(has(&s, "Got it"));
    go(&mut s, G::TourNext);
    assert!(s.tour.is_none() && s.settings.onboarding.coach_seen);
    // Esc in the tour: Skip tour
    let mut s = first_run();
    go(&mut s, G::TakeTour);
    go(&mut s, G::Anchors(found_all()));
    let _ = s.update(Message::Escape);
    assert!(s.tour.is_none() && s.settings.onboarding.coach_seen);
}

/// AC-ONBOARD-9b: Take the tour from a reopened guide still starts the tour.
#[test]
fn ac_onboard_9_a_reopened_guide_can_still_start_the_tour() {
    let mut s = state();
    let _ = s.update(Message::ShowWelcome);
    go(&mut s, G::TakeTour);
    assert!(s.tour.is_some());
}

// ---- AC-ONBOARD-10: What's new ----

/// AC-ONBOARD-10: from an update it says "Updated" and the versions; from About or Activity the
/// version alone; Continue (or Esc) closes it and sets `last_seen_version`.
#[test]
fn ac_onboard_10_whats_new_opens_and_closes() {
    let mut s = state();
    let _ = s.update(Message::ShowWhatsNew(Some("0.0.9".into())));
    assert_eq!(s.modal, Modal::WhatsNew);
    assert!(has(&s, "Updated") && has(&s, &format!("0.0.9 → {VERSION}")));
    assert!(
        has(&s, "What's new in Nyra 0.1")
            && has(&s, "Smart categories")
            && has(&s, "Updates itself")
    );
    go(&mut s, G::Continue);
    assert_eq!(s.modal, Modal::None);
    assert_eq!(s.settings.onboarding.last_seen_version, VERSION);

    let mut s = state();
    let _ = s.update(Message::ShowWhatsNew(None));
    assert!(!has(&s, "Updated") && has(&s, &format!("Nyra {VERSION}")));
    let _ = s.update(Message::Escape);
    assert_eq!(s.modal, Modal::None);
    assert_eq!(s.settings.onboarding.last_seen_version, VERSION);
}

// ---- AC-ONBOARD-11: light and fast ----

/// AC-ONBOARD-11b: while the guide waits nothing runs: no frame clock is wanted once its entrance
/// is over.
#[test]
fn ac_onboard_11_an_open_guide_idles() {
    let mut s = first_run();
    next(&mut s, 3);
    let later = Instant::now() + Duration::from_secs(5);
    let _ = s.update(Message::Tick(later));
    assert!(
        !s.animating(),
        "the guide asks for no frames while it waits"
    );
}

// ---- guards ----

/// Guard 1 (`ac_onboard_guard_nothing_until_next`): drive the guide to step 5 changing every
/// control, then drop the app: the settings file's bytes and the library's folders are unchanged.
#[test]
fn ac_onboard_guard_nothing_until_next() {
    let mut s = first_run();
    let path = saving(&mut s, "guard1");
    let before = std::fs::read(&path).unwrap();
    go(&mut s, G::Toggle(PathBuf::from("/home/sara/Videos")));
    next(&mut s, 1);
    go(&mut s, G::Toggle(PathBuf::from("/home/sara/Videos")));
    go(&mut s, G::Added(Some(PathBuf::from("/media/photos"))));
    next(&mut s, 1);
    go(&mut s, G::Categories(false));
    go(&mut s, G::Background(false));
    go(&mut s, G::Faces(true));
    go(&mut s, G::FacesConfirmed);
    next(&mut s, 1);
    go(&mut s, G::Theme("emerald"));
    go(&mut s, G::Glass(lucidra_core::settings::GlassStyle::Liquid));
    next(&mut s, 1);
    go(&mut s, G::UpdateCheck(false));
    assert_eq!(step(&s), Step::Updates);
    // (the app quits: what is pending is written, as on exit)
    s.remember();
    flush(&s);
    drop(s);
    assert_eq!(std::fs::read(&path).unwrap(), before);
}

/// Guard 2 (`ac_onboard_guard_no_network`): the guide, the tour and What's new hold no network
/// code; the one network action is the user's Full changelog, through the app's single link.
#[test]
fn ac_onboard_guard_no_network() {
    fn read_all(dir: &Path, out: &mut String) {
        for e in std::fs::read_dir(dir).unwrap().flatten() {
            let p = e.path();
            if p.is_dir() {
                read_all(&p, out);
            } else if p.extension().is_some_and(|x| x == "rs")
                && !p.to_string_lossy().ends_with("_tests.rs")
            {
                out.push_str(&std::fs::read_to_string(&p).unwrap());
            }
        }
    }
    let mut src = String::new();
    for d in ["src/onboarding", "src/view/onboarding"] {
        read_all(Path::new(d), &mut src);
    }
    src.push_str(&std::fs::read_to_string("src/app/guide.rs").unwrap());
    for word in [
        "reqwest",
        "ureq",
        "TcpStream",
        "http::",
        "fetch(",
        "open_url",
    ] {
        assert!(
            !src.contains(word),
            "the guide must make no network call: {word}"
        );
    }
    // (only Full changelog opens a link, and only the release page)
    assert_eq!(src.matches("Message::OpenLink(").count(), 1);
}

/// Guard 4 (`ac_onboard_guard_one_confirm`): the faces confirm is one function; the guide builds no
/// second confirm card.
#[test]
fn ac_onboard_guard_one_confirm() {
    let mut cards = 0;
    for e in std::fs::read_dir("src/view/onboarding").unwrap().flatten() {
        let src = std::fs::read_to_string(e.path()).unwrap();
        cards += src.matches("s.faces_ask_a").count();
    }
    assert_eq!(cards, 1, "one confirm card builder");
}
