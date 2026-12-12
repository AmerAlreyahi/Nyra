// SPDX-License-Identifier: GPL-3.0-or-later
//! The user's media folders the OS knows about (docs/specs/media-folders.md): Pictures, Videos
//! and Music — Windows' known folders (`SHGetKnownFolderPath` through `dirs`, so a folder moved
//! to OneDrive is found where it is), macOS `~/Pictures`, `~/Movies`, `~/Music`, Linux the XDG
//! user dirs (`user-dirs.dirs`; without that file, `~/Pictures`, `~/Videos`, `~/Music`).
//!
//! Only offered, never added: the app shows them as a checklist and adds what the user confirms
//! (AGENTS rule 6). Cheap: [`found`] stats each folder and reads at most one entry of it (is it
//! empty?), it never walks one. Blocking: call it off the UI thread.
use std::path::{Path, PathBuf};

/// Which standard folder.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Standard {
    Pictures,
    Videos,
    Music,
}

impl Standard {
    pub const ALL: [Standard; 3] = [Standard::Pictures, Standard::Videos, Standard::Music];
}

/// A standard folder that exists and holds something.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found {
    pub kind: Standard,
    /// As the library stores a folder: canonical (links resolved).
    pub path: PathBuf,
    /// The path as shown: `~/Pictures` under the home folder on macOS and Linux (the
    /// Onboarding board's), else the whole path.
    pub shown: String,
    /// Ticked at first: only a folder under the home folder is (one elsewhere, a link to another
    /// disk, is offered but the user ticks it).
    pub ticked: bool,
}

/// `path` as shown: under `home` as `~/…` (not on Windows: `~` means nothing there).
pub fn shown(path: &Path, home: Option<&Path>) -> String {
    match home.and_then(|h| path.strip_prefix(h).ok()) {
        Some(rel) if !cfg!(windows) => format!("~/{}", rel.display()),
        _ => path.display().to_string(),
    }
}

/// Where the OS says each standard folder is (`None`: it names none).
pub fn standard() -> Vec<(Standard, PathBuf)> {
    // (XDG "turns a folder off" by pointing it at $HOME, which `dirs` reports as none: with a
    // user-dirs.dirs file, none means none)
    let configured = dirs::config_dir().is_some_and(|c| c.join("user-dirs.dirs").is_file());
    standard_from(
        [dirs::picture_dir(), dirs::video_dir(), dirs::audio_dir()],
        dirs::home_dir().as_deref(),
        configured,
    )
}

/// [`standard`] from what the OS said (`dirs`: Pictures, Videos, Music); `configured`: the user's
/// XDG file exists.
fn standard_from(
    dirs: [Option<PathBuf>; 3],
    home: Option<&Path>,
    configured: bool,
) -> Vec<(Standard, PathBuf)> {
    let [pictures, videos, music] = dirs;
    let or_home = |dir: Option<PathBuf>, name: &str| {
        // (Linux without user-dirs.dirs: the usual English names under home)
        dir.or_else(|| match cfg!(target_os = "linux") && !configured {
            true => home.map(|h| h.join(name)),
            false => None,
        })
    };
    [
        (Standard::Pictures, or_home(pictures, "Pictures")),
        (Standard::Videos, or_home(videos, "Videos")),
        (Standard::Music, or_home(music, "Music")),
    ]
    .into_iter()
    .filter_map(|(k, p)| p.map(|p| (k, p)))
    .collect()
}

/// Folders never offered as a media folder: the system's own.
fn system_dirs() -> Vec<PathBuf> {
    #[cfg(unix)]
    {
        [
            "/proc", "/dev", "/etc", "/sys", "/boot", "/bin", "/sbin", "/usr", "/lib", "/lib64",
            "/var", "/root", "/System", "/Library", "/private",
        ]
        .map(PathBuf::from)
        .to_vec()
    }
    #[cfg(windows)]
    {
        [
            "SystemRoot",
            "ProgramFiles",
            "ProgramFiles(x86)",
            "ProgramData",
        ]
        .iter()
        .filter_map(|v| std::env::var_os(v).map(PathBuf::from))
        .collect()
    }
}

/// A folder worth offering whatever the OS file says: not a drive or filesystem root, not the
/// home folder or one of its parents (a `user-dirs.dirs` pointing at `$HOME/..` or `/`), not a
/// system folder.
fn plausible(path: &Path, home: Option<&Path>) -> bool {
    path.parent().is_some()
        && home.is_none_or(|h| path != h && !h.starts_with(path))
        // (a folder under home is the user's even where home lives under a system folder:
        // /var/home on Fedora Silverblue, /private/var/… temp homes on macOS)
        && (home.is_some_and(|h| path.starts_with(h))
            || !system_dirs().iter().any(|s| path.starts_with(s)))
}

/// The `candidates` worth offering: folders that exist and are not empty, plausible (see
/// [`plausible`]: never `/`, the home folder or a parent of it, a system folder), each folder once
/// whatever links lead to it (the first kind keeps it).
pub fn found(candidates: &[(Standard, PathBuf)], home: Option<&Path>) -> Vec<Found> {
    // (the library keeps folders canonical: compare in that form)
    let real_home = home.map(|h| crate::paths::root_path(h).unwrap_or_else(|| h.to_path_buf()));
    let mut out: Vec<Found> = Vec::new();
    for (kind, path) in candidates {
        let Some(real) = crate::paths::root_path(path) else {
            continue;
        };
        if !plausible(&real, real_home.as_deref()) || out.iter().any(|f| f.path == real) {
            continue;
        }
        let holds_something = std::fs::read_dir(&real).is_ok_and(|mut d| d.next().is_some());
        if holds_something {
            out.push(Found {
                kind: *kind,
                shown: shown(path, home),
                ticked: real_home.as_deref().is_some_and(|h| real.starts_with(h)),
                path: real,
            });
        }
    }
    out
}

/// The user's standard media folders worth offering (blocking: a few stats).
pub fn detect() -> Vec<Found> {
    found(&standard(), dirs::home_dir().as_deref())
}

#[cfg(test)]
mod tests {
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
        assert_eq!(ticks[0], true);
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
}
