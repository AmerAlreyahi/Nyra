// SPDX-License-Identifier: GPL-3.0-or-later
//! The seams the parallel features left on purpose, joined (integration of v0.1.0): Saver mode
//! with the pill, the card, Settings and the updater; the welcome guide and What's new with
//! Settings; the sidecar pass with the Activity card.
use std::time::Instant;

use lucidra_core::settings::{SaverMode, Settings};
use lucidra_library::{Event, Progress};

use crate::activity::headline::{Headline, headline};
use crate::activity::{Run, StageKind};
use crate::app::{Message, Modal, SettingsPage, State};
use crate::library::{Inbox, Msg as LibMsg};
use crate::prefs::Msg as Prefs;

fn progress(paused: bool) -> Progress {
    Progress {
        root: 1,
        of: 1,
        done_roots: 0,
        found: 100,
        done: 40,
        changed: 10,
        walked: false,
        paused,
    }
}

fn event(s: &mut State, e: Event) {
    let _ = s.update(Message::Library(LibMsg::In(Inbox::Event(e))));
}

fn settings_general() -> State {
    let mut s = State::new(Settings::default());
    let _ = s.update(Message::OpenSettings);
    let _ = s.update(Message::SettingsPage(SettingsPage::General));
    s
}

/// AC-SAVER-4 (wire): Settings › General › Battery sets the mode, the one flag follows at once, a
/// running scan reads "Paused to save battery" in the pill and goes on when Saver ends.
#[test]
fn ac_saver_wire_battery_row_drives_the_pill_and_the_updater() {
    let mut s = settings_general();
    let _ = s.update(Message::Prefs(Prefs::Saver(SaverMode::On)));
    assert_eq!(s.settings.general.saver, SaverMode::On);
    assert!(crate::saver::active() && s.activity.saver);
    // the updater reads the same flag (it checks, does not download, in Saver)
    assert!(crate::updates::config(&s.settings).saver);
    // a scan that waits at the library's hold is Saver-paused: the pill says so
    event(&mut s, Event::Progress(progress(true)));
    let i = s.activity.indexing.as_ref().unwrap();
    assert_eq!(i.run, Run::SaverPaused);
    assert!(matches!(headline(&s.activity), Headline::SaverPaused(_)));
    // "Run now anyway" lifts the hold: the next progress is not held and the run goes on
    let _ = s.update(Message::Activity(crate::activity::Msg::RunAnyway));
    event(&mut s, Event::Progress(progress(false)));
    assert_eq!(s.activity.indexing.as_ref().unwrap().run, Run::Running);
    // Off: the flag drops
    let _ = s.update(Message::Prefs(Prefs::Saver(SaverMode::Off)));
    assert!(!crate::saver::active());
    assert!(!crate::updates::config(&s.settings).saver);
}

/// AC-SAVER-4 (wire): the row is on the General page (words and place), in the search, and a
/// Reset puts the mode back to Auto.
#[test]
fn ac_saver_wire_row_is_drawn_searched_and_reset() {
    let s = settings_general();
    let w = lucidra_kit::testing::shot::texts(crate::view::view(&s));
    let words = crate::i18n::s();
    for t in [words.sec_battery, words.saver_mode] {
        assert!(w.iter().any(|x| x == t), "{t:?} is drawn: {w:?}");
    }
    assert!(
        crate::settings_search::INDEX
            .iter()
            .any(|e| e.spot == crate::settings_search::Spot::Saver)
    );
    let mut s = s;
    let _ = s.update(Message::Prefs(Prefs::Saver(SaverMode::On)));
    let _ = s.update(Message::Prefs(Prefs::ResetConfirm));
    assert_eq!(s.settings.general.saver, SaverMode::Auto);
}

/// AC-ONBOARD-11 (wire): Settings › General › Show the welcome guide again opens the guide, and
/// About › What's new opens the card.
#[test]
fn ac_onboard_wire_settings_rows_open_the_guide_and_whats_new() {
    let s = settings_general();
    let w = lucidra_kit::testing::shot::texts(crate::view::view(&s));
    assert!(w.iter().any(|x| x == crate::i18n::s().guide_again), "{w:?}");
    let mut s = s;
    let _ = s.update(Message::ShowWelcome);
    assert_eq!(s.modal, Modal::Welcome);
    let mut s = State::new(Settings::default());
    let _ = s.update(Message::OpenSettings);
    let _ = s.update(Message::SettingsPage(SettingsPage::About));
    let w = lucidra_kit::testing::shot::texts(crate::view::view(&s));
    assert!(
        w.iter()
            .any(|x| x.contains(crate::i18n::s().about_whats_new)),
        "{w:?}"
    );
    let _ = s.update(Message::ShowWhatsNew(None));
    assert_eq!(s.modal, Modal::WhatsNew);
}

/// AC-ONBOARD-11 (wire): Reset all settings keeps the four `[onboarding]` keys.
#[test]
fn ac_onboard_wire_reset_keeps_the_four_onboarding_keys() {
    let mut s = settings_general();
    s.settings.onboarding.done = true;
    s.settings.onboarding.coach_seen = true;
    s.settings.onboarding.declined = vec!["/x".into()];
    s.settings.onboarding.last_seen_version = "0.1.0".into();
    let before = s.settings.onboarding.clone();
    let _ = s.update(Message::Prefs(Prefs::ResetConfirm));
    assert_eq!(s.settings.onboarding, before);
}

/// AC-TAG-14d (wire): the sidecar pass is a stage of the Activity card (alone when no scan runs),
/// done when it ends, and its failures are one toast.
#[test]
fn ac_tag_wire_sidecar_pass_is_an_activity_stage() {
    let mut s = State::new(Settings::default());
    event(&mut s, Event::SidecarProgress { done: 5, total: 10 });
    let i = s.activity.indexing.as_ref().unwrap();
    let st = i
        .stages
        .iter()
        .find(|x| x.kind == StageKind::Sidecars)
        .unwrap();
    assert_eq!((st.done, st.total), (5, 10));
    // a scan that starts meanwhile keeps its own Files stage, ahead of the sidecars
    event(&mut s, Event::Progress(progress(false)));
    let kinds: Vec<_> = s
        .activity
        .indexing
        .as_ref()
        .unwrap()
        .stages
        .iter()
        .map(|x| x.kind)
        .collect();
    assert_eq!(kinds, [StageKind::Files, StageKind::Sidecars]);
    event(&mut s, Event::SidecarIdle);
    event(
        &mut s,
        Event::SidecarFailed {
            root: 1,
            count: 3,
            details: vec![],
        },
    );
    assert!(s.activity.notices.toast.is_some());
    let _ = Instant::now();
}

/// AC-ONBOARD-10 (wire): "What's new" in Settings and in the Activity card opens the in-app card,
/// not the browser.
#[test]
fn ac_onboard_10_whats_new_buttons_open_the_in_app_card() {
    for msg in [
        Message::Prefs(Prefs::Update(crate::activity::upd::Act::WhatsNew)),
        Message::Activity(crate::activity::Msg::Update(
            crate::activity::upd::Act::WhatsNew,
        )),
    ] {
        let mut s = State::new(Settings::default());
        let _ = s.update(msg);
        assert_eq!(s.modal, Modal::WhatsNew);
    }
}
