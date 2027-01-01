// SPDX-License-Identifier: GPL-3.0-or-later
//! The app's one trash path (AC-SEL-5, AC-SEL-6) on real files.
#![allow(clippy::disallowed_methods)]

/// AC-TR-6: a file the Player has just let go of is asked for again while it is still open, alone,
/// and only then; another answer stands at once, and one that stays open is said in the end.
#[test]
fn ac_tr_6_a_file_still_open_is_tried_again() {
    use super::closed::again;
    use super::*;
    let p = |n: &str| PathBuf::from(n);
    let mut asked = Vec::new();
    let got = again(vec![p("film"), p("gone"), p("other")], |paths| {
        asked.push(paths.clone());
        let n = asked.len();
        paths
            .into_iter()
            .map(|p| {
                let r = match p.to_str() {
                    Some("film") if n < 3 => Err(Failure::InUse),
                    Some("gone") => Err(Failure::Missing),
                    _ => Ok(()),
                };
                (p, r)
            })
            .collect()
    });
    assert_eq!(
        got,
        [
            (p("film"), Ok(())),
            (p("gone"), Err(Failure::Missing)),
            (p("other"), Ok(()))
        ]
    );
    assert_eq!(
        asked,
        [
            vec![p("film"), p("gone"), p("other")],
            vec![p("film")],
            vec![p("film")]
        ]
    );
}

/// AC-TR-6 on Windows itself: a file another handle holds is refused as in use, and goes once the
/// handle is gone.
#[cfg(windows)]
#[test]
fn ac_tr_6_windows_moves_a_file_once_it_is_closed() {
    use super::*;
    use lucidra_platform::testing::{Scratch, forget, has_trash};
    use std::os::windows::fs::OpenOptionsExt;
    let d = Scratch::new("held");
    if !has_trash(&d) {
        return;
    }
    let film = d.file("film.mkv", "film");
    // (1: FILE_SHARE_READ, others may read it and nothing else)
    let held = std::fs::File::options()
        .read(true)
        .share_mode(1)
        .open(&film)
        .unwrap();
    let refused = trash_many(vec![film.clone()]);
    assert_eq!(refused[0].1, Err(Failure::InUse));
    assert!(film.exists());
    let closes = std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(500));
        drop(held);
    });
    let went = trash_closed(vec![film.clone()]);
    closes.join().unwrap();
    assert_eq!(went[0].1, Ok(()));
    assert!(!film.exists());
    forget(&film);
}

/// AC-SEL-5: a batch goes to the OS trash on one call, an answer per file, and a file that is not
/// there fails alone (the rest still go).
#[cfg(not(target_os = "macos"))]
#[test]
fn ac_sel_5_trash_many_answers_each_file() {
    use super::*;
    use lucidra_platform::testing::{Scratch, forget, has_trash};
    let d = Scratch::new("tm");
    if !has_trash(&d) {
        return;
    }
    let (a, b) = (d.file("a.jpg", "A"), d.file("b.jpg", "B"));
    let gone = a.with_file_name("gone.jpg");
    let got = trash_many(vec![a.clone(), gone.clone(), b.clone()]);
    assert_eq!(got.len(), 3);
    assert!(got[0].1.is_ok() && got[2].1.is_ok());
    assert!(got[1].1.is_err(), "a file that is not there fails alone");
    assert!(!a.exists() && !b.exists());
    // AC-SEL-6: Undo all is one listing and each answer
    let back = restore_many(vec![b.clone(), a.clone()]);
    assert!(back.iter().all(|(_, r)| r.is_ok()), "{back:?}");
    assert_eq!(std::fs::read_to_string(&a).unwrap(), "A");
    forget(&a);
    forget(&b);
}

/// AC-SEL-5 guard ("fix once, guard forever"): `lucidra_platform::trash::{trash, restore}` is
/// called from `files.rs` only, and `clippy.toml` forbids it everywhere else.
#[test]
fn ac_sel_5_one_trash_path_guard() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut stack = vec![root];
    let mut bad = Vec::new();
    while let Some(dir) = stack.pop() {
        for e in std::fs::read_dir(dir).unwrap().flatten() {
            let p = e.path();
            if p.is_dir() {
                stack.push(p);
            } else if p.extension().is_some_and(|x| x == "rs")
                && p.file_name()
                    .is_some_and(|n| n != "files.rs" && n != "files_tests.rs")
            {
                let s = std::fs::read_to_string(&p).unwrap();
                if s.contains("platform::trash::trash")
                    || s.contains("platform::trash::restore")
                    || s.contains("trash::trash(")
                    || s.contains("trash::restore(")
                {
                    bad.push(p);
                }
            }
        }
    }
    assert!(bad.is_empty(), "a third trash path: {bad:?}");
    let clippy = std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../clippy.toml"),
    )
    .unwrap();
    for m in ["trash::trash", "trash::restore", "trash::restore_many"] {
        assert!(clippy.contains(&format!("lucidra_platform::{m}")), "{m}");
    }
}

/// AC-TRASH-1/2/5: handles from one listing; sweep keeps a row whose item is there, drops one
/// emptied outside, purges an expired one, and the purge then restores nothing.
#[cfg(not(target_os = "macos"))]
#[test]
fn ac_trash_5_sweep_purges_the_expired_and_drops_what_the_os_lost() {
    use super::*;
    use lucidra_library::trash::{KEEP_MS, Row};
    use lucidra_platform::testing::{Scratch, forget, has_trash};
    let d = Scratch::new("sweep");
    if !has_trash(&d) {
        return;
    }
    let (old, fresh) = (d.file("old.jpg", "O"), d.file("fresh.jpg", "F"));
    let t0 = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_millis() as i64;
    let _ = trash_many(vec![old.clone(), fresh.clone()]);
    let keys = vec![(old.clone(), t0), (fresh.clone(), t0)];
    let handles = find_handles(keys.clone());
    assert_eq!(handles.len(), 2, "one listing finds both");
    let row = |k: &lucidra_library::trash::Key, h: Option<Vec<u8>>, at: i64| Row {
        key: (k.0.clone(), at),
        asset: None,
        size: 1,
        handle: h,
        kind: None,
        duration_ms: None,
        content_id: None,
    };
    let h = |i: usize| Some(handles[i].1.clone());
    // 29 days: untouched; 31 days: purged; a row whose item never existed: dropped
    let rows = vec![
        row(&keys[1], h(1), t0 - 29 * KEEP_MS / 30),
        row(&keys[0], h(0), t0 - KEEP_MS - 60_000),
    ];
    let got = sweep(rows, t0);
    assert_eq!(got.purged, 1);
    assert!(
        got.drop.iter().any(|k| k.0 == old),
        "the expired row is forgotten"
    );
    assert!(!got.drop.iter().any(|k| k.0 == fresh), "29 days is kept");
    // a row whose item the OS lost (emptied outside) is dropped at the next look; one on a missing
    // trash folder is kept
    let lost = sweep(vec![row(&keys[0], h(0), t0)], t0);
    assert_eq!(lost.drop.len(), 1, "gone from the OS trash: dropped");
    let away = sweep(
        vec![row(
            &keys[0],
            Some(b"/nowhere/Trash/info/x.trashinfo".to_vec()),
            t0,
        )],
        t0,
    );
    assert!(
        away.drop.is_empty() && away.offline.len() == 1,
        "unreachable: kept"
    );
    // the purged one is not in the OS trash any more
    assert!(
        restore_rows(vec![((old.clone(), t0), Some(handles[0].1.clone()))])[0]
            .1
            .is_err()
    );
    // the fresh one still restores by handle
    assert!(
        restore_rows(vec![((fresh.clone(), t0), Some(handles[1].1.clone()))])[0]
            .1
            .is_ok()
    );
    forget(&fresh);
}

/// AC-TRASH-2 guard: nothing here polls.
#[test]
fn ac_trash_2_no_timer() {
    for src in [include_str!("files.rs"), include_str!("trash.rs")] {
        assert!(!src.contains("iced::time::every") && !src.contains("thread::sleep"));
    }
}

/// AC-TRASH-5: Empty Trash never reports a row it could not delete as deleted, and a sweep never
/// forgets a row because the OS trash could not be looked into.
#[test]
fn ac_trash_5_a_row_without_a_handle_is_not_purged_and_not_dropped_for_an_unreachable_folder() {
    use super::*;
    use lucidra_library::trash::Row;
    let key = (PathBuf::from("/no-such-drive-nyra/pics/a.jpg"), 1_000);
    let done = purge(vec![(key.clone(), None)]);
    assert!(done[0].1.is_err(), "nothing was deleted: the row stays");
    let row = Row {
        key: key.clone(),
        asset: None,
        size: 1,
        handle: None,
        kind: None,
        duration_ms: None,
        content_id: None,
    };
    let got = sweep(vec![row], 2_000);
    assert!(got.drop.is_empty(), "an unplugged drive is not 'emptied'");
}

/// RC break M3: the handle the OS gave at the move (all macOS has) reaches the row; it is not
/// thrown away with the `Moved`. (The move is noted in `trash_many`; here the same note is made
/// for a path that never touched the OS trash, so no listing could have found it.)
#[test]
fn rc_m3_the_handle_of_the_move_is_what_the_row_gets() {
    use super::*;
    let p = PathBuf::from("/nyra-rc-m3/never-trashed.jpg");
    note_moved(&p, Some(b"/Users/x/.Trash/never-trashed.jpg".to_vec()));
    let got = find_handles(vec![(p.clone(), 5)]);
    assert_eq!(
        got,
        [(
            (p.clone(), 5),
            b"/Users/x/.Trash/never-trashed.jpg".to_vec()
        )]
    );
    assert!(find_handles(vec![(p, 5)]).is_empty(), "taken once");
}
