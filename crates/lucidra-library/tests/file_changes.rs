// SPDX-License-Identifier: GPL-3.0-or-later
//! The file-change scenario suite (docs/specs/stable-identity.md, ADR 0024 "Guards"): what the
//! catalog does when files are edited, renamed, moved, deleted, restored, copied, or when a drive
//! is not there, on real files in a temp folder through the real scan. Every scenario asserts that
//! no user data (the favourite) is lost before the purge time. A new way of losing data found
//! later is a new scenario here, not a one-off test.
mod common;

use common::*;
use lucidra_library::identity::missing::{ScanEnd, Swept};

const DAY_MS: i64 = 24 * 60 * 60 * 1000;

/// One favourite photo `a.jpg` in a fresh root, scanned: (rig, root id, folder, item id).
fn one(name: &str) -> (Rig, i64, std::path::PathBuf, String) {
    let mut rig = Rig::new(name);
    let (id, dir) = rig.root("lib");
    write(&dir.join("a.jpg"), &jpeg(8, 6, 1), 10);
    rig.scan(id, &dir);
    let item = rig.item(id, "a.jpg").expect("indexed");
    rig.favorite(&item, true);
    (rig, id, dir, item)
}

// ---- AC-ID-1: an edit in another app keeps the item (bugs 1, 8) ----

#[test]
fn ac_id_1_edit_that_changes_the_size_keeps_item_favourite_and_refreshes_facts() {
    let (mut rig, id, dir, item) = one("edit-size");
    let before: String = rig.sql("SELECT content_id FROM assets");
    write(&dir.join("a.jpg"), &jpeg(16, 12, 2), 20); // a crop: other size, other pixels
    let s = rig.scan(id, &dir);
    assert_eq!(s.read, 1);
    assert_eq!(rig.items(), 1, "no second item");
    assert_eq!(
        rig.item(id, "a.jpg"),
        Some(item.clone()),
        "the same item id"
    );
    assert!(rig.is_favorite(&item));
    assert_ne!(rig.sql::<String>("SELECT content_id FROM assets"), before);
    assert_eq!(
        rig.sql::<i64>("SELECT width FROM assets"),
        16,
        "facts re-read"
    );
    // the catalog hands the views the new content id (the thumbnail's key) and the item's own id
    let cat = rig.catalog();
    assert_eq!(cat.items.len(), 1);
    assert_ne!(lucidra_library::ident::hex(&cat.items[0].id), item);
    assert_eq!(lucidra_library::ident::hex(&cat.item_id(0)), item);
    assert!(cat.items[0].favorite);
}

#[test]
fn ac_id_1_edit_that_keeps_the_size_but_changes_the_first_64_kib_keeps_the_item() {
    let (mut rig, id, dir, item) = one("edit-same-size");
    let mut b = jpeg(8, 6, 1);
    let n = b.len();
    b[n / 2] ^= 0xff; // (inside the picture data: same size, other bytes)
    write(&dir.join("a.jpg"), &b, 20);
    let before: String = rig.sql("SELECT content_id FROM assets");
    rig.scan(id, &dir);
    assert_eq!(rig.items(), 1);
    assert_eq!(rig.item(id, "a.jpg"), Some(item.clone()));
    assert!(rig.is_favorite(&item));
    assert_ne!(rig.sql::<String>("SELECT content_id FROM assets"), before);
}

#[test]
fn ac_id_1_edit_saved_through_a_temp_file_renamed_over_the_original_keeps_the_item() {
    let (mut rig, id, dir, item) = one("edit-temp");
    write(&dir.join("a.tmp"), &jpeg(10, 10, 3), 30);
    std::fs::rename(dir.join("a.tmp"), dir.join("a.jpg")).unwrap(); // (a new inode)
    rig.scan(id, &dir);
    assert_eq!(rig.items(), 1);
    assert_eq!(rig.item(id, "a.jpg"), Some(item.clone()));
    assert!(rig.is_favorite(&item));
}

#[test]
fn ac_id_1_arabic_file_name_edit_keeps_the_item() {
    let mut rig = Rig::new("edit-arabic");
    let (id, dir) = rig.root("lib");
    let name = "صورة.jpg";
    write(&dir.join(name), &jpeg(8, 6, 1), 10);
    rig.scan(id, &dir);
    let item = rig.item(id, name).unwrap();
    rig.favorite(&item, true);
    write(&dir.join(name), &jpeg(9, 9, 2), 20);
    rig.scan(id, &dir);
    assert_eq!(rig.item(id, name), Some(item.clone()));
    assert!(rig.is_favorite(&item));
    assert_eq!(rig.items(), 1);
}

// ---- AC-ID-2: Viewer Del + Undo (bug 2) ----

#[test]
fn ac_id_2_deleted_then_undone_is_the_same_favourite_and_nothing_is_read() {
    let (mut rig, id, dir, item) = one("undo");
    let trash = rig.base.join("trash");
    std::fs::create_dir_all(&trash).unwrap();
    std::fs::rename(dir.join("a.jpg"), trash.join("a.jpg")).unwrap(); // Del
    rig.scan(id, &dir);
    assert_eq!(rig.items(), 1, "its row still exists");
    assert_eq!(rig.missing(), 1, "and is marked missing");
    assert!(rig.catalog().items.is_empty(), "hidden from the grid");
    assert!(rig.is_favorite(&item));
    std::fs::rename(trash.join("a.jpg"), dir.join("a.jpg")).unwrap(); // Undo
    let s = rig.scan(id, &dir);
    assert_eq!(s.read, 0, "size and time are the old ones: no file is read");
    assert_eq!(rig.item(id, "a.jpg"), Some(item.clone()));
    assert!(rig.is_favorite(&item));
    assert_eq!(rig.missing(), 0);
    assert_eq!(rig.catalog().items.len(), 1);
}

#[test]
fn ac_id_2_undone_with_a_new_modified_time_is_still_the_same_item() {
    let (mut rig, id, dir, item) = one("undo-time");
    let bytes = std::fs::read(dir.join("a.jpg")).unwrap();
    std::fs::remove_file(dir.join("a.jpg")).unwrap();
    rig.scan(id, &dir);
    write(&dir.join("a.jpg"), &bytes, 99); // (restored by a tool that sets the time to now)
    rig.scan(id, &dir);
    assert_eq!(rig.item(id, "a.jpg"), Some(item.clone()));
    assert!(rig.is_favorite(&item));
    assert_eq!(rig.items(), 1);
}

// ---- AC-ID-3: restore outside Nyra, after a restart (bug 3) ----

#[test]
fn ac_id_3_restored_to_the_same_path_after_a_restart_is_the_same_favourite() {
    let (mut rig, id, dir, item) = one("restore-same");
    let bin = rig.base.join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    std::fs::rename(dir.join("a.jpg"), bin.join("a.jpg")).unwrap();
    rig.scan(id, &dir);
    let mut rig = rig.restart();
    std::fs::rename(bin.join("a.jpg"), dir.join("a.jpg")).unwrap();
    rig.scan(id, &dir);
    assert_eq!(rig.item(id, "a.jpg"), Some(item.clone()));
    assert!(rig.is_favorite(&item));
    assert_eq!(rig.items(), 1);
}

#[test]
fn ac_id_3_restored_into_another_folder_of_the_root_is_the_same_favourite() {
    let (mut rig, id, dir, item) = one("restore-other");
    let bin = rig.base.join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    std::fs::rename(dir.join("a.jpg"), bin.join("a.jpg")).unwrap();
    rig.scan(id, &dir);
    let mut rig = rig.restart();
    std::fs::create_dir_all(dir.join("restored")).unwrap();
    std::fs::rename(bin.join("a.jpg"), dir.join("restored/a.jpg")).unwrap();
    let s = rig.scan(id, &dir);
    assert_eq!(rig.item(id, "restored/a.jpg"), Some(item.clone()));
    assert!(rig.is_favorite(&item));
    assert_eq!(rig.items(), 1);
    if has_keys(&dir) {
        assert_eq!(s.read, 0, "found by the OS file key, unread");
    }
}

// ---- AC-ID-4: moves across roots, either order (bug 4); renames without reading ----

fn swap(order_first: usize) -> (Rig, [String; 2], i64, i64) {
    let mut rig = Rig::new(&format!("swap-{order_first}"));
    let r1 = rig.root("r1");
    let r2 = rig.root("r2");
    write(&r1.1.join("a.jpg"), &jpeg(8, 6, 1), 10);
    write(&r2.1.join("b.jpg"), &jpeg(8, 6, 2), 10);
    rig.scan_all(&[r1.clone(), r2.clone()]);
    let a = rig.item(r1.0, "a.jpg").unwrap();
    let b = rig.item(r2.0, "b.jpg").unwrap();
    rig.favorite(&a, true);
    rig.favorite(&b, true);
    std::fs::rename(r1.1.join("a.jpg"), r2.1.join("a.jpg")).unwrap(); // R1 -> R2
    std::fs::rename(r2.1.join("b.jpg"), r1.1.join("b.jpg")).unwrap(); // R2 -> R1
    let mut order = [r1.clone(), r2.clone()];
    if order_first == 1 {
        order.reverse();
    }
    rig.scan_all(&order);
    (rig, [a, b], r1.0, r2.0)
}

#[test]
fn ac_id_4_files_swapped_between_two_roots_keep_their_favourites_in_either_scan_order() {
    for first in [0, 1] {
        let (rig, [a, b], r1, r2) = swap(first);
        assert_eq!(rig.item(r2, "a.jpg"), Some(a.clone()), "order {first}");
        assert_eq!(rig.item(r1, "b.jpg"), Some(b.clone()), "order {first}");
        assert!(rig.is_favorite(&a) && rig.is_favorite(&b), "order {first}");
        assert_eq!(rig.items(), 2, "order {first}");
        assert_eq!(rig.missing(), 0, "order {first}");
    }
}

#[test]
fn ac_id_4_a_file_edited_in_place_and_moved_to_the_other_root_keeps_its_item() {
    let mut rig = Rig::new("edit-move");
    let r1 = rig.root("r1");
    let r2 = rig.root("r2");
    write(&r1.1.join("a.jpg"), &jpeg(8, 6, 1), 10);
    if !has_keys(&r1.1) {
        return; // (no OS key here: an edited and moved file cannot be followed, ADR 0024)
    }
    rig.scan_all(&[r1.clone(), r2.clone()]);
    let a = rig.item(r1.0, "a.jpg").unwrap();
    rig.favorite(&a, true);
    let mut f = std::fs::OpenOptions::new()
        .append(true)
        .open(r1.1.join("a.jpg"))
        .unwrap();
    std::io::Write::write_all(&mut f, b"edited in place").unwrap();
    drop(f);
    stamp(&r1.1.join("a.jpg"), 50);
    std::fs::rename(r1.1.join("a.jpg"), r2.1.join("a.jpg")).unwrap();
    rig.scan_all(&[r1.clone(), r2.clone()]);
    assert_eq!(rig.item(r2.0, "a.jpg"), Some(a.clone()));
    assert!(rig.is_favorite(&a));
    assert_eq!(rig.items(), 1);
}

#[test]
fn ac_id_4_a_renamed_folder_of_a_thousand_photos_rejoins_without_reading_a_file() {
    let mut rig = Rig::new("rename-1000");
    let (id, dir) = rig.root("lib");
    for i in 0..1000u32 {
        write(
            &dir.join(format!("trip/IMG_{i:04}.jpg")),
            &jpeg(8, 6, i),
            10,
        );
    }
    let first = rig.scan(id, &dir);
    assert_eq!(first.read, 1000);
    let item = rig.item(id, "trip/IMG_0007.jpg").unwrap();
    rig.favorite(&item, true);
    std::fs::rename(dir.join("trip"), dir.join("trip 2026")).unwrap();
    let s = rig.scan(id, &dir);
    assert_eq!(rig.item(id, "trip 2026/IMG_0007.jpg"), Some(item.clone()));
    assert!(rig.is_favorite(&item));
    assert_eq!(rig.items(), 1000, "no new item");
    assert_eq!(rig.missing(), 0);
    if has_keys(&dir) {
        assert_eq!((s.read, s.rejoined), (0, 1000), "0 files read");
    }
}

// ---- AC-ID-5: an empty mount point does not sweep (bug 5) ----

fn hundred(name: &str) -> (Rig, i64, std::path::PathBuf) {
    let mut rig = Rig::new(name);
    let (id, dir) = rig.root("lib");
    for i in 0..100u32 {
        write(&dir.join(format!("p{i:03}.jpg")), &jpeg(8, 6, i), 10);
    }
    rig.scan(id, &dir);
    (rig, id, dir)
}

#[test]
fn ac_id_5_an_empty_folder_on_another_volume_takes_the_root_offline_and_sweeps_nothing() {
    let (mut rig, id, dir) = hundred("mount");
    let real: Option<Vec<u8>> = rig.sql("SELECT volume FROM roots");
    assert!(
        real.is_some(),
        "a scan that found files recorded the volume"
    );
    let item = rig.item(id, "p001.jpg").unwrap();
    rig.favorite(&item, true);
    // the drive is unmounted: its mount point is an empty folder on the system drive. (A real
    // mount is not possible in CI: the recorded volume is made to differ instead.)
    rig.exec("UPDATE roots SET volume = x'0102030405060708'");
    let stash = rig.base.join("stash");
    std::fs::rename(&dir, &stash).unwrap();
    std::fs::create_dir(&dir).unwrap();
    let s = rig.scan(id, &dir);
    assert_eq!(s.swept, Swept::Offline);
    assert_eq!(rig.sql::<i64>("SELECT count(*) FROM asset_paths"), 100);
    assert_eq!(rig.sql::<i64>("SELECT count(*) FROM gone_paths"), 0);
    assert_eq!(rig.missing(), 0);
    assert!(rig.is_favorite(&item));
    // the drive is back: nothing changed, so nothing but the scan time is written
    std::fs::remove_dir(&dir).unwrap();
    std::fs::rename(&stash, &dir).unwrap();
    rig.exec("UPDATE roots SET volume = NULL");
    let log: i64 = rig.sql("SELECT count(*) FROM change_log");
    let s = rig.scan(id, &dir);
    assert_eq!((s.read, s.rejoined), (0, 0));
    assert!(matches!(s.swept, Swept::Gone(0)));
    assert_eq!(
        rig.sql::<i64>("SELECT count(*) FROM change_log"),
        log + 1,
        "the scan time"
    );
}

#[test]
fn ac_id_5_control_a_folder_emptied_on_the_same_volume_goes_missing_not_deleted() {
    let (mut rig, id, dir) = hundred("emptied");
    for e in std::fs::read_dir(&dir).unwrap() {
        std::fs::remove_file(e.unwrap().path()).unwrap();
    }
    let s = rig.scan(id, &dir);
    assert_eq!(s.swept, Swept::Gone(100));
    assert_eq!(rig.items(), 100, "kept");
    assert_eq!(rig.missing(), 100);
}

// ---- AC-ID-6: what was not read is not swept (bugs 6, 7) ----

#[test]
fn ac_id_6_files_under_a_folder_the_scan_could_not_list_keep_their_paths() {
    let mut rig = Rig::new("unlisted");
    let (id, dir) = rig.root("lib");
    for i in 0..10u32 {
        write(&dir.join(format!("ok/{i}.jpg")), &jpeg(8, 6, i), 10);
        write(
            &dir.join(format!("locked/{i}.jpg")),
            &jpeg(8, 6, 100 + i),
            10,
        );
    }
    rig.scan(id, &dir);
    let item = rig.item(id, "locked/3.jpg").unwrap();
    rig.favorite(&item, true);
    // (on every OS: the scan's report says `locked` was not listed, and the files are not seen)
    for i in 0..10u32 {
        std::fs::remove_file(dir.join(format!("locked/{i}.jpg"))).unwrap();
    }
    let s = rig.scan_with(id, &dir, |end: &mut ScanEnd| {
        end.unreadable.push("locked".into());
    });
    assert_eq!(s.swept, Swept::Gone(0));
    assert_eq!(rig.item(id, "locked/3.jpg"), Some(item.clone()));
    assert!(rig.is_favorite(&item));
    assert_eq!(rig.missing(), 0);
}

#[cfg(unix)]
#[test]
fn ac_id_6_a_folder_with_no_permission_is_reported_by_the_walk_and_not_swept() {
    use std::os::unix::fs::PermissionsExt;
    let mut rig = Rig::new("mode000");
    let (id, dir) = rig.root("lib");
    for i in 0..10u32 {
        write(&dir.join(format!("ok/{i}.jpg")), &jpeg(8, 6, i), 10);
        write(
            &dir.join(format!("locked/{i}.jpg")),
            &jpeg(8, 6, 100 + i),
            10,
        );
    }
    rig.scan(id, &dir);
    let locked = dir.join("locked");
    std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o000)).unwrap();
    let listable = std::fs::read_dir(&locked).is_ok();
    let s = rig.scan(id, &dir);
    std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o755)).unwrap();
    if listable {
        return; // (running as root: the folder is readable anyway)
    }
    assert_eq!(s.swept, Swept::Gone(0));
    assert_eq!(rig.sql::<i64>("SELECT count(*) FROM asset_paths"), 20);
    assert_eq!(rig.missing(), 0);
}

#[test]
fn ac_id_6_a_known_file_whose_probe_fails_this_time_keeps_its_row_and_facts() {
    let (mut rig, id, dir, item) = one("probe-fails");
    write(&dir.join("a.jpg"), &[0u8; 40], 20); // (zeroed to 40 bytes, same name: no image signature, too long to be taken for a stub)
    let s = rig.scan(id, &dir);
    assert_eq!(s.skipped, 1);
    assert_eq!(rig.item(id, "a.jpg"), Some(item.clone()), "the row stays");
    assert_eq!(
        rig.sql::<i64>("SELECT width FROM assets"),
        8,
        "its old facts"
    );
    assert!(rig.is_favorite(&item));
    assert_eq!(rig.missing(), 0);
    // an unknown file that fails its probe is still not added
    write(&dir.join("new.jpg"), &[0u8; 40], 20);
    rig.scan(id, &dir);
    assert_eq!(rig.item(id, "new.jpg"), None);
    assert_eq!(rig.items(), 1);
}

// ---- AC-ID-7: copies ----

#[test]
fn ac_id_7_copies_share_one_item_and_one_favourite() {
    let (mut rig, id, dir, item) = one("copies");
    std::fs::copy(dir.join("a.jpg"), dir.join("b.jpg")).unwrap();
    rig.scan(id, &dir);
    assert_eq!(rig.items(), 1, "one item");
    assert_eq!(rig.item(id, "b.jpg"), Some(item.clone()));
    let cat = rig.catalog();
    assert_eq!(cat.items.len(), 2, "two tiles");
    assert!(cat.items.iter().all(|i| i.favorite));
    // deleting one leaves the other a favourite, live
    std::fs::remove_file(dir.join("b.jpg")).unwrap();
    rig.scan(id, &dir);
    assert_eq!(rig.item(id, "a.jpg"), Some(item.clone()));
    assert!(rig.is_favorite(&item));
    assert_eq!(rig.missing(), 0);
}

#[test]
fn ac_id_7_editing_one_copy_forks_it_into_an_item_of_its_own_with_a_copied_favourite() {
    let (mut rig, id, dir, item) = one("fork");
    std::fs::copy(dir.join("a.jpg"), dir.join("b.jpg")).unwrap();
    rig.scan(id, &dir);
    write(&dir.join("b.jpg"), &jpeg(20, 20, 9), 40);
    rig.scan(id, &dir);
    let b = rig.item(id, "b.jpg").unwrap();
    assert_ne!(b, item, "b.jpg has its own item");
    assert_eq!(
        rig.item(id, "a.jpg"),
        Some(item.clone()),
        "a.jpg keeps the original"
    );
    assert!(rig.is_favorite(&b), "a copied value");
    assert!(rig.is_favorite(&item));
    assert_eq!(
        rig.sql::<i64>(&format!("SELECT width FROM assets WHERE id = '{b}'")),
        20
    );
    assert_eq!(
        rig.sql::<i64>(&format!("SELECT width FROM assets WHERE id = '{item}'")),
        8,
        "unchanged"
    );
    assert!(rig.log_has("asset", "fork"));
    rig.favorite(&b, false);
    assert!(
        rig.is_favorite(&item),
        "un-favouriting one does not change the other"
    );
}

#[test]
fn ac_id_4_moved_favourite_and_another_photo_put_at_its_old_path_in_one_scan() {
    // `a.jpg` is moved into `sub/` and a different photo is put at `a.jpg` before the next scan:
    // the favourite stays with the moved file whichever path the scan reaches first.
    let (mut rig, id, dir, item) = one("moved-and-replaced");
    let old = std::fs::read(dir.join("a.jpg")).unwrap();
    std::fs::create_dir(dir.join("sub")).unwrap();
    std::fs::rename(dir.join("a.jpg"), dir.join("sub").join("a.jpg")).unwrap();
    write(&dir.join("a.jpg"), &jpeg(20, 20, 9), 40);
    rig.scan(id, &dir);
    assert_eq!(
        rig.item(id, "sub/a.jpg"),
        Some(item.clone()),
        "the moved file keeps its item"
    );
    let new = rig.item(id, "a.jpg").unwrap();
    assert_ne!(new, item, "the other photo is a new item");
    assert!(rig.is_favorite(&item));
    assert!(
        !rig.is_favorite(&new),
        "no favourite copied onto another photo"
    );
    assert_eq!(
        rig.sql::<i64>(&format!("SELECT width FROM assets WHERE id = '{new}'")),
        20
    );
    assert_eq!(
        rig.sql::<i64>(&format!("SELECT width FROM assets WHERE id = '{item}'")),
        8
    );
    assert_eq!(rig.missing(), 0);
    assert_eq!(std::fs::read(dir.join("sub").join("a.jpg")).unwrap(), old);
}

/// `n` favourites `p0.jpg`.. each moved into `sub/` while another photo is put at its old name;
/// the scan's rows are then handed to the writer in the order `order` makes.
fn moved_and_replaced(name: &str, n: u8, order: impl FnOnce(&mut Vec<lucidra_library::db::Row>)) {
    let mut rig = Rig::new(name);
    let (id, dir) = rig.root("lib");
    let mut items = Vec::new();
    for i in 0..n {
        write(
            &dir.join(format!("p{i}.jpg")),
            &jpeg(8 + u32::from(i), 6, u32::from(i)),
            10,
        );
    }
    rig.scan(id, &dir);
    for i in 0..n {
        let item = rig.item(id, &format!("p{i}.jpg")).unwrap();
        rig.favorite(&item, true);
        items.push(item);
    }
    std::fs::create_dir(dir.join("sub")).unwrap();
    for i in 0..n {
        let from = dir.join(format!("p{i}.jpg"));
        std::fs::rename(&from, dir.join("sub").join(format!("p{i}.jpg"))).unwrap();
        write(&from, &jpeg(30 + u32::from(i), 20, 100 + u32::from(i)), 40);
    }
    rig.scan_ordered(id, &dir, order, |_| {});
    for (i, item) in items.iter().enumerate() {
        assert_eq!(
            rig.item(id, &format!("sub/p{i}.jpg")),
            Some(item.clone()),
            "the moved file keeps its item"
        );
        let new = rig.item(id, &format!("p{i}.jpg")).unwrap();
        assert_ne!(&new, item, "the other photo is a new item");
        assert!(rig.is_favorite(item));
        assert!(
            !rig.is_favorite(&new),
            "no favourite copied onto another photo"
        );
    }
    assert_eq!(rig.missing(), 0);
    assert_eq!(rig.items(), 2 * i64::from(n));
}

#[test]
fn ac_id_4_moved_and_replaced_gives_the_same_outcome_in_either_order() {
    moved_and_replaced("order-fwd", 1, |_| {});
    moved_and_replaced("order-rev", 1, |r| r.reverse());
}

#[test]
fn ac_id_4_moved_and_replaced_gives_the_same_outcome_in_any_shuffled_order() {
    // (a small xorshift: the same shuffles every run, a failure names its seed)
    for seed in 1..=40u64 {
        let mut x = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1;
        moved_and_replaced(&format!("order-shuffle-{seed}"), 4, |rows| {
            for i in (1..rows.len()).rev() {
                x ^= x << 13;
                x ^= x >> 7;
                x ^= x << 17;
                rows.swap(i, (x % (i as u64 + 1)) as usize);
            }
        });
    }
}

// ---- AC-ID-8: purge after 30 days, never before ----

fn gone_one(name: &str) -> (Rig, i64, std::path::PathBuf, String) {
    let (mut rig, id, dir, item) = one(name);
    std::fs::remove_file(dir.join("a.jpg")).unwrap();
    rig.scan(id, &dir);
    (rig, id, dir, item)
}

#[test]
fn ac_id_8_an_item_missing_for_29_days_23_hours_is_kept_and_at_30_days_purged_with_all_it_owns() {
    let (mut rig, id, dir, item) = gone_one("purge");
    // (time travel: the clock of what went missing is set back)
    let age = |rig: &Rig, ms: i64| {
        let then = lucidra_library::db::now_ms() - ms;
        rig.exec(&format!(
            "UPDATE assets SET missing_since = {then} WHERE missing_since IS NOT NULL;
             UPDATE gone_paths SET gone_at = {then}"
        ));
    };
    age(&rig, 30 * DAY_MS - 60 * 60 * 1000);
    rig.scan(id, &dir);
    assert_eq!(rig.items(), 1, "29 days 23 h: kept");
    assert!(rig.is_favorite(&item));
    age(&rig, 30 * DAY_MS + 1);
    rig.scan(id, &dir);
    assert_eq!(rig.items(), 0, "30 days: purged");
    assert_eq!(rig.sql::<i64>("SELECT count(*) FROM gone_paths"), 0);
    assert!(rig.log_has("asset", "purge"));
}

#[test]
fn ac_trash_1_gone_paths_of_an_item_in_nyras_trash_outlive_the_grace_period() {
    let (mut rig, id, dir, item) = gone_one("trash-keeps-paths");
    let then = lucidra_library::db::now_ms() - 40 * DAY_MS;
    rig.exec(&format!(
        "UPDATE gone_paths SET gone_at = {then};
         INSERT INTO trash(asset_id, path, size, trashed_at) VALUES('{item}', x'61', 1, {then});"
    ));
    rig.scan(id, &dir);
    assert_eq!(rig.sql::<i64>("SELECT count(*) FROM gone_paths"), 1);
    assert_eq!(rig.items(), 1, "the trashed item is kept too");
}

#[test]
fn ac_id_8_forget_missing_purges_at_once_and_only_the_missing() {
    let (mut rig, id, dir, _item) = gone_one("forget");
    write(&dir.join("live.jpg"), &jpeg(8, 6, 5), 10);
    rig.scan(id, &dir);
    assert_eq!(rig.w.forget_missing().unwrap(), 1);
    assert_eq!(rig.items(), 1, "the live one stays");
}

#[test]
fn ac_id_8_a_removed_root_added_again_brings_every_favourite_back_unread() {
    let mut rig = Rig::new("readd");
    let (id, dir) = rig.root("lib");
    for i in 0..20u32 {
        write(&dir.join(format!("p{i}.jpg")), &jpeg(8, 6, i), 10);
    }
    rig.scan(id, &dir);
    let items: Vec<String> = (0..20)
        .map(|i| rig.item(id, &format!("p{i}.jpg")).unwrap())
        .collect();
    items.iter().for_each(|i| rig.favorite(i, true));
    rig.w.remove_root(id).unwrap();
    assert_eq!(rig.items(), 20, "marked missing, not deleted");
    assert_eq!(rig.missing(), 20);
    let again = rig.w.add_root(&dir).unwrap().unwrap().id;
    let s = rig.scan(again, &dir);
    assert!(items.iter().all(|i| rig.is_favorite(i)));
    assert_eq!(rig.items(), 20);
    assert_eq!(rig.missing(), 0);
    assert_eq!(rig.sql::<i64>("SELECT count(*) FROM asset_paths"), 20);
    if has_keys(&dir) {
        assert_eq!((s.read, s.rejoined), (0, 20), "0 files read");
    }
}

// ---- more of the matrix ----

#[test]
fn a_metadata_only_touch_keeps_the_item_and_its_content() {
    let (mut rig, id, dir, item) = one("touch");
    let before: String = rig.sql("SELECT content_id FROM assets");
    stamp(&dir.join("a.jpg"), 500); // a new time, same bytes
    rig.scan(id, &dir);
    assert_eq!(rig.item(id, "a.jpg"), Some(item));
    assert_eq!(rig.sql::<String>("SELECT content_id FROM assets"), before);
    assert_eq!(rig.items(), 1);
}

#[test]
fn a_rename_inside_the_root_keeps_the_item_and_the_old_name_leaves_no_ghost() {
    let (mut rig, id, dir, item) = one("rename");
    std::fs::rename(dir.join("a.jpg"), dir.join("beach.jpg")).unwrap();
    rig.scan(id, &dir);
    assert_eq!(rig.item(id, "beach.jpg"), Some(item.clone()));
    assert_eq!(rig.item(id, "a.jpg"), None);
    assert!(rig.is_favorite(&item));
    assert_eq!((rig.items(), rig.missing()), (1, 0));
    assert_eq!(
        rig.sql::<i64>("SELECT count(*) FROM gone_paths"),
        1,
        "the old name is remembered"
    );
}

#[test]
fn a_file_replaced_by_a_different_picture_with_the_same_name_inherits_the_favourite() {
    let (mut rig, id, dir, item) = one("replace");
    std::fs::remove_file(dir.join("a.jpg")).unwrap();
    write(&dir.join("a.jpg"), &jpeg(30, 20, 77), 70);
    rig.scan(id, &dir);
    assert_eq!(rig.item(id, "a.jpg"), Some(item.clone()));
    assert!(rig.is_favorite(&item));
    assert_eq!(rig.items(), 1);
}

#[test]
fn a_file_moved_out_and_back_after_an_edit_elsewhere_is_one_item() {
    let (mut rig, id, dir, item) = one("out-and-back");
    let away = rig.base.join("away");
    std::fs::create_dir_all(&away).unwrap();
    std::fs::rename(dir.join("a.jpg"), away.join("a.jpg")).unwrap();
    rig.scan(id, &dir);
    write(&away.join("a.jpg"), &jpeg(12, 12, 4), 60); // edited outside the library
    std::fs::rename(away.join("a.jpg"), dir.join("a.jpg")).unwrap();
    rig.scan(id, &dir);
    assert_eq!(rig.item(id, "a.jpg"), Some(item.clone()));
    assert!(rig.is_favorite(&item));
    assert_eq!(rig.items(), 1);
}

#[test]
fn a_deleted_file_is_missing_then_a_new_unrelated_file_is_a_new_item() {
    let (mut rig, id, dir, item) = gone_one("delete");
    assert_eq!(rig.missing(), 1);
    write(&dir.join("c.jpg"), &jpeg(8, 6, 55), 10);
    rig.scan(id, &dir);
    assert_eq!(rig.items(), 2);
    assert!(rig.is_favorite(&item), "its data waits");
    assert!(!rig.is_favorite(&rig.item(id, "c.jpg").unwrap()));
}

// macOS: APFS refuses a name that is not valid UTF-8 (EILSEQ), so the case cannot exist there.
#[cfg(all(unix, not(target_os = "macos")))]
#[test]
fn a_file_with_a_name_that_is_not_utf8_is_edited_and_keeps_its_item() {
    use std::ffi::OsString;
    use std::os::unix::ffi::OsStringExt;
    let mut rig = Rig::new("non-utf8");
    let (id, dir) = rig.root("lib");
    let name = OsString::from_vec(b"caf\xe9.jpg".to_vec());
    write(&dir.join(&name), &jpeg(8, 6, 1), 10);
    rig.scan(id, &dir);
    let item: String = rig.sql("SELECT asset_id FROM asset_paths");
    rig.favorite(&item, true);
    write(&dir.join(&name), &jpeg(9, 7, 2), 20);
    rig.scan(id, &dir);
    assert_eq!(rig.sql::<String>("SELECT asset_id FROM asset_paths"), item);
    assert!(rig.is_favorite(&item));
    assert_eq!(rig.items(), 1);
}

// ---- RC break M1: a new photo under the name of a trashed one is not that item ----

#[test]
fn rc_m1_a_new_photo_saved_at_a_trashed_items_path_is_a_new_item() {
    let (mut rig, id, dir, item) = one("trash-reuse");
    let bytes = std::fs::read(dir.join("a.jpg")).unwrap();
    std::fs::remove_file(dir.join("a.jpg")).unwrap(); // Del
    rig.scan(id, &dir);
    rig.exec(&format!(
        "INSERT INTO trash(asset_id, path, size, trashed_at) VALUES('{item}', x'61', 1, 1)"
    ));
    write(&dir.join("a.jpg"), &jpeg(20, 10, 77), 30); // another photo, the same name
    rig.scan(id, &dir);
    let new = rig.item(id, "a.jpg").unwrap();
    assert_ne!(new, item, "the trashed item is not taken over");
    assert!(!rig.is_favorite(&new));
    assert!(rig.is_favorite(&item));
    assert_eq!(rig.sql::<i64>("SELECT count(*) FROM trash"), 1);
    // and the trashed file's own return (same bytes) is still that item, favourite kept
    std::fs::remove_file(dir.join("a.jpg")).unwrap();
    rig.scan(id, &dir);
    write(&dir.join("b.jpg"), &bytes, 10);
    rig.scan(id, &dir);
    assert_eq!(rig.item(id, "b.jpg"), Some(item));
}
