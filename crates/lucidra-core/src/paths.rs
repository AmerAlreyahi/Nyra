// SPDX-License-Identifier: GPL-3.0-or-later
//! Where the library keeps its catalog and its caches (PLAN.md §6.3): the platform data dir for
//! the database (`library.db`), the platform cache dir for thumbnails (always safe to delete).
use std::path::{Path, PathBuf};

/// Overrides the data folder (tests, perf runs, a portable install).
pub const DATA_DIR_ENV: &str = "LUCIDRA_DATA_DIR";
/// Overrides the cache folder.
pub const CACHE_DIR_ENV: &str = "LUCIDRA_CACHE_DIR";

/// `<platform data dir>/nyra`: `$XDG_DATA_HOME/nyra` on Linux, `%LOCALAPPDATA%\nyra` on
/// Windows (the catalog is per machine: paths are this machine's), `~/Library/Application
/// Support/nyra` on macOS (moved there from `lucidra` by [`crate::migrate`]). `LUCIDRA_DATA_DIR` wins when set. `None` without a home.
pub fn data_dir() -> Option<PathBuf> {
    from_env(DATA_DIR_ENV).or_else(|| dirs::data_local_dir().map(|d| d.join("nyra")))
}

/// `<platform cache dir>/nyra`: `$XDG_CACHE_HOME/nyra` on Linux, `%LOCALAPPDATA%\nyra\cache`
/// on Windows, `~/Library/Caches/nyra` on macOS. `LUCIDRA_CACHE_DIR` wins when set.
pub fn cache_dir() -> Option<PathBuf> {
    from_env(CACHE_DIR_ENV).or_else(|| match cfg!(windows) {
        // (Windows has no cache dir of its own: dirs gives %LOCALAPPDATA% for both)
        true => dirs::cache_dir().map(|d| d.join("nyra").join("cache")),
        false => dirs::cache_dir().map(|d| d.join("nyra")),
    })
}

/// The user's Pictures folder (where a film's saved pictures go).
pub fn pictures_dir() -> Option<PathBuf> {
    dirs::picture_dir()
}

/// The user's Videos folder (where what is saved from a film goes).
pub fn videos_dir() -> Option<PathBuf> {
    // (a Linux desktop without xdg-user-dirs names none)
    dirs::video_dir().or_else(|| Some(dirs::home_dir()?.join("Videos")))
}

/// The user's Music folder.
pub fn music_dir() -> Option<PathBuf> {
    dirs::audio_dir()
}

/// Where the single-instance lock and socket live (ADR 0015), a per-user folder: Linux
/// `$XDG_RUNTIME_DIR` (0700, per login), else the cache folder; Windows the data folder (the pipe
/// itself is named, not a file); macOS the cache folder (`~/Library/Caches/nyra`).
pub fn instance_dir() -> Option<PathBuf> {
    match cfg!(windows) {
        true => data_dir(),
        false => dirs::runtime_dir()
            .map(|d| d.join("nyra"))
            .or_else(cache_dir),
    }
}

/// The form a folder is stored, compared and shown in as a root: canonical (links resolved, the
/// case the file system has), and on Windows without the verbatim `\\?\` prefix that
/// `fs::canonicalize` adds (`C:\Users\…`, `\\server\share\…`: what Explorer shows; std adds the
/// prefix itself when it opens a path past 260 characters). `None` when it does not exist.
pub fn root_path(path: &Path) -> Option<PathBuf> {
    std::fs::canonicalize(path).ok().map(plain)
}

/// [`root_path`] of a folder that may still be made: what is there of it is resolved, the rest is as given.
pub fn real_path(path: &Path) -> PathBuf {
    let there = path.ancestors().find_map(|p| Some((p, root_path(p)?)));
    let real = there.and_then(|(p, real)| {
        let rest = path.strip_prefix(p).ok()?;
        // (joining nothing would add a separator)
        Some(if rest.as_os_str().is_empty() {
            real
        } else {
            real.join(rest)
        })
    });
    real.unwrap_or_else(|| path.to_path_buf())
}

/// Windows' canonical paths start with `\\?\` (verbatim); shown and stored without it when it is
/// a plain drive path (`\\?\C:\…`). Elsewhere unchanged.
pub fn plain(p: PathBuf) -> PathBuf {
    #[cfg(windows)]
    {
        let Some(s) = p.to_str() else { return p };
        if let Some(rest) = s.strip_prefix(r"\\?\")
            && rest.as_bytes().get(1) == Some(&b':')
        {
            return PathBuf::from(rest);
        }
        if let Some(rest) = s.strip_prefix(r"\\?\UNC\") {
            return PathBuf::from(format!(r"\\{rest}"));
        }
    }
    p
}

fn from_env(name: &str) -> Option<PathBuf> {
    match std::env::var_os(name) {
        Some(dir) if !dir.is_empty() => Some(PathBuf::from(dir)),
        _ => None,
    }
}
