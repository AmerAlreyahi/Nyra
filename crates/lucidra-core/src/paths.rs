// SPDX-License-Identifier: GPL-3.0-or-later
//! Where the library keeps its catalog and its caches (PLAN.md §6.3): the platform data dir for
//! the database (`library.db`), the platform cache dir for thumbnails (always safe to delete).
use std::path::PathBuf;

/// Overrides the data folder (tests, perf runs, a portable install).
pub const DATA_DIR_ENV: &str = "LUCIDRA_DATA_DIR";
/// Overrides the cache folder.
pub const CACHE_DIR_ENV: &str = "LUCIDRA_CACHE_DIR";

/// `<platform data dir>/lucidra`: `$XDG_DATA_HOME/lucidra` on Linux, `%LOCALAPPDATA%\lucidra` on
/// Windows (the catalog is per machine: paths are this machine's), `~/Library/Application
/// Support/lucidra` on macOS. `LUCIDRA_DATA_DIR` wins when set. `None` without a home.
pub fn data_dir() -> Option<PathBuf> {
    from_env(DATA_DIR_ENV).or_else(|| dirs::data_local_dir().map(|d| d.join("lucidra")))
}

/// `<platform cache dir>/lucidra`: `$XDG_CACHE_HOME/lucidra` on Linux, `%LOCALAPPDATA%\lucidra\cache`
/// on Windows, `~/Library/Caches/lucidra` on macOS. `LUCIDRA_CACHE_DIR` wins when set.
pub fn cache_dir() -> Option<PathBuf> {
    from_env(CACHE_DIR_ENV).or_else(|| match cfg!(windows) {
        // (Windows has no cache dir of its own: dirs gives %LOCALAPPDATA% for both)
        true => dirs::cache_dir().map(|d| d.join("lucidra").join("cache")),
        false => dirs::cache_dir().map(|d| d.join("lucidra")),
    })
}

/// Where the single-instance lock and socket live (ADR 0015), a per-user folder: Linux
/// `$XDG_RUNTIME_DIR` (0700, per login), else the cache folder; Windows the data folder (the pipe
/// itself is named, not a file); macOS the cache folder (`~/Library/Caches/lucidra`).
pub fn instance_dir() -> Option<PathBuf> {
    match cfg!(windows) {
        true => data_dir(),
        false => dirs::runtime_dir()
            .map(|d| d.join("lucidra"))
            .or_else(cache_dir),
    }
}

fn from_env(name: &str) -> Option<PathBuf> {
    match std::env::var_os(name) {
        Some(dir) if !dir.is_empty() => Some(PathBuf::from(dir)),
        _ => None,
    }
}
