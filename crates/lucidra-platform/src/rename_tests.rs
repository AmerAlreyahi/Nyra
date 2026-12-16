// SPDX-License-Identifier: GPL-3.0-or-later
use super::*;
use crate::testing::Scratch;
use std::fs;

#[test]
fn ac_tr_3_rename_moves_the_file_in_its_own_folder() {
    let d = Scratch::new("ok");
    let a = d.file("a.jpg", "pixels");
    let to = rename(&a, "b.jpg").unwrap();
    assert_eq!(to, d.0.join("b.jpg"));
    assert!(!a.exists());
    assert_eq!(fs::read_to_string(&to).unwrap(), "pixels");
}

#[test]
fn ac_tr_3_the_same_name_is_a_success_that_touches_nothing() {
    let d = Scratch::new("same");
    let a = d.file("a.jpg", "x");
    assert_eq!(rename(&a, "a.jpg"), Ok(a.clone()));
    assert!(a.exists());
}

#[test]
fn ac_tr_3_a_name_that_exists_is_refused_and_both_files_stay() {
    let d = Scratch::new("exists");
    let a = d.file("a.jpg", "A");
    let b = d.file("b.jpg", "B");
    assert_eq!(rename(&a, "b.jpg"), Err(Failure::Exists));
    assert_eq!(fs::read_to_string(&a).unwrap(), "A");
    assert_eq!(fs::read_to_string(&b).unwrap(), "B");
}

#[test]
fn ac_tr_3_a_missing_file_is_missing() {
    let d = Scratch::new("gone");
    assert_eq!(
        rename(&d.0.join("nope.jpg"), "x.jpg"),
        Err(Failure::Missing)
    );
}

#[test]
fn ac_tr_3_refused_names_leave_the_file_untouched() {
    let d = Scratch::new("refused");
    let a = d.file("a.jpg", "A");
    for (name, rules) in [
        ("", Rules::UNIX),
        ("x/y.jpg", Rules::UNIX),
        ("x\0.jpg", Rules::UNIX),
        ("a:b.jpg", Rules::WINDOWS),
        ("CON.jpg", Rules::WINDOWS),
        ("a.jpg.", Rules::WINDOWS),
    ] {
        let r = rename_under(&a, name, rules);
        assert!(matches!(r, Err(Failure::Name(_))), "{name:?}: {r:?}");
        assert!(a.exists(), "{name:?}");
    }
    let long = "x".repeat(256);
    assert_eq!(
        rename(&a, &long),
        Err(Failure::Name(names::Refusal::TooLong))
    );
    assert_eq!(fs::read_dir(&d.0).unwrap().count(), 1);
}

#[test]
fn ac_tr_5_arabic_emoji_and_rtl_mark_names_rename_and_come_back() {
    let d = Scratch::new("hostile");
    let mut at = d.file("a.jpg", "A");
    for name in ["صورة العائلة.jpg", "📷 رحلة.jpg", "x\u{200F}y.jpg", "a.jpg"] {
        at = rename(&at, name).unwrap();
        assert_eq!(at.file_name().unwrap().to_str().unwrap(), name);
        assert_eq!(fs::read_to_string(&at).unwrap(), "A");
    }
}

#[cfg(unix)]
#[test]
fn ac_tr_5_a_non_utf8_file_name_renames_to_a_clean_one() {
    use std::os::unix::ffi::OsStrExt;
    let d = Scratch::new("bytes");
    if !crate::testing::byte_names(&d) {
        return;
    }
    let odd = d.0.join(std::ffi::OsStr::from_bytes(b"caf\xe9.jpg"));
    fs::write(&odd, "A").unwrap();
    let to = rename(&odd, "café.jpg").unwrap();
    assert_eq!(fs::read_to_string(to).unwrap(), "A");
    assert!(!odd.exists());
}

#[cfg(unix)]
#[test]
fn ac_tr_3_a_read_only_folder_refuses_and_changes_nothing() {
    use std::os::unix::fs::PermissionsExt;
    let d = Scratch::new("ro");
    let a = d.file("a.jpg", "A");
    fs::set_permissions(&d.0, fs::Permissions::from_mode(0o555)).unwrap();
    // (a superuser ignores the mode: nothing to prove there)
    if fs::write(d.0.join("probe"), "").is_ok() {
        eprintln!("SKIPPED: running with rights that ignore a read-only folder");
        return;
    }
    assert_eq!(rename(&a, "b.jpg"), Err(Failure::Denied));
    assert!(a.exists());
}

#[test]
fn ac_tr_3_a_symlink_name_that_resolves_to_the_same_target_is_not_replaced() {
    // two links to one file are two names: renaming one onto the other would replace it
    #[cfg(unix)]
    {
        let d = Scratch::new("links");
        let t = d.file("t.jpg", "T");
        let (a, b) = (d.0.join("a.jpg"), d.0.join("b.jpg"));
        std::os::unix::fs::symlink(&t, &a).unwrap();
        std::os::unix::fs::symlink(&t, &b).unwrap();
        assert_eq!(rename(&a, "b.jpg"), Err(Failure::Exists));
        assert!(a.symlink_metadata().is_ok());
    }
}

#[test]
fn ac_tr_3_a_case_only_rename_is_allowed_where_both_spellings_are_one_file() {
    let d = Scratch::new("case");
    let a = d.file("photo.jpg", "A");
    let to = rename(&a, "PHOTO.JPG").unwrap();
    let names: Vec<_> = fs::read_dir(&d.0)
        .unwrap()
        .flatten()
        .map(|e| e.file_name())
        .collect();
    assert_eq!(names, vec![to.file_name().unwrap().to_owned()]);
}

/// Review finding 1 (data loss): `a.jpg` is a link to the real `A.jpg`. Both spell one name in
/// lower case and resolve to one target, but they are two entries: renaming the link onto the real
/// photo must be refused, never replace the photo with the link.
#[cfg(unix)]
#[test]
fn ac_tr_3_a_link_is_not_the_file_it_points_to() {
    let d = Scratch::new("link");
    if !crate::testing::case_sensitive(&d) {
        return;
    }
    let real = d.file("A.jpg", "REAL PHOTO");
    let link = d.0.join("a.jpg");
    std::os::unix::fs::symlink("A.jpg", &link).unwrap();
    assert_eq!(rename(&link, "A.jpg"), Err(Failure::Exists));
    assert_eq!(fs::read_to_string(&real).unwrap(), "REAL PHOTO");
    assert!(
        fs::symlink_metadata(&real).unwrap().is_file(),
        "still the file"
    );
    assert!(
        fs::symlink_metadata(&link).unwrap().is_symlink(),
        "still the link"
    );
}
/// Two hard links (two entries, one inode) are two files too: a case-sensitive disk keeps both.
#[cfg(unix)]
#[test]
fn ac_tr_3_two_hard_links_are_refused_and_both_stay() {
    let d = Scratch::new("hard");
    if !crate::testing::case_sensitive(&d) {
        return;
    }
    let a = d.file("a.jpg", "X");
    let b = d.0.join("A.jpg");
    fs::hard_link(&a, &b).unwrap();
    assert_eq!(rename(&a, "A.jpg"), Err(Failure::Exists));
    assert!(a.exists() && b.exists());
}

/// Review finding 2: the no-replace move itself never replaces (what closes the look-then-rename gap).
#[test]
fn ac_tr_3_the_move_never_replaces() {
    let d = Scratch::new("noreplace");
    let a = d.file("a.jpg", "A");
    let b = d.file("b.jpg", "B");
    let e = crate::noreplace::rename(&a, &b).unwrap_err();
    assert_eq!(e.kind(), std::io::ErrorKind::AlreadyExists);
    assert_eq!(fs::read_to_string(&a).unwrap(), "A");
    assert_eq!(fs::read_to_string(&b).unwrap(), "B");
    let c = d.0.join("c.jpg");
    crate::noreplace::rename(&a, &c).unwrap();
    assert!(!a.exists());
    assert_eq!(fs::read_to_string(&c).unwrap(), "A");
}

/// The case-only path (two steps through a temp name) renames, leaves no temp name behind, and
/// refuses when another entry has the exact new name.
#[test]
fn ac_tr_3_a_case_only_change_goes_through_a_temp_name() {
    let d = Scratch::new("case");
    let a = d.file("a.jpg", "A");
    let to = d.0.join("A.jpg");
    case_only(&a, &to).unwrap();
    assert_eq!(fs::read_to_string(&to).unwrap(), "A");
    let names: Vec<_> = fs::read_dir(&d.0)
        .unwrap()
        .flatten()
        .map(|e| e.file_name())
        .collect();
    assert_eq!(names.len(), 1, "no temp name left: {names:?}");
    // another entry holds the exact new name: refused, both stay. Only where this folder tells
    // `b.jpg` from `B.jpg` (probed, not assumed from the OS: Linux can mount case-insensitive
    // disks); on a case-insensitive one they are a single file and this setup is impossible.
    if crate::testing::case_sensitive(&d) {
        let d2 = Scratch::new("case2");
        let a = d2.file("b.jpg", "A");
        let other = d2.file("B.jpg", "OTHER");
        assert_eq!(case_only(&a, &other), Err(Failure::Exists));
        assert_eq!(fs::read_to_string(&a).unwrap(), "A");
        assert_eq!(fs::read_to_string(&other).unwrap(), "OTHER");
    }
}

/// The fallback for a filesystem without the no-replace flag: link, then drop the old name; and it
/// still refuses a taken name.
#[cfg(any(target_os = "linux", target_os = "macos"))]
#[test]
fn ac_tr_3_the_link_fallback_moves_and_never_replaces() {
    use std::ffi::CString;
    use std::os::unix::ffi::OsStrExt;
    let d = Scratch::new("fallback");
    let c = |p: &std::path::Path| CString::new(p.as_os_str().as_bytes()).unwrap();
    let (a, b, n) = (
        d.file("a.jpg", "A"),
        d.file("b.jpg", "B"),
        d.0.join("n.jpg"),
    );
    let e = crate::noreplace::link_then_unlink(&c(&a), &c(&b)).unwrap_err();
    assert_eq!(e.kind(), std::io::ErrorKind::AlreadyExists);
    assert_eq!(fs::read_to_string(&b).unwrap(), "B");
    crate::noreplace::link_then_unlink(&c(&a), &c(&n)).unwrap();
    assert!(!a.exists());
    assert_eq!(fs::read_to_string(&n).unwrap(), "A");
}

/// Review finding 9: an Undo gives back the exact old name, even when it is not UTF-8.
#[cfg(unix)]
#[test]
fn ac_tr_5_rename_back_restores_a_non_utf8_name_byte_for_byte() {
    use std::ffi::OsString;
    use std::os::unix::ffi::OsStringExt;
    let d = Scratch::new("back");
    if !crate::testing::byte_names(&d) {
        return;
    }
    let odd = d.0.join(OsString::from_vec(b"caf\xe9.jpg".to_vec()));
    fs::write(&odd, "X").unwrap();
    let to = rename(&odd, "clean.jpg").unwrap();
    assert_eq!(rename_back(&to, &odd), Ok(odd.clone()));
    assert!(odd.exists() && !to.exists());
    // a taken old name is refused, nothing is replaced
    fs::write(&to, "Y").unwrap();
    assert_eq!(rename_back(&to, &odd), Err(Failure::Exists));
    assert_eq!(fs::read_to_string(&odd).unwrap(), "X");
}

/// Review (re-review) finding: the link fallback never loses the file when dropping the old name
/// "fails": ENOENT after a real unlink (a retried unlink) is success and keeps the new name; a
/// failure after the old name is gone keeps the new name; a failure with the old name still there
/// takes the new name away again, leaving exactly the original.
#[cfg(any(target_os = "linux", target_os = "macos"))]
#[test]
fn ac_tr_3_the_link_fallback_never_drops_the_only_copy() {
    use std::ffi::CString;
    use std::os::unix::ffi::OsStrExt;
    let c = |p: &std::path::Path| CString::new(p.as_os_str().as_bytes()).unwrap();
    let real_unlink = |p: &std::ffi::CStr| {
        fs::remove_file(std::path::Path::new(std::ffi::OsStr::from_bytes(
            p.to_bytes(),
        )))
    };
    let err = |code: i32| Err(std::io::Error::from_raw_os_error(code));
    // 1. the unlink worked but answered ENOENT (a retry): success, the new name is the only copy
    let d = Scratch::new("enoent");
    let (a, n) = (d.file("a.jpg", "A"), d.0.join("n.jpg"));
    let r = crate::noreplace::link_then_unlink_with(&c(&a), &c(&n), &|p| {
        real_unlink(p).unwrap();
        err(libc::ENOENT)
    });
    assert!(r.is_ok());
    assert_eq!(fs::read_to_string(&n).unwrap(), "A");
    // 2. the unlink worked, then reported EIO: the old name is gone, so the new one stays
    let d = Scratch::new("eio");
    let (a, n) = (d.file("a.jpg", "A"), d.0.join("n.jpg"));
    let r = crate::noreplace::link_then_unlink_with(&c(&a), &c(&n), &|p| {
        real_unlink(p).unwrap();
        err(libc::EIO)
    });
    assert!(r.is_err());
    assert_eq!(
        fs::read_to_string(&n).unwrap(),
        "A",
        "the only copy is never dropped"
    );
    // 3. the unlink failed and the old name is still there: back to exactly the original
    let d = Scratch::new("eacces");
    let (a, n) = (d.file("a.jpg", "A"), d.0.join("n.jpg"));
    let r = crate::noreplace::link_then_unlink_with(&c(&a), &c(&n), &|_| err(libc::EACCES));
    assert!(r.is_err());
    assert_eq!(fs::read_to_string(&a).unwrap(), "A");
    assert!(!n.exists());
}
