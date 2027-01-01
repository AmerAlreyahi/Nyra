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

fn names(files: &[PathBuf]) -> Vec<String> {
    let name = |p: &PathBuf| p.file_name().unwrap().to_string_lossy().into_owned();
    files.iter().map(name).collect()
}

/// A folder whose size, date and type orders all differ from its names'.
fn mixed(tag: &str) -> PathBuf {
    let dir = temp(tag);
    for (name, size, day) in [
        ("IMG_1.png", 30, 5),
        ("IMG_2.jpg", 10, 9),
        ("IMG_10.jpeg", 20, 1),
        ("صورة.webp", 20, 7),
    ] {
        let path = dir.join(name);
        std::fs::write(&path, vec![0u8; size]).unwrap();
        let at = SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(86_400 * day);
        let file = std::fs::File::options().write(true).open(&path).unwrap();
        file.set_modified(at).unwrap();
    }
    dir
}

#[test]
fn ac_view_2_the_file_managers_sort_is_followed_both_ways() {
    let dir = mixed("sorted");
    let by = |key, reversed| {
        let all = siblings(&dir.join("IMG_2.jpg")).unwrap();
        let s = all.arranged(Some(&Order::By { key, reversed }));
        assert!(s.files[s.index].ends_with("IMG_2.jpg"), "the opened one");
        names(&s.files)
    };
    let natural = ["IMG_1.png", "IMG_2.jpg", "IMG_10.jpeg", "صورة.webp"];
    assert_eq!(by(Key::Name, false), natural);
    let mut back = natural;
    back.reverse();
    assert_eq!(by(Key::Name, true), back);
    // (two of 20 bytes: by name, and from the last name when reversed)
    let small = ["IMG_2.jpg", "IMG_10.jpeg", "صورة.webp", "IMG_1.png"];
    assert_eq!(by(Key::Size, false), small);
    let mut large = small;
    large.reverse();
    assert_eq!(by(Key::Size, true), large);
    let newest = ["IMG_2.jpg", "صورة.webp", "IMG_1.png", "IMG_10.jpeg"];
    assert_eq!(by(Key::Modified, true), newest);
    let kinds = ["IMG_2.jpg", "IMG_10.jpeg", "IMG_1.png", "صورة.webp"];
    assert_eq!(by(Key::Type, false), kinds);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn ac_view_2_the_windows_own_list_is_followed_and_what_it_hides_goes_last() {
    let dir = mixed("shown");
    let shown = ["صورة.webp", "notes.txt", "gone.jpg", "IMG_1.png"];
    let order = Order::Shown(shown.map(OsString::from).to_vec());
    let s = siblings(&dir.join("IMG_10.jpeg")).unwrap();
    let s = s.arranged(Some(&order));
    let want = ["صورة.webp", "IMG_1.png", "IMG_2.jpg", "IMG_10.jpeg"];
    assert_eq!(names(&s.files), want);
    assert_eq!(s.index, 3);
    // (no word from the file manager: by name)
    let s = siblings(&dir.join("IMG_10.jpeg")).unwrap();
    assert_eq!(s.clone().arranged(None), s);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn ac_view_2_a_folder_of_thousands_is_arranged_at_once() {
    let files: Vec<PathBuf> = (0..50_000).map(|i| format!("/p/a{i}.jpg").into()).collect();
    let mut shown: Vec<OsString> = files
        .iter()
        .map(|f| f.file_name().unwrap().to_owned())
        .collect();
    shown.reverse();
    let mut got = files.clone();
    let start = std::time::Instant::now();
    arrange(&mut got, &Order::Shown(shown));
    let took = start.elapsed();
    assert!(got.iter().eq(files.iter().rev()));
    assert!(took.as_secs() < 2, "50,000 files took {took:?}");
}
