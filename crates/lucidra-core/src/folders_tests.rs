// SPDX-License-Identifier: GPL-3.0-or-later
use super::*;

#[test]
fn ac_mf_1_only_existing_non_empty_folders_are_offered_once_never_home() {
    let d = std::env::temp_dir().join(format!("lucidra-mf-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    // (canonical: macOS's /var is /private/var, Windows' paths lose their `\\?\`)
    let d = crate::paths::root_path(&d).unwrap();
    let pics = d.join("صور My Pictures");
    let vids = d.join("Videos");
    let music = d.join("Music");
    std::fs::create_dir_all(&pics).unwrap();
    std::fs::create_dir_all(&vids).unwrap();
    std::fs::write(pics.join("a.jpg"), b"x").unwrap();
    // Videos exists but is empty; Music does not exist
    let cands = vec![
        (Standard::Pictures, pics.clone()),
        (Standard::Videos, vids.clone()),
        (Standard::Music, music),
        // the same folder named twice (Pictures = Videos on some setups) and home
        (Standard::Videos, pics.clone()),
        (Standard::Music, d.clone()),
    ];
    let got = found(&cands, Some(&d));
    assert_eq!(
        got,
        vec![Found {
            kind: Standard::Pictures,
            shown: shown(&pics, Some(&d)),
            ticked: true,
            path: pics,
        }]
    );
    std::fs::write(vids.join("v.mp4"), b"x").unwrap();
    assert_eq!(found(&cands, Some(&d)).len(), 2);
    if !cfg!(windows) {
        assert_eq!(found(&cands, Some(&d))[0].shown, "~/صور My Pictures");
    }
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn ac_mf_1_a_file_named_like_a_folder_is_not_offered() {
    let d = std::env::temp_dir().join(format!("lucidra-mf-f-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    let f = d.join("Pictures");
    std::fs::write(&f, b"x").unwrap();
    assert!(found(&[(Standard::Pictures, f)], None).is_empty());
    let _ = std::fs::remove_dir_all(&d);
}

/// CI macOS (2026-12-12): a home under a system folder (/var/home on Fedora Silverblue, a
/// /private/var temp home on macOS) still has its folders offered; the system folder itself
/// and its other children are not.
#[cfg(unix)]
#[test]
fn ci_a_home_under_a_system_folder_keeps_its_folders() {
    let home = Path::new("/var/home/u");
    assert!(plausible(Path::new("/var/home/u/Pictures"), Some(home)));
    assert!(!plausible(Path::new("/var/lib/photos"), Some(home)));
    assert!(!plausible(Path::new("/var/home"), Some(home)));
}

/// A fresh canonical scratch folder holding `home/Pictures/a.jpg`.
fn scratch(name: &str) -> (PathBuf, PathBuf) {
    let d = std::env::temp_dir().join(format!("lucidra-mf-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(d.join("home").join("Pictures")).unwrap();
    std::fs::write(d.join("home").join("Pictures").join("a.jpg"), b"x").unwrap();
    let d = crate::paths::root_path(&d).unwrap();
    (d.clone(), d.join("home"))
}

#[test]
fn breaker_b7_the_root_home_its_parents_and_system_folders_are_never_offered() {
    let (d, home) = scratch("b7");
    let cands = vec![
        (Standard::Pictures, d.clone()),
        (Standard::Videos, home.join("..")),
        (Standard::Music, home.clone()),
        (Standard::Pictures, home.join("Pictures")),
    ];
    let got = found(&cands, Some(&home));
    assert_eq!(got.len(), 1, "{got:?}");
    assert_eq!(got[0].path, home.join("Pictures"));
    #[cfg(unix)]
    {
        let root = |p: &str| (Standard::Videos, PathBuf::from(p));
        for p in ["/", "/proc", "/dev", "/etc", "/sys"] {
            assert!(found(&[root(p)], Some(&home)).is_empty(), "{p}");
        }
    }
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn breaker_b7_only_a_folder_under_home_starts_ticked() {
    let (d, home) = scratch("b7-tick");
    let elsewhere = d.join("disk").join("Music");
    std::fs::create_dir_all(&elsewhere).unwrap();
    std::fs::write(elsewhere.join("s.mp3"), b"x").unwrap();
    let got = found(
        &[
            (Standard::Pictures, home.join("Pictures")),
            (Standard::Music, elsewhere),
        ],
        Some(&home),
    );
    let ticks: Vec<_> = got.iter().map(|f| f.ticked).collect();
    // (on macOS the scratch folder is under /private/var, a system folder: "elsewhere" is
    // then not offered at all; where it is offered, it starts unticked)
    assert!(ticks[0]);
    assert!(ticks[1..].iter().all(|t| !t), "{ticks:?}");
    if cfg!(not(target_os = "macos")) {
        assert_eq!(ticks.len(), 2);
    }
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn breaker_b8_a_disabled_xdg_folder_is_no_folder_not_the_home_name() {
    let home = PathBuf::from("/home/a");
    let none = [None, None, None];
    // no user-dirs.dirs at all: the usual names (Linux only)
    let bare = standard_from(none.clone(), Some(&home), false);
    assert_eq!(bare.len(), if cfg!(target_os = "linux") { 3 } else { 0 });
    // the user's file exists and `dirs` found none (`$HOME/` turns a folder off): none
    assert!(standard_from(none, Some(&home), true).is_empty());
    // what the file does name is kept
    let named = [Some(PathBuf::from("/m/Pics")), None, None];
    assert_eq!(
        standard_from(named, Some(&home), true),
        [(Standard::Pictures, PathBuf::from("/m/Pics"))]
    );
}

#[cfg(unix)]
#[test]
fn breaker_b9_a_link_and_its_target_are_one_folder() {
    let (d, home) = scratch("b9");
    std::os::unix::fs::symlink(home.join("Pictures"), home.join("Videos")).unwrap();
    let got = found(
        &[
            (Standard::Pictures, home.join("Pictures")),
            (Standard::Videos, home.join("Videos")),
        ],
        Some(&home),
    );
    assert_eq!(got.len(), 1, "{got:?}");
    assert_eq!(got[0].path, home.join("Pictures"), "canonical");
    let _ = std::fs::remove_dir_all(&d);
}
