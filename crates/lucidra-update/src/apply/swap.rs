// SPDX-License-Identifier: GPL-3.0-or-later
//! The swap channels (zip, tar.gz, AppImage, macOS app): new files go in by rename, what they
//! replace is kept as `<name>.old` until the new version has started well, and any failing step
//! puts every rename back (ADR 0026 §7-8). `gate` is called before every change to disk; tests
//! make step k fail through it (AC-UPD-6).
use std::ffi::OsString;
use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::error::Error;

/// One thing replaced: the live path and, when it existed, where the old one was kept.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Entry {
    pub live: PathBuf,
    pub old: Option<PathBuf>,
}

/// Called before each change to disk; `Err` fails that step.
pub type Gate<'a> = &'a mut dyn FnMut() -> io::Result<()>;

fn dot_old(p: &Path) -> PathBuf {
    let mut s: OsString = p.as_os_str().to_owned();
    s.push(".old");
    PathBuf::from(s)
}

pub(crate) fn remove_any(p: &Path) -> io::Result<()> {
    match p.symlink_metadata() {
        Ok(m) if m.is_dir() => std::fs::remove_dir_all(p),
        Ok(_) => std::fs::remove_file(p),
        Err(_) => Ok(()),
    }
}

/// Puts every top-level entry of `new_root` into `live_dir` (same volume), the replaced ones kept
/// as `.old`. On any failure everything is renamed back and the error returned.
pub fn swap_tree(live_dir: &Path, new_root: &Path, gate: Gate) -> Result<Vec<Entry>, Error> {
    let mut done = Vec::new();
    match place_all(live_dir, new_root, gate, &mut done) {
        Ok(()) => Ok(done),
        Err(e) => {
            rollback(&done);
            Err(Error::ApplyFailed(e.to_string()))
        }
    }
}

fn place_all(
    live_dir: &Path,
    new_root: &Path,
    gate: Gate,
    done: &mut Vec<Entry>,
) -> io::Result<()> {
    let mut names = Vec::new();
    for e in std::fs::read_dir(new_root)? {
        names.push(e?.file_name());
    }
    names.sort();
    for name in names {
        let (live, new) = (live_dir.join(&name), new_root.join(&name));
        let old = dot_old(&live);
        let had = live.symlink_metadata().is_ok();
        if had {
            // (a leftover from an earlier update that was never confirmed)
            remove_any(&old)?;
            gate()?;
            std::fs::rename(&live, &old)?;
        }
        done.push(Entry {
            live: live.clone(),
            old: had.then_some(old),
        });
        gate()?;
        std::fs::rename(&new, &live)?;
    }
    Ok(())
}

/// Replaces the file `live` by `new` (same volume) with one atomic rename; the old file stays as
/// `.old` (a hard link, or a copy where links are not allowed).
pub fn swap_file(live: &Path, new: &Path, gate: Gate) -> Result<Vec<Entry>, Error> {
    let mut go = || -> io::Result<Entry> {
        let old = dot_old(live);
        remove_any(&old)?;
        gate()?;
        if std::fs::hard_link(live, &old).is_err() {
            std::fs::copy(live, &old)?;
        }
        gate()?;
        std::fs::rename(new, live)?;
        Ok(Entry {
            live: live.to_path_buf(),
            old: Some(old),
        })
    };
    match go() {
        Ok(e) => Ok(vec![e]),
        Err(e) => {
            // (nothing replaced yet, or the rename failed: the live file is still the old one)
            let _ = remove_any(&dot_old(live));
            Err(Error::ApplyFailed(e.to_string()))
        }
    }
}

/// Puts the old files back, newest first. Best effort: every entry is tried.
pub fn rollback(entries: &[Entry]) {
    for e in entries.iter().rev() {
        match &e.old {
            Some(old) if old.symlink_metadata().is_ok() => {
                if e.live.is_dir() {
                    let _ = std::fs::remove_dir_all(&e.live);
                }
                let _ = std::fs::rename(old, &e.live);
            }
            Some(_) => {}
            None => {
                let _ = remove_any(&e.live);
            }
        }
    }
}

/// The new version started well: the kept `.old` copies go.
pub fn confirm(entries: &[Entry]) {
    for e in entries {
        if let Some(old) = &e.old {
            let _ = remove_any(old);
        }
    }
}

#[cfg(test)]
#[path = "swap_tests.rs"]
mod tests;
