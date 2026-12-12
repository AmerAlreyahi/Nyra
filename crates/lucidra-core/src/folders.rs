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
    pub path: PathBuf,
    /// The path as shown: `~/Pictures` under the home folder on macOS and Linux (the
    /// Onboarding board's), else the whole path.
    pub shown: String,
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
    let home = dirs::home_dir();
    let or_home = |dir: Option<PathBuf>, name: &str| {
        // (Linux without user-dirs.dirs: the usual English names under home)
        dir.or_else(|| match cfg!(target_os = "linux") {
            true => home.as_ref().map(|h| h.join(name)),
            false => None,
        })
    };
    [
        (Standard::Pictures, or_home(dirs::picture_dir(), "Pictures")),
        (Standard::Videos, or_home(dirs::video_dir(), "Videos")),
        (Standard::Music, or_home(dirs::audio_dir(), "Music")),
    ]
    .into_iter()
    .filter_map(|(k, p)| p.map(|p| (k, p)))
    .collect()
}

/// The `candidates` worth offering: folders that exist and are not empty, never the home
/// folder itself (XDG sets an unused dir to `$HOME`), each path once (the first kind keeps it).
pub fn found(candidates: &[(Standard, PathBuf)], home: Option<&Path>) -> Vec<Found> {
    let mut out: Vec<Found> = Vec::new();
    for (kind, path) in candidates {
        if home.is_some_and(|h| h == path) || out.iter().any(|f| &f.path == path) {
            continue;
        }
        let holds_something = std::fs::read_dir(path).is_ok_and(|mut d| d.next().is_some());
        if holds_something {
            out.push(Found {
                kind: *kind,
                path: path.clone(),
                shown: shown(path, home),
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
}
