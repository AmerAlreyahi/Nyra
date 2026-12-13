// SPDX-License-Identifier: GPL-3.0-or-later
//! Unit tests of the helper's temp-file guard (round 3, finding 8).
#![cfg(unix)]
use std::os::unix::fs::{MetadataExt, symlink};

use super::guard::{TempGuard, open_for_write};

#[test]
fn round3_8_temp_file_is_private_unpredictable_and_removed_on_drop() {
    let (a, b) = (TempGuard::new().unwrap(), TempGuard::new().unwrap());
    assert_ne!(a.0, b.0);
    let md = std::fs::metadata(&a.0).unwrap();
    assert_eq!(md.mode() & 0o777, 0o600);
    let dir = std::fs::metadata(a.0.parent().unwrap()).unwrap();
    assert_eq!(dir.mode() & 0o777, 0o700);
    let path = a.0.clone();
    drop(a);
    assert!(!path.exists());
}

#[test]
fn round3_8_helper_refuses_a_planted_symlink_and_never_touches_its_target() {
    let guard = TempGuard::new().unwrap();
    let victim = guard.0.with_extension("victim");
    std::fs::write(&victim, b"precious").unwrap();
    let link = guard.0.with_extension("link");
    symlink(&victim, &link).unwrap();
    assert!(open_for_write(&link).is_err(), "symlink must be refused");
    assert_eq!(std::fs::read(&victim).unwrap(), b"precious");
    // a missing file is not created either
    let missing = guard.0.with_extension("missing");
    assert!(open_for_write(&missing).is_err());
    assert!(!missing.exists());
    let _ = std::fs::remove_file(victim);
    let _ = std::fs::remove_file(link);
}
