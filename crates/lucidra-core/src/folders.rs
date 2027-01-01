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

/// Where the OS says downloads go (`None`: it does not say).
pub fn downloads() -> Option<PathBuf> {
    dirs::download_dir()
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
#[path = "folders_tests.rs"]
mod tests;
