// SPDX-License-Identifier: GPL-3.0-or-later
//! The OS trash round trip on real files. CI's images have a trash (a desktop session or the
//! freedesktop home trash); where one is missing a test says SKIPPED and passes, unless
//! `LUCIDRA_REQUIRE_TRASH=1`, which makes a missing trash a failure (the CI jobs set it).
#![allow(clippy::disallowed_methods)]
use super::*;
use crate::testing::{Scratch, forget, has_trash};
#[cfg(not(target_os = "macos"))]
// every use is in a test macOS skips (its Undo is "open the Trash")
use std::fs;

#[test]
fn ac_tr_1_trash_moves_the_file_out_of_its_folder_into_the_os_trash() {
    let d = Scratch::new("move");
    if !has_trash(&d) {
        return;
    }
    let a = d.file("a.jpg", "pixels");
    trash(&a).unwrap();
    assert!(!a.exists());
    #[cfg(any(windows, all(unix, not(target_os = "macos"))))]
    {
        let held = ::trash::os_limited::list().unwrap();
        assert!(
            held.iter().any(|i| i.original_path() == a),
            "not in the OS trash"
        );
    }
    forget(&a);
}

#[cfg(not(target_os = "macos"))]
#[test]
fn ac_tr_2_restore_puts_it_back_at_its_exact_path_with_its_bytes() {
    let d = Scratch::new("back");
    if !has_trash(&d) {
        return;
    }
    let a = d.file("a.jpg", "pixels");
    trash(&a).unwrap();
    restore(&a).unwrap();
    assert_eq!(fs::read_to_string(&a).unwrap(), "pixels");
}

#[cfg(not(target_os = "macos"))]
#[test]
fn ac_tr_2_restore_never_replaces_a_file_that_took_the_place() {
    let d = Scratch::new("taken");
    if !has_trash(&d) {
        return;
    }
    let a = d.file("a.jpg", "old");
    trash(&a).unwrap();
    d.file("a.jpg", "new");
    assert_eq!(restore(&a), Err(Failure::Exists));
    assert_eq!(fs::read_to_string(&a).unwrap(), "new");
    forget(&a);
}

#[cfg(not(target_os = "macos"))]
#[test]
fn ac_tr_2_the_newest_of_two_trashed_twins_comes_back() {
    let d = Scratch::new("twins");
    if !has_trash(&d) {
        return;
    }
    let a = d.file("a.jpg", "one");
    trash(&a).unwrap();
    // (the deletion times differ by whole seconds on Windows)
    std::thread::sleep(std::time::Duration::from_millis(1100));
    d.file("a.jpg", "two");
    trash(&a).unwrap();
    restore(&a).unwrap();
    assert_eq!(fs::read_to_string(&a).unwrap(), "two");
    fs::rename(&a, d.0.join("two.jpg")).unwrap();
    restore(&a).unwrap();
    assert_eq!(fs::read_to_string(&a).unwrap(), "one");
}

#[test]
fn ac_tr_4_trashing_a_file_that_is_gone_is_missing_and_changes_nothing() {
    let d = Scratch::new("gone");
    let keep = d.file("keep.jpg", "k");
    assert_eq!(trash(&d.0.join("nope.jpg")), Err(Failure::Missing));
    assert!(keep.exists());
}

#[cfg(not(target_os = "macos"))]
#[test]
fn ac_tr_2_restoring_what_the_trash_does_not_hold_is_missing() {
    let d = Scratch::new("nothing");
    if !has_trash(&d) {
        return;
    }
    assert_eq!(
        restore(&d.0.join("never-trashed.jpg")),
        Err(Failure::Missing)
    );
}

#[cfg(not(target_os = "macos"))]
#[test]
fn ac_tr_5_arabic_emoji_and_rtl_mark_names_round_trip() {
    let d = Scratch::new("names");
    if !has_trash(&d) {
        return;
    }
    for name in [
        "صورة العائلة.jpg",
        "📷 رحلة 🎉.heic",
        "x\u{200F}y.png",
        "a b  c.jpg",
    ] {
        let p = d.file(name, name);
        trash(&p).unwrap();
        assert!(!p.exists(), "{name}");
        restore(&p).unwrap();
        assert_eq!(fs::read_to_string(&p).unwrap(), name);
    }
}

#[cfg(unix)]
#[cfg(not(target_os = "macos"))]
#[test]
fn ac_tr_5_a_non_utf8_name_round_trips() {
    use std::os::unix::ffi::OsStrExt;
    let d = Scratch::new("bytes");
    if !has_trash(&d) {
        return;
    }
    let p = d.0.join(std::ffi::OsStr::from_bytes(b"caf\xe9 \xff.jpg"));
    fs::write(&p, "odd").unwrap();
    trash(&p).unwrap();
    assert!(!p.exists());
    restore(&p).unwrap();
    assert_eq!(fs::read_to_string(&p).unwrap(), "odd");
}

/// Review finding 4: the crate trashes by the canonical path (a link in the folder part is
/// resolved), so Undo must find the item when asked by the path the user saw.
#[cfg(all(unix, not(target_os = "macos")))]
#[test]
fn ac_tr_5_restore_finds_a_file_trashed_through_a_linked_folder() {
    let d = Scratch::new("linked-folder");
    if !has_trash(&d) {
        return;
    }
    let real = d.0.join("real");
    fs::create_dir(&real).unwrap();
    let link = d.0.join("link");
    std::os::unix::fs::symlink(&real, &link).unwrap();
    let seen = link.join("x.jpg");
    fs::write(&seen, "X").unwrap();
    trash(&seen).unwrap();
    assert!(!seen.exists());
    assert_eq!(restore(&seen), Ok(()), "asked by the path the user saw");
    assert_eq!(fs::read_to_string(real.join("x.jpg")).unwrap(), "X");
    forget(&real.join("x.jpg"));
}

/// macOS: the crate cannot say which item is ours, so Undo never guesses (it says "open the Trash").
#[cfg(target_os = "macos")]
#[test]
fn ac_tr_2_macos_restore_does_not_guess() {
    let d = Scratch::new("macos-restore");
    assert_eq!(restore(&d.0.join("x.jpg")), Err(Failure::NoRestore));
}

/// AC-SEL-6: Undo all puts every file back from ONE listing of the OS trash.
#[cfg(not(target_os = "macos"))]
#[test]
fn ac_sel_6_restore_many_puts_each_back_and_says_each_answer() {
    let d = Scratch::new("many");
    if !has_trash(&d) {
        return;
    }
    let (a, b) = (d.file("a.jpg", "A"), d.file("b.jpg", "B"));
    trash(&a).unwrap();
    trash(&b).unwrap();
    let never = a.with_file_name("never.jpg");
    let answers = restore_many(&[a.clone(), never, b.clone()]);
    assert_eq!(answers, [Ok(()), Err(Failure::Missing), Ok(())]);
    assert_eq!(fs::read_to_string(&a).unwrap(), "A");
    assert_eq!(fs::read_to_string(&b).unwrap(), "B");
}

/// AC-SEL-6 guard: the OS trash is listed in `restore_many` only (a listing per file is O(N x
/// trash)).
#[test]
fn ac_sel_6_one_listing_for_undo_all() {
    let src = include_str!("trash.rs");
    assert_eq!(src.matches("list().map_err").count(), 1);
    assert!(src.find("list().map_err").unwrap() > src.find("fn restore_many(paths").unwrap());
}
