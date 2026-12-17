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
