// SPDX-License-Identifier: GPL-3.0-or-later
//! An image's folder (AC-VIEW-2): its supported images in natural order, and where the opened
//! one is. Blocking (one `read_dir`): call it on a worker.
use std::io;
use std::path::{Path, PathBuf};

use super::{format, natural};

/// A folder listing stops here (a camera dump is a few thousand; this bounds the memory of a
/// pathological folder).
pub const MAX_FILES: usize = 100_000;

/// The images of a folder in natural order and the opened one's index.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Siblings {
    pub files: Vec<PathBuf>,
    pub index: usize,
}

/// The file name the natural sort sees (lossy for a non-UTF-8 name: the order is still total).
fn name_key(path: &Path) -> natural::Key {
    natural::key(&path.file_name().unwrap_or_default().to_string_lossy())
}

/// The images beside `file` (the opened file is always in the list, even when its extension is
/// not one the listing keeps: it was opened on purpose).
pub fn siblings(file: &Path) -> io::Result<Siblings> {
    let dir = match file.parent() {
        Some(d) if !d.as_os_str().is_empty() => d.to_path_buf(),
        _ => PathBuf::from("."),
    };
    let mut files = images_in(&dir)?;
    let name = file.file_name();
    let index = match files.iter().position(|f| f.file_name() == name) {
        Some(i) => i,
        None => {
            let key = name_key(file);
            let at = files.partition_point(|f| name_key(f) < key);
            files.insert(at, dir.join(name.unwrap_or_default()));
            at
        }
    };
    Ok(Siblings { files, index })
}

/// The supported images directly in `dir` (not its sub-folders), in natural order. Entries
/// that cannot be read are skipped; a symlink counts when it points to a file.
pub fn images_in(dir: &Path) -> io::Result<Vec<PathBuf>> {
    let mut files = Vec::new();
    for entry in std::fs::read_dir(dir)?.flatten() {
        if files.len() >= MAX_FILES {
            break;
        }
        let path = entry.path();
        if !format::is_image(&path) {
            continue;
        }
        let is_file = match entry.file_type() {
            Ok(t) if t.is_symlink() => path.is_file(),
            Ok(t) => t.is_file(),
            Err(_) => false,
        };
        if is_file {
            files.push(path);
        }
    }
    files.sort_by_cached_key(|p| name_key(p));
    Ok(files)
}

#[cfg(test)]
mod tests {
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
}
