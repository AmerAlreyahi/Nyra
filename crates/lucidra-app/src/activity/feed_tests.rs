// SPDX-License-Identifier: GPL-3.0-or-later
//! ADR 0027 §4-6: how scan events become the model.
use std::path::PathBuf;
use std::time::{Duration, Instant};

use lucidra_library::catalog::Dir;
use lucidra_library::db::Root;

use super::*;
use crate::activity::headline::{Headline, headline};

fn progress(of: usize, done_roots: usize, found: u64, done: u64, changed: u64) -> Progress {
    Progress {
        root: 1,
        of,
        done_roots,
        found,
        done,
        changed,
        walked: false,
        paused: false,
    }
}

/// AC-ACT-1d: the overall share is the Files stage across every folder of the round and never
/// goes down inside a run, even when a later folder finds more files.
#[test]
fn ac_act_1d_share_never_goes_down_within_a_run() {
    let t = Instant::now();
    let mut a = Activity::default();
    a.on_progress(&progress(2, 0, 100, 80, 0), t);
    let first = a.indexing.as_ref().unwrap().share;
    assert!((first - 0.4).abs() < 1e-3, "{first}");
    a.on_progress(&progress(2, 1, 10, 0, 0), t);
    assert!(
        (a.indexing.as_ref().unwrap().share - first).abs() < 1e-3
            || a.indexing.as_ref().unwrap().share >= first
    );
    a.on_progress(&progress(2, 1, 10, 0, 0), t);
    assert!(a.indexing.as_ref().unwrap().share >= first);
    assert_eq!(a.indexing.as_ref().unwrap().folders, (2, 2));
}

/// AC-ACT-3a: "N of M organised" is the smallest `done` of the stages over the Files total.
#[test]
fn ac_act_3a_organised_is_the_least_finished_stage() {
    let t = Instant::now();
    let mut a = Activity::default();
    a.on_progress(&progress(1, 0, 3470, 2051, 0), t);
    assert_eq!(a.indexing.as_ref().unwrap().organised(), (2051, 3470));
}

/// ADR 0027 §6: a run that did work ends in Done for 5 s; an unchanged rescan goes straight to
/// Idle (no check every launch).
#[test]
fn ac_act_3g_done_after_work_for_five_seconds_idle_after_none() {
    let t = Instant::now();
    let mut worked = Activity::default();
    worked.on_progress(&progress(1, 0, 10, 10, 4), t);
    worked.on_idle(t);
    assert_eq!(headline(&worked), Headline::Done);
    assert!(worked.needs_beat());
    worked.tick(t + Duration::from_secs(4));
    assert_eq!(headline(&worked), Headline::Done);
    worked.tick(t + DONE_FOR);
    assert_eq!(headline(&worked), Headline::Idle);
    assert!(!worked.needs_beat());

    let mut quiet = Activity::default();
    quiet.on_progress(&progress(1, 0, 10, 10, 0), t);
    quiet.on_idle(t);
    assert_eq!(headline(&quiet), Headline::Idle);
    assert!(quiet.checked.is_some());
}

/// AC-ACT-3g: opening the card on a finished run clears it at once.
#[test]
fn ac_act_3g_acknowledging_clears_done() {
    let t = Instant::now();
    let mut a = Activity::default();
    a.on_progress(&progress(1, 0, 10, 10, 4), t);
    a.on_idle(t);
    a.acknowledge();
    assert!(a.indexing.is_none());
}

/// AC-ACT-3c: Pause greys the run, Resume brings it back; Stop removes the section and the
/// scan's last in-flight progress does not bring it back; the next idle clears that.
#[test]
fn ac_act_3c_pause_resume_stop() {
    let t = Instant::now();
    let mut a = Activity::default();
    a.on_progress(&progress(1, 0, 100, 10, 0), t);
    a.pause(true);
    assert_eq!(a.indexing.as_ref().unwrap().run, Run::Paused);
    // (progress still in flight while paused: stays paused)
    a.on_progress(&progress(1, 0, 100, 11, 0), t);
    assert_eq!(a.indexing.as_ref().unwrap().run, Run::Paused);
    a.pause(false);
    assert_eq!(a.indexing.as_ref().unwrap().run, Run::Running);
    a.stop();
    assert!(a.indexing.is_none());
    a.on_progress(&progress(1, 0, 100, 12, 0), t);
    assert!(a.indexing.is_none(), "a stopped run stays gone");
    a.on_idle(t);
    a.on_progress(&progress(1, 0, 100, 0, 0), t);
    assert!(a.indexing.is_some(), "the next run starts again");
}

/// AC-ACT-3e: Saver holds a running run, and lets it go.
#[test]
fn ac_act_3e_saver_holds_and_releases() {
    let t = Instant::now();
    let mut a = Activity::default();
    a.on_progress(&progress(1, 0, 100, 10, 0), t);
    a.set_saver(true);
    assert!(matches!(headline(&a), Headline::SaverPaused(_)));
    a.pause(false); // Run now anyway
    assert!(matches!(headline(&a), Headline::Indexing(_)));
    a.set_saver(false);
    assert!(matches!(headline(&a), Headline::Indexing(_)));
}

/// AC-ACT-3f: rows that could not be written stop the run with an Error notice (its count is the
/// pill's), and the failure stays through idle until the user answers it.
#[test]
fn ac_act_3f_a_write_failure_stops_the_run_and_raises_an_error() {
    let t = Instant::now();
    let mut a = Activity::default();
    a.on_progress(&progress(1, 0, 100, 40, 3), t);
    a.on_write_failed(t);
    assert_eq!(headline(&a), Headline::Error(1));
    assert_eq!(
        a.indexing.as_ref().unwrap().stages[0].state,
        StageState::Stopped
    );
    a.on_idle(t);
    assert_eq!(headline(&a), Headline::Error(1), "stays after idle");
    let banner = a.notices.banner().unwrap();
    assert_eq!(banner.what, What::IndexingStopped { done: 40 });
    assert_eq!(banner.action, Some(Action::TryAgain));
}

/// AC-ACT-5b: unreadable files raise one warning per root, replaced by the next scan's count and
/// removed at 0.
#[test]
fn ac_act_5b_unreadable_is_one_entry_per_root() {
    let t = Instant::now();
    let mut a = Activity::default();
    a.on_unreadable(1, 3, vec![PathBuf::from("a"), PathBuf::from("b")], t);
    a.on_unreadable(2, 1, vec![], t);
    a.on_unreadable(1, 5, vec![PathBuf::from("c")], t);
    assert_eq!(a.notices.len(), 2);
    let one = a
        .notices
        .iter()
        .find(|n| n.key == Some(Key::Unreadable(1)))
        .unwrap();
    assert_eq!(one.what, What::Unreadable { count: 5 });
    assert_eq!(one.paths, vec![PathBuf::from("c")]);
    a.on_unreadable(1, 0, vec![], t);
    assert_eq!(a.notices.len(), 1);
}

fn catalog() -> Catalog {
    let dir = |total| Dir {
        root: 0,
        parent: None,
        name: Default::default(),
        children: vec![],
        items: vec![],
        total,
        bytes: 0,
    };
    Catalog {
        roots: vec![Root {
            id: 7,
            path: PathBuf::from("/mnt/photos"),
            added_at: 0,
            last_scan_at: None,
        }],
        root_dirs: vec![0],
        dirs: vec![dir(2140)],
        ..Catalog::default()
    }
}

/// AC-ACT-5a: a root that goes Offline raises "Drive … disconnected" with its photo count; when
/// it is back the entry goes. Calling again with the catalog filled in updates the count.
#[test]
fn ac_act_5a_offline_root_raises_and_clears_its_notice() {
    let t = Instant::now();
    let mut a = Activity::default();
    a.sync_roots(&[(7, RootState::Offline)], None, t);
    assert_eq!(a.notices.len(), 1);
    let cat = catalog();
    a.sync_roots(&[(7, RootState::Offline)], Some(&cat), t);
    assert_eq!(a.notices.len(), 1, "replaced in place");
    match &a.notices.banner().unwrap().what {
        What::DriveOffline { drive, photos } => {
            assert_eq!((drive.as_str(), *photos), ("photos", 2140));
        }
        other => panic!("{other:?}"),
    }
    assert_eq!(a.notices.banner().unwrap().action, Some(Action::Show(7)));
    a.sync_roots(&[(7, RootState::Online)], Some(&cat), t);
    assert!(a.notices.is_empty());
}
