// SPDX-License-Identifier: GPL-3.0-or-later
use super::*;
use crate::apply::swap::swap_file;
use crate::test_support::scratch;

fn swapped(d: &Path) -> (PathBuf, Vec<Entry>) {
    let live = d.join("nyra");
    std::fs::write(&live, "old").unwrap();
    std::fs::write(d.join("new"), "new").unwrap();
    let done = swap_file(&live, &d.join("new"), &mut || Ok(())).unwrap();
    (live, done)
}

/// AC-UPD-6: a new version that never confirms is replaced by the `.old` copy on the third start.
#[test]
fn ac_upd_6_two_unconfirmed_starts_then_the_old_copy_returns() {
    let d = scratch("pending-crash");
    let updates = d.join("updates");
    let (live, done) = swapped(&d);
    record(&updates, done).unwrap();
    assert_eq!(on_start(&updates), Start::Probation);
    assert_eq!(on_start(&updates), Start::Probation);
    assert_eq!(std::fs::read_to_string(&live).unwrap(), "new");
    assert_eq!(on_start(&updates), Start::RolledBack);
    assert_eq!(std::fs::read_to_string(&live).unwrap(), "old");
    assert_eq!(on_start(&updates), Start::Normal, "the journal is gone");
}

/// AC-UPD-1 (c): after a good start the `.old` files are gone and the journal too.
#[test]
fn ac_upd_1_confirm_deletes_the_old_copies() {
    let d = scratch("pending-ok");
    let updates = d.join("updates");
    let (live, done) = swapped(&d);
    record(&updates, done).unwrap();
    assert_eq!(on_start(&updates), Start::Probation);
    confirm(&updates);
    assert!(!d.join("nyra.old").exists());
    assert_eq!(std::fs::read_to_string(&live).unwrap(), "new");
    assert_eq!(on_start(&updates), Start::Normal);
}

/// A failed journal write (full disk, crash) keeps the old record: the rollback still works.
#[test]
fn ac_upd_6_a_failed_journal_write_keeps_the_old_record() {
    let d = scratch("pending-atomic");
    let updates = d.join("updates");
    let (live, done) = swapped(&d);
    record(&updates, done).unwrap();
    // the next write dies half way
    let err = crate::atomic_file::write_with(&file(&updates), |f| {
        use std::io::Write;
        f.write_all(b"{\"entries\":[")?;
        Err(std::io::Error::other("disk full"))
    });
    assert!(err.is_err());
    assert_eq!(read(&updates).unwrap().starts, 0, "the record is whole");
    assert_eq!(on_start(&updates), Start::Probation);
    assert_eq!(on_start(&updates), Start::Probation);
    assert_eq!(on_start(&updates), Start::RolledBack);
    assert_eq!(std::fs::read_to_string(&live).unwrap(), "old");
}

/// RC break: when a start cannot be counted (full disk, read-only folder) the new version is not
/// left on probation for ever: the old copy comes back.
#[cfg(unix)]
#[test]
fn rc_a_start_that_cannot_be_counted_rolls_back() {
    use std::os::unix::fs::PermissionsExt;
    let d = scratch("pending-ro");
    let updates = d.join("updates");
    let (live, done) = swapped(&d);
    record(&updates, done).unwrap();
    let ro = std::fs::Permissions::from_mode(0o555);
    std::fs::set_permissions(&updates, ro).unwrap();
    // (root writes anyway: nothing to test there)
    let can_write = std::fs::write(updates.join("probe"), b"x").is_ok();
    let got = (!can_write).then(|| on_start(&updates));
    std::fs::set_permissions(&updates, std::fs::Permissions::from_mode(0o755)).unwrap();
    if let Some(got) = got {
        assert_eq!(got, Start::RolledBack);
        assert_eq!(std::fs::read_to_string(&live).unwrap(), "old");
    }
}
