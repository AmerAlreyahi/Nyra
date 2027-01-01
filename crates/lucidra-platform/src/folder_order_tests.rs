// SPDX-License-Identifier: GPL-3.0-or-later
use lucidra_core::folder_order::Key;

use super::*;

fn by(key: Key, reversed: bool) -> Order {
    Order::By { key, reversed }
}

#[test]
fn files_own_sort_for_the_folder_wins_over_the_default() {
    let info = "uri: file:///home/a/Pics\nlocal path: /home/a/Pics\nattributes:\n  \
        metadata::nautilus-icon-view-sort-by: size\n  \
        metadata::nautilus-icon-view-sort-reversed: true\n";
    let default = gnome::default("'name'\n", "false\n", false);
    assert_eq!(gnome::order(info, default), by(Key::Size, true));
}

#[test]
fn a_folder_never_sorted_has_the_default() {
    let info = "uri: file:///home/a/Pics\nattributes:\n";
    let of =
        |sort, reversed, downloads| gnome::order(info, gnome::default(sort, reversed, downloads));
    assert_eq!(of("'name'\n", "false\n", false), by(Key::Name, false));
    assert_eq!(of("'mtime'\n", "true\n", false), by(Key::Modified, true));
    assert_eq!(of("'btime'\n", "false\n", false), by(Key::Created, false));
    // (Downloads: newest first, whatever the setting)
    assert_eq!(of("'name'\n", "false\n", true), by(Key::Modified, true));
}

#[test]
fn a_sort_nyra_has_no_like_of_is_by_name() {
    let info = "  metadata::nautilus-icon-view-sort-by: starred\n";
    let default = gnome::default("'size'", "true", false);
    assert_eq!(gnome::order(info, default), by(Key::Name, true));
    let default = gnome::default("'starred'", "", false);
    assert_eq!(gnome::order("", default), by(Key::Name, false));
}

/// A folder named like another attribute's line, or a value with one in it, sorts nothing.
#[test]
fn a_folders_name_is_never_read_as_its_sort() {
    let info = "local path: /tmp/metadata::nautilus-icon-view-sort-by: size\n  \
        metadata::custom: metadata::nautilus-icon-view-sort-by: type\n";
    let default = gnome::default("'name'", "false", false);
    assert_eq!(gnome::order(info, default), by(Key::Name, false));
}

#[cfg(target_os = "linux")]
#[test]
fn only_gnomes_file_manager_is_asked() {
    assert!(imp::is_gnome("ubuntu:GNOME"));
    assert!(imp::is_gnome("GNOME"));
    assert!(!imp::is_gnome("KDE"));
    assert!(!imp::is_gnome(""));
}

#[cfg(target_os = "windows")]
#[test]
fn a_folder_no_window_shows_is_not_known() {
    let dir = std::env::temp_dir().join(format!("nyra-order-none-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    assert_eq!(of(&dir, None), None);
    std::fs::remove_dir(&dir).unwrap();
}
