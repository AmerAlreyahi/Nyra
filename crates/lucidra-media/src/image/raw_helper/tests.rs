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

/// Re-review 10: the hello names the build (git hash), so a helper of another build of the same
/// version is refused.
#[test]
fn rereview_10_the_hello_carries_the_build_id_and_another_build_is_refused() {
    use super::codec::{encode_hello, is_current_hello};
    let id = lucidra_core::helper::BUILD_ID;
    assert!(!id.is_empty());
    let hello = encode_hello();
    assert!(
        hello.ends_with(id.as_bytes()),
        "the build id ends the hello"
    );
    assert!(is_current_hello(&hello));
    let mut other = hello.clone();
    *other.last_mut().unwrap() ^= 1; // the same version, another build
    assert!(!is_current_hello(&other));
}

/// Re-review 11: the "no job object" notice is said once, however many helpers start.
#[test]
fn rereview_11_the_job_object_notice_is_written_once() {
    let once = std::sync::Once::new();
    let mut out = Vec::new();
    for _ in 0..3 {
        super::guard::note_once(&once, &mut out, "no job");
    }
    assert_eq!(String::from_utf8(out).unwrap(), "no job\n");
}
