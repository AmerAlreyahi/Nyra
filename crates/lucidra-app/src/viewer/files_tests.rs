// SPDX-License-Identifier: GPL-3.0-or-later
//! Del, Undo and F2 in the Viewer (docs/specs/trash-rename.md). The state changes are driven with
//! the `Done` a job would send, so no test waits on a thread; the jobs themselves run on real
//! files in their own tests (`ac_tr_*_real_files`).
use super::*;
use lucidra_platform::names::Refusal;
use lucidra_platform::testing::Scratch;
#[cfg(not(target_os = "macos"))] // only the real-trash test (skipped on macOS) uses these
use lucidra_platform::testing::{forget, has_trash};

fn viewer(n: usize, index: usize) -> Viewer {
    Viewer {
        files: (0..n).map(p).collect(),
        index,
        shown: true,
        ..Viewer::default()
    }
}

fn p(i: usize) -> PathBuf {
    PathBuf::from(format!("/p/{i}.jpg"))
}

fn lock() -> settings::Viewer {
    settings::Viewer::default()
}

/// What `Msg::Files(act)` does, with the job's answer `done` fed back (no thread).
fn send(v: &mut Viewer, act: Act) -> Effects {
    let mut fx = Effects::default();
    let _ = v.files_step(act, &lock(), &mut fx);
    fx
}

fn trashed(v: &mut Viewer, path: PathBuf) -> Effects {
    send(
        v,
        Act::Done(Done::Trashed {
            path,
            result: Ok(()),
        }),
    )
}

#[test]
fn ac_tr_1_a_trash_shows_the_next_photo_and_drops_the_file_from_the_folder() {
    let mut v = viewer(5, 2);
    let fx = trashed(&mut v, p(2));
    assert_eq!(v.files, vec![p(0), p(1), p(3), p(4)]);
    assert_eq!(v.current(), Some(&p(3)), "the next photo is shown");
    assert_eq!(
        fx.changed,
        vec![Change::Removed(p(2))],
        "the library follows"
    );
}

#[test]
fn ac_tr_1_a_trash_at_the_end_shows_the_previous_photo() {
    let mut v = viewer(3, 2);
    trashed(&mut v, p(2));
    assert_eq!(v.files, vec![p(0), p(1)]);
    assert_eq!(v.current(), Some(&p(1)));
}

#[test]
fn ac_tr_1_the_last_photo_trashed_leaves_the_empty_state() {
    let mut v = viewer(1, 0);
    trashed(&mut v, p(0));
    assert!(v.files.is_empty());
    assert_eq!(v.current(), None, "the empty state draws: nothing is left");
    assert_eq!(v.index, 0);
}

#[test]
fn ac_tr_1_a_trashed_file_that_is_not_the_shown_one_keeps_the_shown_one() {
    // the Viewer stepped on while the trash worked
    let mut v = viewer(5, 3);
    trashed(&mut v, p(1));
    assert_eq!(v.current(), Some(&p(3)));
    let mut v = viewer(5, 1);
    trashed(&mut v, p(3));
    assert_eq!(v.current(), Some(&p(1)));
}

#[test]
fn ac_tr_1_the_viewer_forgets_a_trashed_photos_turn() {
    let mut v = viewer(3, 1);
    v.turns.insert(
        p(1),
        Turn {
            quarters: 1,
            flip: false,
            saved: 0,
        },
    );
    trashed(&mut v, p(1));
    assert!(!v.turns.contains_key(&p(1)));
}

#[test]
fn ac_tr_1_del_asks_a_job_and_waits_for_its_answer() {
    let mut v = viewer(3, 1);
    let _ = send(&mut v, Act::Trash);
    assert!(v.edits.busy, "the trash runs off the UI thread");
    assert_eq!(
        v.files.len(),
        3,
        "nothing changes until the OS says it is done"
    );
    assert!(v.edits.line().is_none(), "and no toast yet");
    // a second Del while one runs does not race it
    let _ = send(&mut v, Act::Trash);
    assert!(v.edits.busy);
}

#[test]
fn ac_tr_1_nothing_shown_nothing_to_trash() {
    let mut v = viewer(0, 0);
    let _ = send(&mut v, Act::Trash);
    assert!(!v.edits.busy);
}

#[test]
fn ac_tr_4_a_failed_trash_changes_nothing_and_says_why() {
    let mut v = viewer(3, 1);
    let fx = send(
        &mut v,
        Act::Done(Done::Trashed {
            path: p(1),
            result: Err(Failure::InUse),
        }),
    );
    assert_eq!(v.files, vec![p(0), p(1), p(2)]);
    assert_eq!(v.index, 1);
    assert!(fx.changed.is_empty(), "the catalog is untouched");
    assert!(!v.edits.undo.live(), "no Undo for what did not happen");
    assert_eq!(
        v.edits.line(),
        Some(Line::Failed(Op::Trash, Failure::InUse))
    );
    assert!(!v.edits.busy);
    // the note goes by itself
    v.edits.tick(Instant::now() + FAILED_FOR);
    assert_eq!(v.edits.line(), None);
}

/// AC-SEL-6: a Viewer trash goes on the app's one Undo stack (`Effects::trashed`), each with the
/// place it had, and no Undo of the Viewer's own is offered for it.
#[test]
fn ac_sel_6_a_viewer_trash_is_handed_to_the_apps_stack() {
    let mut v = viewer(6, 1);
    let fx = trashed(&mut v, p(1));
    assert_eq!(fx.trashed, vec![(p(1), 1)]);
    assert!(!v.edits.undo.live(), "the Viewer keeps no Undo of a trash");
    let fx = trashed(&mut v, p(2));
    assert_eq!(fx.trashed.len(), 1);
}

/// AC-SEL-6: Undo (the app's) puts files back in their places and the Viewer returns to the one
/// trashed last.
#[test]
fn ac_sel_6_put_back_returns_each_file_to_its_place_and_to_the_last_trashed() {
    let mut v = viewer(6, 1);
    v.shown = true;
    trashed(&mut v, p(1));
    trashed(&mut v, p(2));
    trashed(&mut v, p(3));
    assert_eq!(v.files, vec![p(0), p(4), p(5)]);
    let _ = v.put_back(vec![
        (p(3), 1, Ok(())),
        (p(2), 1, Ok(())),
        (p(1), 1, Ok(())),
    ]);
    assert_eq!(v.files.len(), 6);
    assert_eq!(
        v.current(),
        Some(&p(3)),
        "the Viewer returns to the one trashed last"
    );
}

#[test]
fn ac_tr_2_undo_with_the_viewer_empty_brings_the_photo_back() {
    let mut v = viewer(1, 0);
    v.shown = true;
    trashed(&mut v, p(0));
    assert!(v.files.is_empty());
    let _ = v.put_back(vec![(p(0), 0, Ok(()))]);
    assert_eq!(v.files, vec![p(0)]);
    assert_eq!(v.current(), Some(&p(0)));
}

#[test]
fn ac_tr_2_a_failed_put_back_shows_nothing_and_the_rest_still_come_back() {
    let mut v = viewer(4, 1);
    v.shown = true;
    trashed(&mut v, p(1));
    trashed(&mut v, p(2));
    let _ = v.put_back(vec![(p(2), 1, Err(Failure::Exists)), (p(1), 1, Ok(()))]);
    assert!(v.files.contains(&p(1)) && !v.files.contains(&p(2)));
}

#[test]
fn ac_tr_2_undo_is_gone_after_eight_seconds() {
    let mut v = viewer(3, 1);
    renamed(&mut v, p(1), PathBuf::from("/p/new.jpg"));
    let t0 = Instant::now();
    v.edits.tick(t0 + UNDO_FOR - Duration::from_millis(500));
    assert!(v.edits.undo.live(), "still offered at 7.5 s");
    v.edits.tick(Instant::now() + UNDO_FOR);
    assert!(!v.edits.undo.live(), "gone at 8 s");
    assert_eq!(v.edits.line(), None);
    let _ = send(&mut v, Act::Undo);
    assert!(!v.edits.busy, "Ctrl+Z after the toast is gone does nothing");
}

#[test]
fn ac_tr_2_undo_is_gone_when_the_viewer_closes() {
    let mut v = viewer(3, 1);
    v.shown = true;
    renamed(&mut v, p(1), PathBuf::from("/p/new.jpg"));
    assert!(v.edits.undo.live());
    let _ = v.close();
    assert!(!v.edits.undo.live());
    assert!(!v.edits.waiting(), "and no beat is wanted for it");
}

#[test]
fn ac_tr_2_the_toast_is_a_note_with_its_own_beat() {
    let mut v = viewer(3, 1);
    assert!(!v.edits.waiting(), "idle is idle");
    renamed(&mut v, p(1), PathBuf::from("/p/new.jpg"));
    assert!(v.edits.waiting());
}

#[test]
fn ac_tr_3_f2_opens_the_field_on_the_name_and_esc_closes_it() {
    let mut v = viewer(3, 1);
    let _ = send(&mut v, Act::Rename);
    let r = v.edits.renaming.clone().expect("the field is open");
    assert_eq!(r.text, "1.jpg");
    assert_eq!(r.refused, None);
    let _ = send(&mut v, Act::Cancel);
    assert!(v.edits.renaming.is_none());
    assert_eq!(v.files[1], p(1), "cancelled: nothing renamed");
}

#[test]
fn ac_tr_3_the_name_is_selected_without_its_extension() {
    assert_eq!(rename::stem_chars("IMG_2042.HEIC"), 8);
    assert_eq!(rename::stem_chars("a.tar.gz"), 5, "the last extension only");
    assert_eq!(
        rename::stem_chars(".hidden"),
        7,
        "a leading dot is not an extension"
    );
    assert_eq!(rename::stem_chars("no extension"), 12);
    assert_eq!(rename::stem_chars("رحلة العقبة.jpg"), 11);
}

#[test]
fn ac_tr_3_enter_on_the_same_name_closes_the_field_without_a_job() {
    let mut v = viewer(3, 1);
    let _ = send(&mut v, Act::Rename);
    let _ = send(&mut v, Act::Commit);
    assert!(v.edits.renaming.is_none());
    assert!(!v.edits.busy);
}

#[test]
fn ac_tr_3_a_refused_name_stays_in_the_field_with_its_reason_and_starts_no_job() {
    let mut v = viewer(3, 1);
    let _ = send(&mut v, Act::Rename);
    for (text, why) in [
        ("", Refusal::Empty),
        ("   ", Refusal::Empty),
        ("a/b.jpg", Refusal::Forbidden('/')),
        ("a\0b.jpg", Refusal::Forbidden('\0')),
        (&"x".repeat(300), Refusal::TooLong),
        ("..", Refusal::Dots),
    ] {
        let _ = send(&mut v, Act::Edit(text.into()));
        assert_eq!(
            v.edits.renaming.as_ref().unwrap().refused,
            None,
            "typing clears it"
        );
        let _ = send(&mut v, Act::Commit);
        let r = v.edits.renaming.as_ref().expect("the field stays");
        assert_eq!(r.refused, Some(Failure::Name(why)), "{text:?}");
        assert!(!v.edits.busy, "{text:?}: nothing is asked of the disk");
    }
    assert_eq!(v.files[1], p(1));
}

#[cfg(windows)]
#[test]
fn ac_tr_3_windows_names_are_refused_in_the_field() {
    let mut v = viewer(3, 1);
    let _ = send(&mut v, Act::Rename);
    for (text, why) in [
        ("a:b.jpg", Refusal::Forbidden(':')),
        ("CON.jpg", Refusal::Reserved),
        ("a.jpg.", Refusal::Trailing),
    ] {
        let _ = send(&mut v, Act::Edit(text.into()));
        let _ = send(&mut v, Act::Commit);
        assert_eq!(
            v.edits.renaming.as_ref().unwrap().refused,
            Some(Failure::Name(why))
        );
    }
}

#[test]
fn ac_tr_3_a_good_name_asks_a_job_and_the_field_waits_for_it() {
    let mut v = viewer(3, 1);
    let _ = send(&mut v, Act::Rename);
    let _ = send(&mut v, Act::Edit("صورة 📷.jpg".into()));
    let _ = send(&mut v, Act::Commit);
    assert!(v.edits.busy);
    assert!(
        v.edits.renaming.is_some(),
        "open until the disk has said yes"
    );
}

fn renamed(v: &mut Viewer, from: PathBuf, to: PathBuf) -> Effects {
    send(
        v,
        Act::Done(Done::Renamed {
            from,
            result: Ok(to),
            undo: false,
        }),
    )
}

#[test]
fn ac_tr_3_a_rename_moves_the_viewers_path_its_picture_and_its_turn_and_the_library_follows() {
    let mut v = viewer(3, 1);
    v.turns.insert(
        p(1),
        Turn {
            quarters: 3,
            flip: true,
            saved: 0,
        },
    );
    v.images.insert(p(1), Slot::default(), 0);
    let _ = send(&mut v, Act::Rename);
    let to = PathBuf::from("/p/نزهة.jpg");
    let fx = renamed(&mut v, p(1), to.clone());
    assert_eq!(v.files[1], to);
    assert_eq!(v.current(), Some(&to), "the same photo stays shown");
    assert!(
        v.images.contains(&to) && !v.images.contains(&p(1)),
        "no new decode"
    );
    assert_eq!(
        v.turns.get(&to),
        Some(&Turn {
            quarters: 3,
            flip: true,
            saved: 0,
        })
    );
    assert!(v.edits.renaming.is_none(), "the field closes");
    assert_eq!(
        fx.changed,
        vec![Change::Renamed {
            from: p(1),
            to: to.clone()
        }]
    );
    assert_eq!(
        v.edits.line(),
        Some(Line::Undo {
            renamed: true,
            count: 1
        })
    );
}

#[test]
fn ac_tr_3_a_failed_rename_keeps_the_field_with_the_reason_and_changes_nothing() {
    let mut v = viewer(3, 1);
    let _ = send(&mut v, Act::Rename);
    let fx = send(
        &mut v,
        Act::Done(Done::Renamed {
            from: p(1),
            result: Err(Failure::Exists),
            undo: false,
        }),
    );
    assert_eq!(
        v.edits.renaming.as_ref().unwrap().refused,
        Some(Failure::Exists)
    );
    assert_eq!(v.files[1], p(1));
    assert!(fx.changed.is_empty());
    assert!(!v.edits.undo.live());
}

#[test]
fn ac_tr_3_undo_of_a_rename_renames_it_back_and_the_toast_goes() {
    let mut v = viewer(3, 1);
    let to = PathBuf::from("/p/new.jpg");
    renamed(&mut v, p(1), to.clone());
    let _ = send(&mut v, Act::Undo);
    assert!(v.edits.busy);
    assert!(!v.edits.undo.live());
    let fx = send(
        &mut v,
        Act::Done(Done::Renamed {
            from: to.clone(),
            result: Ok(p(1)),
            undo: true,
        }),
    );
    assert_eq!(v.files[1], p(1));
    assert_eq!(fx.changed, vec![Change::Renamed { from: to, to: p(1) }]);
    assert_eq!(v.edits.line(), None, "an Undo is not itself undoable");
}

#[test]
fn ac_tr_2_undo_takes_back_the_rename_only_not_the_trashes_before_it() {
    let mut v = viewer(5, 1);
    trashed(&mut v, p(0));
    trashed(&mut v, p(1));
    renamed(&mut v, p(2), PathBuf::from("/p/x.jpg"));
    assert_eq!(
        v.edits.line(),
        Some(Line::Undo {
            renamed: true,
            count: 1
        })
    );
    let _ = send(&mut v, Act::Undo);
    send(
        &mut v,
        Act::Done(Done::Renamed {
            from: PathBuf::from("/p/x.jpg"),
            result: Ok(p(2)),
            undo: true,
        }),
    );
    // (the trashes are the app's stack, not the Viewer's: nothing is left on its offer)
    assert_eq!(v.edits.line(), None);
}

#[test]
fn ac_tr_2_ctrl_z_in_the_name_field_does_not_undo_a_rename() {
    let mut v = viewer(4, 1);
    renamed(&mut v, p(1), PathBuf::from("/p/new.jpg"));
    let _ = send(&mut v, Act::Rename);
    let _ = send(&mut v, Act::Undo);
    assert!(!v.edits.busy);
    assert!(v.edits.undo.live(), "the rename is still on offer");
}

#[test]
fn ac_tr_3_del_in_the_name_field_does_not_trash() {
    let mut v = viewer(3, 1);
    let _ = send(&mut v, Act::Rename);
    let _ = send(&mut v, Act::Trash);
    assert!(!v.edits.busy);
}

#[test]
fn ac_tr_1_a_job_that_never_answers_still_frees_the_viewer() {
    let mut v = viewer(3, 1);
    let _ = send(&mut v, Act::Trash);
    send(&mut v, Act::Done(Done::Lost(Some(Op::Trash))));
    assert!(!v.edits.busy);
    assert!(matches!(v.edits.line(), Some(Line::Failed(Op::Trash, _))));
}

/// Review finding 11: a lost Undo says it was an Undo; a lost rename says so in the name field.
#[test]
fn ac_tr_2_a_lost_job_names_what_it_was_doing() {
    let mut v = viewer(3, 1);
    send(&mut v, Act::Done(Done::Lost(Some(Op::Restore))));
    assert!(matches!(v.edits.line(), Some(Line::Failed(Op::Restore, _))));
    let mut v = viewer(3, 1);
    let _ = send(&mut v, Act::Rename);
    send(&mut v, Act::Done(Done::Lost(None)));
    assert!(v.edits.renaming.as_ref().unwrap().refused.is_some());
    assert!(v.edits.line().is_none(), "no toast: the field has it");
}

#[test]
fn ac_tr_1_the_keys_are_del_f2_and_ctrl_z() {
    use iced::keyboard::{self, Key as K, Modifiers as M, key::Named};
    let press = |key: K, modifiers: M| {
        let event = iced::Event::Keyboard(keyboard::Event::KeyPressed {
            key: key.clone(),
            modified_key: key,
            physical_key: keyboard::key::Physical::Code(keyboard::key::Code::KeyA),
            location: keyboard::Location::Standard,
            modifiers,
            text: None,
            repeat: false,
        });
        on_event(event, iced::event::Status::Ignored, window::Id::unique())
    };
    let key = |m: Option<Msg>| match m {
        Some(Msg::Key(k)) => Some(k),
        _ => None,
    };
    assert_eq!(
        key(press(K::Named(Named::Delete), M::empty())),
        Some(Key::Trash)
    );
    assert_eq!(
        key(press(K::Named(Named::F2), M::empty())),
        Some(Key::Rename)
    );
    assert_eq!(
        key(press(K::Character("z".into()), M::COMMAND)),
        Some(Key::Undo)
    );
    // a plain z is zen; Shift+Del and Ctrl+Del are not Del
    assert_eq!(
        key(press(K::Character("z".into()), M::empty())),
        Some(Key::Zen)
    );
    assert_eq!(key(press(K::Named(Named::Delete), M::SHIFT)), None);
    assert_eq!(key(press(K::Named(Named::Delete), M::COMMAND)), None);
}

#[test]
fn ac_tr_4_the_words_exist_in_both_languages_for_every_failure() {
    use lucidra_platform::names::Refusal as R;
    let all = [
        Failure::Name(R::Empty),
        Failure::Name(R::Dots),
        Failure::Name(R::TooLong),
        Failure::Name(R::Reserved),
        Failure::Name(R::Trailing),
        Failure::Name(R::Forbidden('?')),
        Failure::Name(R::Forbidden('\u{202E}')),
        Failure::Missing,
        Failure::Exists,
        Failure::Denied,
        Failure::InUse,
        Failure::NoTrash,
        Failure::NoRestore,
        Failure::Failed("x".into()),
    ];
    for lang in &crate::i18n::LANGUAGES {
        for f in &all {
            let said = words::failure(f, lang.strings);
            assert!(!said.trim().is_empty(), "{} {f:?}", lang.code);
            assert!(!said.contains("{}"), "{said}");
        }
        for line in [
            Line::Undo {
                renamed: false,
                count: 1,
            },
            Line::Undo {
                renamed: false,
                count: 3,
            },
            Line::Undo {
                renamed: true,
                count: 1,
            },
            Line::Failed(Op::Trash, Failure::InUse),
            Line::Failed(Op::Restore, Failure::Exists),
        ] {
            let said = words::line(&line, lang.strings);
            assert!(!said.is_empty() && !said.contains("{}"), "{said}");
        }
    }
    // a visible character is named, a hidden one is not printed
    let s = crate::i18n::LANGUAGES[0].strings;
    assert!(words::failure(&Failure::Name(R::Forbidden('?')), s).contains('?'));
    assert!(!words::failure(&Failure::Name(R::Forbidden('\u{202E}')), s).contains('\u{202E}'));
    assert!(
        words::line(
            &Line::Undo {
                renamed: false,
                count: 3
            },
            s
        )
        .contains('3')
    );
}

// --- real files ---

#[cfg(not(target_os = "macos"))] // macOS Undo is "open the Trash" (no exact restore)
#[test]
fn ac_tr_5_real_files_a_trash_and_an_undo_round_trip_through_the_jobs() {
    let d = Scratch::new("viewer-trash");
    if !has_trash(&d) {
        return;
    }
    let a = d.file("a.jpg", "A");
    let b = d.file("صورة 📷.jpg", "B");
    let mut v = Viewer {
        files: vec![a.clone(), b.clone()],
        shown: true,
        ..Viewer::default()
    };
    // Del: the job moves it to the OS trash; the Viewer steps on
    trashed_for_real(&mut v, jobs::trash(a.clone()));
    assert!(!a.exists(), "gone from its folder");
    assert_eq!(v.files, vec![b.clone()]);
    // Undo (the app's): the one restore job puts it back at its exact path
    let each = crate::files::restore_many(vec![a.clone()]);
    assert!(each[0].1.is_ok(), "{:?}", each[0].1);
    let _ = v.put_back(vec![(a.clone(), 0, Ok(()))]);
    assert_eq!(std::fs::read_to_string(&a).unwrap(), "A");
    assert_eq!(v.files, vec![a.clone(), b.clone()]);
    assert!(b.exists(), "the other file was never touched");
    forget(&a);
}

#[cfg(not(target_os = "macos"))]
fn trashed_for_real(v: &mut Viewer, done: Done) {
    send(v, Act::Done(done));
}

#[test]
fn ac_tr_5_real_files_a_rename_and_its_undo_go_through_the_jobs() {
    let d = Scratch::new("viewer-rename");
    let a = d.file("a.jpg", "A");
    let mut v = Viewer {
        files: vec![a.clone()],
        shown: true,
        ..Viewer::default()
    };
    let Done::Renamed { result, .. } = jobs::rename(a.clone(), "نزهة.jpg".into(), false) else {
        panic!()
    };
    let to = result.unwrap();
    send(
        &mut v,
        Act::Done(Done::Renamed {
            from: a.clone(),
            result: Ok(to.clone()),
            undo: false,
        }),
    );
    assert!(to.exists() && !a.exists());
    assert_eq!(v.current(), Some(&to));
    // a name that exists is refused by the disk and the file is untouched
    let other = d.file("b.jpg", "B");
    let Done::Renamed { result, .. } = jobs::rename(to.clone(), "b.jpg".into(), false) else {
        panic!()
    };
    assert_eq!(result, Err(Failure::Exists));
    assert_eq!(std::fs::read_to_string(&other).unwrap(), "B");
}

/// AC-TR-4: this feature never removes a user's file: every deletion goes to the OS trash. A
/// source scan for the calls that would (comments and tests excluded).
#[test]
fn ac_tr_4_nothing_in_this_feature_removes_a_file() {
    let app = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let platform = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../lucidra-platform/src");
    let mut files = vec![
        app.join("viewer/files.rs"),
        app.join("library/files.rs"),
        platform.join("trash.rs"),
        platform.join("rename.rs"),
        platform.join("names.rs"),
        platform.join("fileop.rs"),
        platform.join("noreplace.rs"),
        // the wallpaper copies' clean-up: its deletions are allow-listed below, by count
        platform.join("wallpaper/store.rs"),
    ];
    for e in std::fs::read_dir(app.join("viewer/files"))
        .unwrap()
        .flatten()
    {
        if !e.file_name().to_string_lossy().ends_with("_tests.rs") {
            files.push(e.path());
        }
    }
    // the one place a photo's contents are replaced (a turn, owner 2026-12-23): each call that
    // could lose something is counted, so a new one needs a review
    let replace = std::fs::read_to_string(platform.join("replace.rs")).unwrap();
    let replace = replace.split("#[cfg(test)]").next().unwrap();
    for (call, times) in [
        ("remove_file", 1), // its own unfinished `.nyra-*.tmp`
        ("fs::copy", 1),    // onto that file
        ("truncate(true)", 1),
        ("fs::rename", 2), // that file into the photo's place (Unix; Windows' fallback)
        ("ReplaceFileW(", 1),
        ("fs::write", 0),
        ("remove_dir", 0),
    ] {
        let found = replace
            .lines()
            .filter(|l| !l.trim_start().starts_with("//") && l.contains(call))
            .count();
        assert_eq!(found, times, "replace.rs: {call}");
    }
    let mut seen = 0;
    for f in files {
        let src = std::fs::read_to_string(&f).unwrap_or_else(|e| panic!("{}: {e}", f.display()));
        // (the code only: what follows `#[cfg(test)]` and every comment line is not scanned)
        let code = src.split("#[cfg(test)]").next().unwrap();
        for (n, line) in code.lines().enumerate() {
            let line = line.trim_start();
            if line.starts_with("//") {
                continue;
            }
            // (the link fallback of the no-replace move drops the old name after linking the new
            // one: the only `unlink`, and the only place a name is dropped)
            let unlink_ok = f.ends_with("noreplace.rs");
            // (`store.rs` may call `remove_file` in exactly three places, two in `prune` and `discard`, all
            // only on `<16 hex>.jpg|.tmp` files in Lucidra's own folder: counted after the loop)
            let store = f.ends_with("wallpaper/store.rs");
            for bad in [
                "remove_file",
                "remove_dir",
                "unlink",
                "set_len(0)",
                "File::create(",
                // std's rename replaces a file that has the new name: only `noreplace` moves
                "fs::rename",
                "libc::rename(",
                "purge",
                // any way to write over, copy over or alias the replacing calls
                " rename as ",
                "fs::write",
                "fs::copy",
                "libc::renameat(",
                "MOVEFILE_REPLACE_EXISTING",
            ] {
                if (bad == "unlink" && unlink_ok) || (bad == "remove_file" && store) {
                    continue;
                }
                // (Nyra's Trash: the one purge of an OS trash item lives in `trash/purge.rs`, which
                // the platform's own source scan holds to its trash-folder check)
                if bad == "purge"
                    && f.to_string_lossy()
                        .replace('\\', "/")
                        .contains("lucidra-platform/src/trash")
                {
                    continue;
                }
                assert!(!line.contains(bad), "{}:{}: {bad}", f.display(), n + 1);
            }
        }
        if f.ends_with("wallpaper/store.rs") {
            let deletions = code
                .lines()
                .filter(|l| !l.trim_start().starts_with("//") && l.contains("remove_file"))
                .count();
            assert_eq!(
                deletions, 3,
                "a new deletion in wallpaper/store.rs needs a review (AC-TR-4)"
            );
        }
        seen += 1;
    }
    assert!(seen >= 11, "the scan found the feature's files ({seen})");
}

/// Review finding 10: a job that lands after the Viewer closed must not bring Undo back (the
/// library still follows the change).
#[test]
fn ac_tr_2_a_job_landing_after_close_does_not_bring_undo_back() {
    let mut v = viewer(3, 1);
    v.shown = false;
    let fx = trashed(&mut v, p(1));
    assert!(!v.edits.undo.live() && v.edits.line().is_none());
    assert_eq!(
        fx.changed,
        vec![Change::Removed(p(1))],
        "the catalog still follows"
    );
    assert_eq!(v.files.len(), 3, "the closed Viewer's list is not touched");
}

/// Review finding 10: opening a photo starts with no Undo, name field or running job of the last.
#[test]
fn ac_tr_2_opening_a_photo_resets_the_file_edits() {
    let mut v = viewer(3, 1);
    v.shown = true;
    trashed(&mut v, p(1));
    let _ = send(&mut v, Act::Rename);
    let _ = v.open(p(0), Size::new(100.0, 100.0));
    assert!(!v.edits.undo.live() && v.edits.renaming.is_none() && !v.edits.waiting());
}

/// Review finding 6: the name field is for one photo; stepping to another closes it.
#[test]
fn ac_tr_3_stepping_to_another_photo_closes_the_name_field() {
    let mut v = viewer(3, 1);
    let _ = send(&mut v, Act::Rename);
    let _ = v.go(Go::Next, &lock());
    assert!(v.edits.renaming.is_none());
}
