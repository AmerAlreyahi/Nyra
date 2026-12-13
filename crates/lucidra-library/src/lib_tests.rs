// SPDX-License-Identifier: GPL-3.0-or-later
use super::*;

#[test]
fn review_nested_and_duplicate_roots_compare_by_component_and_case_on_windows() {
    let (a, b) = (Path::new("/m/Pictures"), Path::new("/m/pictures"));
    assert!(same_path(a, b, true) && !same_path(a, b, false));
    assert!(inside(Path::new("/m/PICTURES/2026"), a, true));
    assert!(
        !inside(Path::new("/m/Pictures2"), a, true),
        "a prefix of a name is not inside"
    );
    assert!(!same_path(Path::new("/m/Pictures/x"), a, true));
}

#[cfg(windows)]
#[test]
fn review_windows_roots_are_stored_without_the_verbatim_prefix() {
    assert_eq!(
        lucidra_core::paths::plain(PathBuf::from(r"\\?\C:\Users\x")),
        PathBuf::from(r"C:\Users\x")
    );
    assert_eq!(
        lucidra_core::paths::plain(PathBuf::from(r"\\?\UNC\server\share\p")),
        PathBuf::from(r"\\server\share\p")
    );
    let here = std::env::temp_dir();
    let stored = root_path(&here).unwrap();
    assert!(!stored.to_string_lossy().starts_with(r"\\?\"));
    // the verbatim and the plain spelling, and another case, are one folder
    let verbatim = std::fs::canonicalize(&here).unwrap();
    assert_eq!(root_path(&verbatim).unwrap(), stored);
    let upper = PathBuf::from(stored.to_string_lossy().to_uppercase());
    assert!(same_path(&root_path(&upper).unwrap(), &stored, true));
}
