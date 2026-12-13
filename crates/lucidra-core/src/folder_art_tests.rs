// SPDX-License-Identifier: GPL-3.0-or-later
//! AC-SC-2, AC-SC-3 and AC-SC-5: the folder-art rule (names, order, case, formats), the one
//! directory read per folder, and the hostile folders.
use std::path::{Path, PathBuf};

use crate::folder_art::{FolderArt, find};

fn temp(name: &str) -> PathBuf {
    let dir =
        std::env::temp_dir().join(format!("lucidra-folder-art-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn touch(dir: &Path, names: &[&str]) {
    for n in names {
        std::fs::write(dir.join(n), b"x").unwrap();
    }
}

/// AC-SC-2: the names go in the stated order, any case; jpg, jpeg, png and webp count.
#[test]
fn ac_sc_2_names_rank_in_order_and_any_case() {
    let dir = temp("rank");
    touch(&dir, &["01 song.mp3", "AlbumArtSmall.JPG"]);
    assert_eq!(find(&dir), Some(dir.join("AlbumArtSmall.JPG")));
    touch(&dir, &["albumart.png"]);
    assert_eq!(find(&dir), Some(dir.join("albumart.png")));
    touch(&dir, &["front.jpeg", "Folder.webp"]);
    assert_eq!(find(&dir), Some(dir.join("Folder.webp")));
    touch(&dir, &["COVER.Jpg"]);
    assert_eq!(find(&dir), Some(dir.join("COVER.Jpg")));
    // a name that only starts with a cover name is not one
    let other = temp("rank-near");
    touch(
        &other,
        &["covers.jpg", "cover art.png", "cover.gif", "cover.jpg.bak"],
    );
    assert_eq!(find(&other), None);
    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::remove_dir_all(&other);
}

/// AC-SC-2: no named cover: the folder's one image, but not a guess among several.
#[test]
fn ac_sc_2_a_single_image_is_the_cover_several_unnamed_are_not() {
    let dir = temp("single");
    touch(&dir, &["a.mp3", "b.mp3", "scan.JPEG"]);
    assert_eq!(find(&dir), Some(dir.join("scan.JPEG")));
    touch(&dir, &["back.png"]);
    assert_eq!(find(&dir), None);
    touch(&dir, &["cover.png"]);
    assert_eq!(find(&dir), Some(dir.join("cover.png")));
    let _ = std::fs::remove_dir_all(&dir);
}

/// AC-SC-3: nothing there (an empty folder, a folder with songs only, a missing folder).
#[test]
fn ac_sc_3_no_art_is_none_and_asked_once() {
    let dir = temp("none");
    touch(&dir, &["a.mp3", "notes.txt"]);
    assert_eq!(find(&dir), None);
    assert_eq!(find(&dir.join("missing")), None);
    let cache = FolderArt::new();
    for _ in 0..50 {
        assert_eq!(cache.get(&dir), None);
    }
    assert_eq!(
        cache.reads(),
        1,
        "50 songs of a folder without art: one read"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// AC-SC-2 / AC-SC-4: one directory read per folder, however many songs ask; a changed folder is
/// read again.
#[test]
fn ac_sc_4_one_directory_read_per_folder_and_a_changed_folder_is_read_again() {
    let (a, b) = (temp("cache-a"), temp("cache-b"));
    touch(&a, &["cover.jpg"]);
    touch(&b, &["folder.png"]);
    let cache = FolderArt::new();
    for _ in 0..200 {
        assert_eq!(cache.get(&a), Some(a.join("cover.jpg")));
        assert_eq!(cache.get(&b), Some(b.join("folder.png")));
    }
    assert_eq!(cache.reads(), 2);
    // the cover is replaced by a better one: the folder's time moves, the answer follows
    // (past the file system's coarse clock)
    std::thread::sleep(std::time::Duration::from_millis(60));
    std::fs::remove_file(a.join("cover.jpg")).unwrap();
    touch(&a, &["front.png"]);
    assert_eq!(cache.get(&a), Some(a.join("front.png")));
    assert_eq!(cache.reads(), 3);
    let _ = std::fs::remove_dir_all(&a);
    let _ = std::fs::remove_dir_all(&b);
}

/// AC-SC-5: a folder named in Arabic, a file name that is not UTF-8, a symlink loop and an
/// unreadable folder: an answer or none, never a crash or a hang.
#[test]
fn ac_sc_5_hostile_folders_give_an_answer_or_none() {
    let dir = temp("hostile").join("ألبوم");
    std::fs::create_dir_all(&dir).unwrap();
    touch(&dir, &["غلاف.jpg", "cover.jpg"]);
    assert_eq!(find(&dir), Some(dir.join("cover.jpg")));
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStrExt;
        let odd = dir.join(std::ffi::OsStr::from_bytes(b"cov\xFFer.jpg"));
        // (macOS's APFS refuses names that are not UTF-8: such a file cannot exist there)
        if std::fs::write(&odd, b"x").is_ok() {
            assert_eq!(find(&dir), Some(dir.join("cover.jpg")));
        }
        // a symlink loop, named like a cover and as a folder
        let looped = temp("loop");
        std::os::unix::fs::symlink(looped.join("cover.jpg"), looped.join("cover.jpg")).unwrap();
        std::os::unix::fs::symlink(&looped, looped.join("sub")).unwrap();
        // (the rule only names it: reading it fails later and shows the placeholder)
        assert_eq!(find(&looped), Some(looped.join("cover.jpg")));
        // an unreadable folder (skipped as root, which reads everything)
        use std::os::unix::fs::PermissionsExt;
        let locked = temp("locked");
        touch(&locked, &["cover.jpg"]);
        std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o000)).unwrap();
        let unreadable = std::fs::read_dir(&locked).is_err();
        if unreadable {
            assert_eq!(find(&locked), None);
        }
        std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o755)).unwrap();
        let _ = std::fs::remove_dir_all(&locked);
        let _ = std::fs::remove_dir_all(&looped);
    }
    // a folder of 30,000 files is not scanned to the end
    let big = temp("big");
    for i in 0..(crate::folder_art::MAX_SCANNED + 50) {
        std::fs::write(big.join(format!("{i}.txt")), b"").unwrap();
    }
    assert_eq!(find(&big), None);
    let _ = std::fs::remove_dir_all(&big);
    let _ = std::fs::remove_dir_all(dir.parent().unwrap());
}
