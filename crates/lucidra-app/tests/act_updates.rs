// SPDX-License-Identifier: GPL-3.0-or-later
//! ACT part 2, the updater in the Activity card (docs/specs/activity-and-storage.md AC-ACT-4) and
//! in Settings › General › Updates (AC-SET2-4): what the pill, the card, the toast and the row say
//! for each updater state, and what the buttons do. The criterion is in each test's name.
mod common;

use common::act::{SIZE, error, run, set_run, settle, state};
use lucidra_app::activity::notices::{Severity, What};
use lucidra_app::activity::upd::{Act, Why};
use lucidra_app::activity::{Card, Headline, Msg, Run, Update, headline};
use lucidra_app::app::{Message, State};
use lucidra_app::prefs::UpdateRow;
use lucidra_app::updates::{Msg as UMsg, Outcome, Restart};
use lucidra_update::Status;

/// The first drawn text that contains `word`, the left-to-right marks taken out (checked by the
/// ACT guards), and its place.
fn find(s: &State, word: &str, exact: bool) -> Option<iced::Rectangle> {
    lucidra_kit::testing::shot::texts_at(lucidra_app::view::view(s), s.window_size)
        .into_iter()
        .map(|(r, t)| (r, t.replace(['\u{2066}', '\u{2069}'], "")))
        .find(|(_, t)| match exact {
            true => t == word,
            false => t.contains(word),
        })
        .map(|(r, _)| r)
}

fn text_rect(s: &State, word: &str) -> Option<iced::Rectangle> {
    find(s, word, false)
}

fn exact_rect(s: &State, word: &str) -> Option<iced::Rectangle> {
    find(s, word, true)
}

fn found(s: &mut State, status: Status) {
    let m = UMsg::Checked(Box::new(Outcome {
        status,
        updated: false,
        checked: 0,
    }));
    let _ = s.update(Message::Updates(m));
    settle(s);
}

fn ready(announce: bool) -> Status {
    Status::Ready {
        version: "0.2.0".into(),
        notes: String::new(),
        announce,
    }
}

fn open(s: &mut State) {
    let _ = s.update(Message::Activity(Msg::Toggle(Card::Activity)));
    settle(s);
}

fn downloading(paused: bool) -> Update {
    Update::Downloading {
        version: "0.2.0".into(),
        got: 38_000_000,
        total: 90_000_000,
        paused,
        eta: Some(std::time::Duration::from_secs(50)),
    }
}

/// AC-ACT-1b: the pill's order with an update: Error > UpdateReady > SaverPaused > Downloading >
/// Indexing.
#[test]
fn ac_act_1b_updates_take_their_place_in_the_pill_order() {
    let mut s = state(false, SIZE);
    set_run(&mut s, run(0.59, Run::Running));
    s.activity.update = downloading(false);
    assert!(matches!(headline(&s.activity), Headline::Downloading(x) if (x - 0.42).abs() < 0.01));
    s.activity.indexing.as_mut().unwrap().run = Run::SaverPaused;
    assert!(matches!(headline(&s.activity), Headline::SaverPaused(_)));
    s.activity.update = Update::Ready {
        version: "0.2.0".into(),
    };
    assert_eq!(headline(&s.activity), Headline::UpdateReady);
    error(&mut s);
    assert!(matches!(headline(&s.activity), Headline::Error(1)));
}

/// AC-ACT-4a: the downloading section says what, how far and how long, with Pause; Pause turns
/// into Resume, and "Release notes" is there.
#[test]
fn ac_act_4a_the_card_shows_the_download_with_pause_and_resume() {
    let mut s = state(false, SIZE);
    s.activity.update = downloading(false);
    s.updates.phase = downloading(false);
    open(&mut s);
    for w in [
        "Downloading Nyra 0.2.0",
        "42%",
        "38 of 90 MB",
        "About 1 min left",
        "Pause",
        "Release notes",
        "keeps working while it downloads",
    ] {
        assert!(text_rect(&s, w).is_some(), "{w}");
    }
    let _ = s.update(Message::Activity(Msg::Update(Act::Pause)));
    assert!(matches!(
        s.updates.phase,
        Update::Downloading { paused: true, .. }
    ));
    assert!(text_rect(&s, "Resume").is_some(), "Pause became Resume");
    assert!(text_rect(&s, "Pause").is_none());
}

/// AC-ACT-4b: a ready update's section, above Indexing when both exist, with Restart now (R1).
#[test]
fn ac_act_4b_the_ready_section_sits_above_indexing() {
    let mut s = state(false, SIZE);
    set_run(&mut s, run(0.59, Run::Running));
    found(&mut s, ready(true));
    open(&mut s);
    for w in [
        "Nyra 0.2.0 is ready",
        "Restart to finish updating",
        "Restart now",
        "What's new",
        "Later",
    ] {
        assert!(text_rect(&s, w).is_some(), "{w}");
    }
    let (ready_y, index_y) = (
        exact_rect(&s, "Nyra 0.2.0 is ready").map(|r| r.y),
        exact_rect(&s, "Indexing").map(|r| r.y),
    );
    assert!(ready_y < index_y, "{ready_y:?} above {index_y:?}");
}

/// AC-ACT-4c: the ready toast shows once per version, is the notice's own (in the history too),
/// waits while a slideshow covers the window, and Later hides it for the session while the pill
/// stays "Update".
#[test]
fn ac_act_4c_the_ready_toast_is_once_and_later_hides_it() {
    let mut s = state(false, SIZE);
    found(&mut s, ready(true));
    assert!(text_rect(&s, "Restart now").is_some(), "the toast is up");
    assert_eq!(s.activity.notices.len(), 1, "and in the history");
    // (a slideshow covers the window: it waits, and shows when it ends)
    s.viewer.slideshow.active = true;
    settle(&mut s);
    assert!(
        text_rect(&s, "Restart now").is_none(),
        "not over a slideshow"
    );
    s.viewer.slideshow.active = false;
    settle(&mut s);
    assert!(text_rect(&s, "Restart now").is_some(), "back when it ends");
    let _ = s.update(Message::Activity(Msg::Update(Act::Later)));
    settle(&mut s);
    settle(&mut s);
    assert!(text_rect(&s, "Restart now").is_none(), "Later hides it");
    assert_eq!(
        headline(&s.activity),
        Headline::UpdateReady,
        "the pill stays"
    );
    // (the updater says it was announced: nothing comes back)
    found(&mut s, ready(false));
    assert!(text_rect(&s, "Restart now").is_none());
    assert_eq!(s.activity.notices.len(), 1);
}

/// AC-ACT-4d: Restart now closes the card and the toast and, with nothing staged by a real
/// updater, changes nothing else (the apply and the relaunch are the updater's thread).
#[test]
fn ac_act_4d_restart_now_closes_the_card_and_the_toast() {
    let mut s = state(false, SIZE);
    found(&mut s, ready(true));
    open(&mut s);
    let _ = s.update(Message::Activity(Msg::Update(Act::Restart)));
    settle(&mut s);
    assert!(s.card.is_none());
    assert!(s.activity.notices.toast.is_none());
}

/// AC-ACT-4f: the other states are one line with at most one action.
#[test]
fn ac_act_4f_the_other_states_are_one_plain_line() {
    let cases = [
        (Status::Offline, "Couldn't check · offline", "Check now"),
        (
            Status::Unmanaged {
                version: "0.2.0".into(),
            },
            "Updates come from your package manager",
            "",
        ),
    ];
    for (status, line, button) in cases {
        let mut s = state(false, SIZE);
        set_run(&mut s, run(0.59, Run::Running));
        found(&mut s, status);
        open(&mut s);
        assert!(text_rect(&s, line).is_some(), "{line}");
        if !button.is_empty() {
            assert!(text_rect(&s, button).is_some(), "{button}");
        }
    }
    let mut s = state(false, SIZE);
    s.activity.update = Update::Available {
        version: "0.2.0".into(),
        mb: 90,
        why: Why::SwitchOff,
    };
    set_run(&mut s, run(0.59, Run::Running));
    open(&mut s);
    assert!(text_rect(&s, "Nyra 0.2.0 is available").is_some());
    assert!(text_rect(&s, "Download (90 MB)").is_some());
}

/// AC-ACT-4f: an update that failed is an Error in the pill and "Update failed · Retry" in the
/// card; it goes when the update goes well.
#[test]
fn ac_act_4f_a_failed_update_is_an_error_until_it_goes_well() {
    let mut s = state(false, SIZE);
    found(&mut s, ready(false));
    let _ = s.update(Message::Updates(UMsg::Restarted(Restart::Failed)));
    settle(&mut s);
    assert_eq!(s.activity.update, Update::Failed);
    assert!(matches!(headline(&s.activity), Headline::Error(1)));
    assert!(
        s.activity
            .notices
            .iter()
            .any(|n| n.what == What::UpdateFailed && n.severity == Severity::Error)
    );
    open(&mut s);
    assert!(text_rect(&s, "Update failed").is_some());
    assert!(text_rect(&s, "Retry").is_some());
    found(&mut s, ready(false));
    assert_eq!(
        headline(&s.activity),
        Headline::UpdateReady,
        "the error is gone"
    );
}

/// AC-ACT-5e: with nothing else to say the card ends with "Nyra 0.1.0 · No updates" and Check now.
#[test]
fn ac_act_5e_the_empty_card_has_the_update_line_and_check_now() {
    let mut s = state(false, SIZE);
    open(&mut s);
    assert!(text_rect(&s, "No updates").is_some());
    assert!(text_rect(&s, "Check now").is_some());
}

/// AC-SET2-4: Settings' row follows the updater, and its buttons are the card's.
#[test]
fn ac_set2_4_the_settings_row_follows_the_updater() {
    let mut s = state(false, SIZE);
    found(&mut s, ready(true));
    assert_eq!(
        s.prefs.update_row,
        UpdateRow::Ready {
            version: "0.2.0".into()
        }
    );
    found(&mut s, Status::Offline);
    assert_eq!(s.prefs.update_row, UpdateRow::Offline);
    s.updates.phase = downloading(false);
    let _ = s.update(Message::Prefs(lucidra_app::prefs::Msg::Update(Act::Pause)));
    assert!(matches!(s.prefs.update_row, UpdateRow::Downloading { .. }));
    assert!(matches!(
        s.updates.phase,
        Update::Downloading { paused: true, .. }
    ));
}
