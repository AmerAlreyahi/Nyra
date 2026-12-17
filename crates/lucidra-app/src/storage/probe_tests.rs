// SPDX-License-Identifier: GPL-3.0-or-later
use super::*;

/// AC-ACT-6d/e: roots on one volume share a drive row; the database size counts the catalog file
/// and its write-ahead log; an unreadable data folder is "—" (None), never a guess.
#[test]
fn ac_act_6d_probe_groups_roots_by_volume_and_sizes_the_database() {
    let base = std::env::temp_dir().join(format!("nyra-probe-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let (a, b) = (base.join("a"), base.join("b"));
    std::fs::create_dir_all(&a).unwrap();
    std::fs::create_dir_all(&b).unwrap();
    std::fs::write(base.join(lucidra_library::db::FILE), [0u8; 100]).unwrap();
    std::fs::write(base.join("library.db-wal"), [0u8; 20]).unwrap();
    let p = read(&[a, b], &base);
    assert_eq!(p.drives.len(), 1, "one volume: {:?}", p.drives);
    assert_eq!(p.drives[0].roots, vec![0, 1]);
    assert_eq!(p.db, Some(120));
    assert!(p.capacity().is_some_and(|c| c > 0));
    assert_eq!(read(&[], &base.join("nope")).db, None);
    let _ = std::fs::remove_dir_all(&base);
}
