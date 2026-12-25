// SPDX-License-Identifier: GPL-3.0-or-later
use super::*;
use std::time::SystemTime;

/// A folder of its own with `a.jpg` in it (`old`), dated a day ago.
fn folder(name: &str) -> (PathBuf, PathBuf) {
    let dir = std::env::temp_dir().join(format!("nyra-replace-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let file = dir.join("a.jpg");
    fs::write(&file, b"old").unwrap();
    let f = OpenOptions::new().write(true).open(&file).unwrap();
    f.set_modified(SystemTime::now() - Duration::from_secs(86_400))
        .unwrap();
    (dir, file)
}

fn names(dir: &Path) -> Vec<String> {
    let all = fs::read_dir(dir).unwrap();
    all.map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect()
}

/// Owner 2026-12-23: the file itself changes; its date moves by two seconds only, and nothing is
/// left beside it.
#[test]
fn owner_2026_12_23_new_contents_take_the_files_place() {
    let (dir, file) = folder("ok");
    let was = fs::metadata(&file).unwrap().modified().unwrap();
    edit(&file, |old| {
        assert_eq!(old, b"old");
        Ok(b"new contents".to_vec())
    })
    .unwrap();
    assert_eq!(fs::read(&file).unwrap(), b"new contents");
    let moved = fs::metadata(&file)
        .unwrap()
        .modified()
        .unwrap()
        .duration_since(was);
    let moved = moved.unwrap();
    assert!(
        moved >= Duration::from_secs(1) && moved <= Duration::from_secs(4),
        "{moved:?}"
    );
    assert_eq!(names(&dir), ["a.jpg"]);
    let _ = fs::remove_dir_all(dir);
}

/// A refusal, a read-only file, or another program's save in between: the file stays as it is.
#[test]
fn owner_2026_12_23_a_failed_edit_changes_nothing() {
    let (dir, file) = folder("no");
    let refused = edit(&file, |_| Err(Failure::Unsupported));
    assert_eq!(refused, Err(Failure::Unsupported));
    let theirs = file.clone();
    let raced = edit(&file, move |_| {
        fs::write(theirs, b"saved by another program").unwrap();
        Ok(b"ours".to_vec())
    });
    assert_eq!(raced, Err(Failure::InUse));
    assert_eq!(fs::read(&file).unwrap(), b"saved by another program");
    let mut p = fs::metadata(&file).unwrap().permissions();
    p.set_readonly(true);
    fs::set_permissions(&file, p.clone()).unwrap();
    assert_eq!(edit(&file, |_| Ok(b"ours".to_vec())), Err(Failure::Denied));
    assert_eq!(fs::read(&file).unwrap(), b"saved by another program");
    assert_eq!(names(&dir), ["a.jpg"]);
    #[allow(clippy::permissions_set_readonly_false)]
    p.set_readonly(false);
    fs::set_permissions(&file, p).unwrap();
    assert_eq!(
        edit(&dir.join("gone.jpg"), |_| Ok(vec![])),
        Err(Failure::Missing)
    );
    let _ = fs::remove_dir_all(dir);
}

/// A link to a photo stays a link; the photo it points to is the one that changes.
#[cfg(unix)]
#[test]
fn owner_2026_12_23_a_link_stays_a_link() {
    let (dir, file) = folder("link");
    let link = dir.join("link.jpg");
    std::os::unix::fs::symlink(&file, &link).unwrap();
    edit(&link, |_| Ok(b"new".to_vec())).unwrap();
    assert!(
        fs::symlink_metadata(&link)
            .unwrap()
            .file_type()
            .is_symlink()
    );
    assert_eq!(fs::read(&file).unwrap(), b"new");
    let _ = fs::remove_dir_all(dir);
}
