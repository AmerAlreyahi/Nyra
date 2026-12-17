// SPDX-License-Identifier: GPL-3.0-or-later
//! ACT (docs/specs/activity-and-storage.md): what the pill's and the cards' messages ask of the
//! library and Settings, and how the library's events reach the model.
use lucidra_library::{Cmd, Event, Progress, RootState};

use super::*;
use crate::activity::notices::{Action, Key};
use crate::activity::{Card, Msg, Run};
use crate::library::{Inbox, Msg as LibMsg};

fn event(s: &mut State, e: Event) {
    let _ = s.update(Message::Library(LibMsg::In(Inbox::Event(e))));
}

fn progress(changed: u64) -> Progress {
    Progress {
        root: 1,
        of: 1,
        done_roots: 0,
        found: 100,
        done: 40,
        changed,
        walked: false,
        paused: false,
    }
}

fn running() -> State {
    let mut s = State::new(Settings::default());
    event(&mut s, Event::Progress(progress(0)));
    s
}

/// AC-ACT-3c: Pause, Resume and Stop reach the library and turn the section grey, back, and away.
#[test]
fn ac_act_3c_pause_resume_stop_reach_the_library() {
    let mut s = running();
    let _ = s.update(Message::Activity(Msg::Pause));
    assert_eq!(s.activity.indexing.as_ref().unwrap().run, Run::Paused);
    let _ = s.update(Message::Activity(Msg::Resume));
    assert_eq!(s.activity.indexing.as_ref().unwrap().run, Run::Running);
    let _ = s.update(Message::Activity(Msg::Stop));
    assert!(s.activity.indexing.is_none());
    assert_eq!(
        s.library.sent_cmds(),
        vec![Cmd::Pause, Cmd::Resume, Cmd::Cancel]
    );
}

/// AC-ACT-3e: "Run now anyway" lets the held run go (the library is told to resume and to lift
/// Saver mode's hold: one gate, `lucidra_library::gate`).
#[test]
fn ac_act_3e_run_now_anyway_resumes() {
    let mut s = running();
    s.activity.set_saver(true);
    let _ = s.update(Message::Activity(Msg::RunAnyway));
    assert_eq!(s.activity.indexing.as_ref().unwrap().run, Run::Running);
    assert_eq!(s.library.sent_cmds(), vec![Cmd::Resume, Cmd::Hold(0)]);
}

/// AC-ACT-3f: a write failure stops the run with an Error notice; Try again answers it and scans
/// every folder again (unchanged files are only marked seen: it continues where it stopped).
#[test]
fn ac_act_3f_write_failure_then_try_again() {
    let mut s = running();
    event(&mut s, Event::WriteFailed("disk full".into()));
    event(&mut s, Event::Idle);
    assert!(matches!(
        crate::activity::headline(&s.activity),
        crate::activity::Headline::Error(1)
    ));
    let id = s.activity.notices.banner().unwrap().id;
    let _ = s.update(Message::Activity(Msg::Act(id)));
    assert!(s.activity.indexing.is_none() && s.activity.notices.is_empty());
    assert_eq!(s.library.sent_cmds(), vec![Cmd::Rescan(None)]);
}

/// AC-ACT-3g: a run that did work ends in "done" and goes after five seconds by the slow beat.
#[test]
fn ac_act_3g_done_goes_by_the_beat() {
    let mut s = State::new(Settings::default());
    event(&mut s, Event::Progress(progress(5)));
    event(&mut s, Event::Idle);
    assert!(matches!(
        s.activity.indexing.as_ref().unwrap().run,
        Run::Done { .. }
    ));
    assert!(s.activity.needs_beat());
    let _ = s.update(Message::Activity(Msg::Beat(
        s.now + crate::activity::feed::DONE_FOR,
    )));
    assert!(s.activity.indexing.is_none() && !s.activity.needs_beat());
}

/// AC-ACT-5a: a root that goes offline raises its notice; its Show opens Settings › Library.
#[test]
fn ac_act_5a_offline_root_notice_and_show() {
    let mut s = State::new(Settings::default());
    event(&mut s, Event::Roots(vec![(9, RootState::Offline)]));
    let n = s.activity.notices.banner().expect("a banner").clone();
    assert_eq!(n.key, Some(Key::DriveOffline(9)));
    assert_eq!(n.action, Some(Action::Show(9)));
    let _ = s.update(Message::Activity(Msg::Act(n.id)));
    assert_eq!(s.modal, Modal::Settings(SettingsPage::Library));
    event(&mut s, Event::Roots(vec![(9, RootState::Online)]));
    assert!(
        s.activity.notices.is_empty(),
        "back: the entry and the banner go"
    );
}

/// AC-ACT-5b: unreadable files raise a warning whose Details opens the list in the card.
#[test]
fn ac_act_5b_unreadable_details_open_the_list() {
    let mut s = State::new(Settings::default());
    event(
        &mut s,
        Event::Unreadable {
            root: 1,
            count: 3,
            sample: vec!["/a/x.jpg".into(), "/a/y.jpg".into()],
        },
    );
    let id = s.activity.notices.banner().unwrap().id;
    let _ = s.update(Message::Activity(Msg::Act(id)));
    assert_eq!(s.card, Some(Card::Activity));
    assert_eq!(s.activity.notices.expanded, Some(id));
    event(
        &mut s,
        Event::Unreadable {
            root: 1,
            count: 0,
            sample: vec![],
        },
    );
    assert!(s.activity.notices.is_empty());
}

/// AC-ACT-2b: Esc closes the card; a dialog over it takes the Esc first.
#[test]
fn ac_act_2b_escape_closes_the_card_unless_a_dialog_is_open() {
    let mut s = State::new(Settings::default());
    let _ = s.update(Message::Activity(Msg::Toggle(Card::Storage)));
    let _ = s.update(Message::Escape);
    assert_eq!(s.card, None);
    let _ = s.update(Message::Activity(Msg::Toggle(Card::Activity)));
    let _ = s.update(Message::OpenSettings);
    let _ = s.update(Message::Escape);
    assert_eq!(
        s.card,
        Some(Card::Activity),
        "the dialog's Esc is not the card's"
    );
}

/// AC-ACT-3g: closing the card on a finished run clears it (nothing left to announce).
#[test]
fn ac_act_3g_closing_the_card_clears_done() {
    let mut s = State::new(Settings::default());
    event(&mut s, Event::Progress(progress(5)));
    event(&mut s, Event::Idle);
    let _ = s.update(Message::Activity(Msg::Toggle(Card::Activity)));
    let _ = s.update(Message::Activity(Msg::Close));
    assert!(s.activity.indexing.is_none());
}
