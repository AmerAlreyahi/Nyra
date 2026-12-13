// SPDX-License-Identifier: GPL-3.0-or-later
use super::*;

fn temp(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "lucidra-folder-{tag}-{}-{:?}",
        std::process::id(),
        std::thread::current().id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn ac_view_2_siblings_are_the_folders_images_in_natural_order() {
    let dir = temp("order");
    for n in [
        "IMG_10.jpg",
        "IMG_2.JPG",
        "notes.txt",
        "song.mp3",
        "b.png",
        "صورة.webp",
    ] {
        std::fs::write(dir.join(n), b"x").unwrap();
    }
    std::fs::create_dir(dir.join("sub.jpg")).unwrap();
    let s = siblings(&dir.join("IMG_10.jpg")).unwrap();
    let names: Vec<_> = s
        .files
        .iter()
        .map(|p| p.file_name().unwrap().to_string_lossy().into_owned())
        .collect();
    assert_eq!(names, ["b.png", "IMG_2.JPG", "IMG_10.jpg", "صورة.webp"]);
    assert_eq!(s.index, 2);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn ac_view_2_an_opened_file_of_another_extension_is_kept() {
    let dir = temp("odd");
    for n in ["a.jpg", "c.jpg", "b.photo"] {
        std::fs::write(dir.join(n), b"x").unwrap();
    }
    let s = siblings(&dir.join("b.photo")).unwrap();
    assert_eq!(s.files.len(), 3);
    assert_eq!(s.index, 1);
    assert!(s.files[1].ends_with("b.photo"));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn ac_view_2_a_missing_folder_is_an_error_not_a_panic() {
    assert!(siblings(Path::new("/definitely/not/here/x.jpg")).is_err());
}
