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
    assert_eq!(std::fs::read_to_string(&a).unwrap(), "pixels");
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

/// AC-TRASH-6: trash → one listing gives the handle → restore by handle, no listing, bytes intact;
/// a second restore is `Exists`; the handle says it is gone afterwards.
#[cfg(not(target_os = "macos"))]
#[test]
fn ac_trash_6_handle_round_trip_restore() {
    let d = Scratch::new("hnd");
    if !has_trash(&d) {
        return;
    }
    let a = d.file("a.jpg", "A");
    let m = trash(&a).unwrap();
    assert!(m.size == 1 && m.at_ms > 0);
    let h = handles(&[(a.clone(), m.at_ms)])
        .remove(0)
        .expect("found in the listing");
    assert_eq!(state(&h), Where::InTrash);
    let e = Entry {
        handle: h.clone(),
        path: a.clone(),
        at_ms: m.at_ms,
    };
    assert_eq!(restore_exact(std::slice::from_ref(&e)), [Ok(())]);
    assert_eq!(fs::read_to_string(&a).unwrap(), "A");
    assert_eq!(state(&h), Where::Gone);
    assert_eq!(restore_exact(&[e]), [Err(Failure::Exists)]);
    forget(&a);
}

/// RC break H2: one path trashed twice gives each row its own OS item (Linux listed every item as
/// deleted at -1 and gave both rows the first one: Restore or the 30-day purge hit the other file).
#[cfg(not(target_os = "macos"))]
#[test]
fn rc_h2_two_trashed_twins_get_their_own_handles() {
    let d = Scratch::new("twin-handles");
    if !has_trash(&d) {
        return;
    }
    let a = d.file("a.jpg", "one");
    let m1 = trash(&a).unwrap();
    std::thread::sleep(std::time::Duration::from_millis(1100));
    d.file("a.jpg", "two");
    let m2 = trash(&a).unwrap();
    // (the listing knows when each was deleted: Linux without `jiff` says -1 for every item)
    let times: Vec<i64> = ::trash::os_limited::list()
        .unwrap()
        .iter()
        .filter(|i| i.original_path() == a)
        .map(|i| i.time_deleted)
        .collect();
    assert!(
        times.len() == 2 && times.iter().all(|t| *t > 0),
        "{times:?}"
    );
    let got = handles(&[(a.clone(), m1.at_ms), (a.clone(), m2.at_ms)]);
    let (h1, h2) = (got[0].clone().unwrap(), got[1].clone().unwrap());
    assert_ne!(h1, h2, "one OS item for two rows");
    // the row of the newer file purges the newer file only
    let e2 = Entry {
        handle: h2,
        path: a.clone(),
        at_ms: m2.at_ms,
    };
    assert_eq!(purge_exact(&[e2]), [Ok(())]);
    assert_eq!(state(&h1), Where::InTrash, "the older item is untouched");
    let e1 = Entry {
        handle: h1,
        path: a.clone(),
        at_ms: m1.at_ms,
    };
    assert_eq!(restore_exact(&[e1]), [Ok(())]);
    assert_eq!(fs::read_to_string(&a).unwrap(), "one");
    forget(&a);
}

/// AC-TRASH-5: purge deletes the OS trash item for good, and only inside a trash.
#[cfg(not(target_os = "macos"))]
#[test]
fn ac_trash_5_purge_only_inside_trash() {
    let d = Scratch::new("prg");
    if !has_trash(&d) {
        return;
    }
    let a = d.file("a.jpg", "A");
    let m = trash(&a).unwrap();
    let h = handles(&[(a.clone(), m.at_ms)]).remove(0).unwrap();
    // a handle that is a user's file is refused, and the file is untouched
    let keep = d.file("keep.txt", "K");
    let bad = Entry {
        handle: keep.to_string_lossy().as_bytes().to_vec(),
        path: keep.clone(),
        at_ms: 0,
    };
    assert_eq!(purge_exact(&[bad]), [Err(Failure::UnsafePath)]);
    assert!(keep.exists());
    let e = Entry {
        handle: h.clone(),
        path: a.clone(),
        at_ms: m.at_ms,
    };
    assert_eq!(purge_exact(std::slice::from_ref(&e)), [Ok(())]);
    assert_eq!(state(&h), Where::Gone);
    assert!(
        restore_exact(std::slice::from_ref(&e))[0].is_err(),
        "nothing left to restore"
    );
    // an item that is already gone purges as Ok (its row just goes)
    assert_eq!(purge_exact(&[e]), [Ok(())]);
}

/// AC-TRASH-6 (macOS): `trashItemAtURL:resultingItemURL:` gives the handle, restore moves the item
/// back with its bytes, never over a file that took the place; purge deletes only inside a trash.
/// If the OS refuses (privacy protection) the test says so and passes: that is the "Show in
/// Trash" case, and CI's log shows which one it was.
#[cfg(target_os = "macos")]
#[test]
fn ac_trash_6_macos_roundtrip() {
    let d = Scratch::new("mac");
    if !has_trash(&d) {
        return;
    }
    let a = d.file("a.jpg", "pixels");
    let m = trash(&a).unwrap();
    assert!(!a.exists());
    let h = m.handle.clone().expect("the move returns the item's URL");
    assert!(purge::inside_a_trash(&h), "{}", String::from_utf8_lossy(&h));
    let e = Entry {
        handle: h.clone(),
        path: a.clone(),
        at_ms: m.at_ms,
    };
    match state(&h) {
        Where::InTrash => {}
        other => {
            eprintln!("MACOS TRASH: stat of the handle says {other:?} (privacy protection?)");
            return;
        }
    }
    match restore_exact(std::slice::from_ref(&e)).remove(0) {
        Ok(()) => {
            assert_eq!(std::fs::read_to_string(&a).unwrap(), "pixels");
            eprintln!("MACOS TRASH: restore by handle works");
            // purge of a second item, and a handle outside a trash is refused
            let b = d.file("b.jpg", "B");
            let mb = trash(&b).unwrap();
            let eb = Entry {
                handle: mb.handle.unwrap(),
                path: b.clone(),
                at_ms: mb.at_ms,
            };
            assert_eq!(purge_exact(std::slice::from_ref(&eb)), [Ok(())]);
            let keep = d.file("keep.txt", "K");
            let bad = Entry {
                handle: keep.to_string_lossy().as_bytes().to_vec(),
                path: keep.clone(),
                at_ms: 0,
            };
            assert_eq!(purge_exact(&[bad]), [Err(Failure::UnsafePath)]);
            assert!(keep.exists());
            forget(&a);
        }
        Err(why) => eprintln!("MACOS TRASH: restore refused ({why:?}): Show in Trash"),
    }
}
