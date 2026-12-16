// SPDX-License-Identifier: GPL-3.0-or-later
//! Rename A: the Lucidra → Nyra folder move, every case.
use super::*;
use std::fs;

fn tmp(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("nyra-migrate-{tag}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d).unwrap();
    d
}

fn old_dir(root: &Path) -> PathBuf {
    let old = root.join("lucidra");
    fs::create_dir_all(old.join("cache/thumbs")).unwrap();
    fs::write(old.join("library.db"), b"catalog").unwrap();
    fs::write(old.join("cache/thumbs/a"), b"thumb").unwrap();
    old
}

fn real(a: &Path, b: &Path) -> io::Result<()> {
    fs::rename(a, b)
}

#[test]
fn fresh_install_does_nothing() {
    let root = tmp("fresh");
    let out = migrate_dir(&root.join("lucidra"), &root.join("nyra"), real);
    assert_eq!(out, Outcome::Skipped);
    assert!(!root.join("nyra").exists());
}

#[test]
fn old_folder_is_renamed() {
    let root = tmp("rename");
    let old = old_dir(&root);
    let new = root.join("nyra");
    assert_eq!(migrate_dir(&old, &new, real), Outcome::Renamed);
    assert_eq!(fs::read(new.join("library.db")).unwrap(), b"catalog");
    assert_eq!(fs::read(new.join("cache/thumbs/a")).unwrap(), b"thumb");
    assert!(!old.exists());
}

#[test]
fn both_exist_keeps_nyra_and_leaves_lucidra_alone() {
    let root = tmp("both");
    let old = old_dir(&root);
    let new = root.join("nyra");
    fs::create_dir_all(&new).unwrap();
    fs::write(new.join("library.db"), b"newer").unwrap();
    assert_eq!(migrate_dir(&old, &new, real), Outcome::Skipped);
    assert_eq!(fs::read(new.join("library.db")).unwrap(), b"newer");
    assert_eq!(fs::read(old.join("library.db")).unwrap(), b"catalog");
}

#[test]
fn failed_rename_copies_verifies_and_keeps_the_old_folder() {
    let root = tmp("copy");
    let old = old_dir(&root);
    let new = root.join("nyra");
    let out = migrate_dir(&old, &new, |_, _| Err(io::Error::other("cross-device")));
    assert!(
        matches!(out, Outcome::Copied(ref why) if why.contains("cross-device")),
        "{out:?}"
    );
    assert_eq!(fs::read(new.join("cache/thumbs/a")).unwrap(), b"thumb");
    assert_eq!(fs::read(old.join("library.db")).unwrap(), b"catalog");
    assert!(!root.join("nyra.migrating").exists());
}

#[cfg(unix)]
#[test]
fn failed_rename_and_failed_copy_leave_the_old_folder_untouched() {
    use std::os::unix::fs::PermissionsExt;
    let root = tmp("fail");
    let old = old_dir(&root);
    // (a file nobody can read: the copy stops there)
    let locked = old.join("locked");
    fs::write(&locked, b"x").unwrap();
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o000)).unwrap();
    if fs::read(&locked).is_ok() {
        return; // running as root: permissions do not stop the copy
    }
    let new = root.join("nyra");
    let out = migrate_dir(&old, &new, |_, _| Err(io::Error::other("busy")));
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o644)).unwrap();
    assert!(matches!(out, Outcome::Failed(_)), "{out:?}");
    assert!(!new.exists() && !root.join("nyra.migrating").exists());
    assert_eq!(fs::read(old.join("library.db")).unwrap(), b"catalog");
    assert_eq!(fs::read(old.join("cache/thumbs/a")).unwrap(), b"thumb");
}

#[test]
fn a_copy_that_does_not_match_is_refused() {
    let root = tmp("verify");
    let (a, b) = (root.join("a"), root.join("b"));
    fs::create_dir_all(&a).unwrap();
    fs::create_dir_all(&b).unwrap();
    fs::write(a.join("f"), b"12345").unwrap();
    fs::write(b.join("f"), b"123").unwrap();
    assert!(!same_tree(&a, &b).unwrap());
    fs::write(b.join("f"), b"12345").unwrap();
    assert!(same_tree(&a, &b).unwrap());
}
