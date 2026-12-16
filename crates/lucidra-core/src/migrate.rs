// SPDX-License-Identifier: GPL-3.0-or-later
//! The app was called Lucidra before it was Nyra: on the first start its config, library and
//! cache folders move from `…/lucidra` to `…/nyra` (owner, 2026-12-15). Never touches user media
//! (those paths are only stored in the catalog, which moves whole) and never deletes the old
//! folder on any failure.
use std::io;
use std::path::{Path, PathBuf};

/// What happened to one folder.
#[derive(Debug, PartialEq, Eq)]
pub enum Outcome {
    /// Nothing to do: no old folder, or the new one exists (kept; the old one is left alone).
    Skipped,
    /// Renamed in one step (atomic on one volume).
    Renamed,
    /// The rename failed, so the old folder was copied, checked, and left in place.
    Copied(String),
    /// Neither worked; the old folder is untouched and the app starts fresh.
    Failed(String),
}

/// Moves `old` to `new` when only `old` exists. `rename` is a parameter so a failure can be tested.
pub fn migrate_dir(
    old: &Path,
    new: &Path,
    rename: impl Fn(&Path, &Path) -> io::Result<()>,
) -> Outcome {
    if new.symlink_metadata().is_ok() || !old.is_dir() {
        return Outcome::Skipped;
    }
    if let Some(parent) = new.parent()
        && let Err(e) = std::fs::create_dir_all(parent)
    {
        return Outcome::Failed(format!("{}: {e}", parent.display()));
    }
    let why = match rename(old, new) {
        Ok(()) => return Outcome::Renamed,
        Err(e) => e.to_string(),
    };
    // ponytail: a copy of a catalog an old Lucidra still has open may miss its newest writes;
    // the old folder stays, so nothing is lost. Close the old app before updating.
    let staging = new.with_extension("migrating");
    let _ = std::fs::remove_dir_all(&staging);
    let done = copy_tree(old, &staging).and_then(|()| match same_tree(old, &staging)? {
        true => std::fs::rename(&staging, new),
        false => Err(io::Error::other("the copy does not match the original")),
    });
    match done {
        Ok(()) => Outcome::Copied(why),
        Err(e) => {
            // (only our own half-made copy is removed)
            let _ = std::fs::remove_dir_all(&staging);
            Outcome::Failed(format!("rename: {why}; copy: {e}"))
        }
    }
}

fn copy_tree(from: &Path, to: &Path) -> io::Result<()> {
    std::fs::create_dir_all(to)?;
    for entry in std::fs::read_dir(from)? {
        let entry = entry?;
        let (src, dst) = (entry.path(), to.join(entry.file_name()));
        if entry.file_type()?.is_dir() {
            copy_tree(&src, &dst)?;
        } else {
            std::fs::copy(&src, &dst)?;
        }
    }
    Ok(())
}

/// Same names, kinds and file sizes in both trees.
fn same_tree(a: &Path, b: &Path) -> io::Result<bool> {
    fn list(dir: &Path) -> io::Result<Vec<(std::ffi::OsString, bool, u64)>> {
        let mut out = Vec::new();
        for entry in std::fs::read_dir(dir)? {
            let entry = entry?;
            let meta = entry.metadata()?;
            out.push((
                entry.file_name(),
                meta.is_dir(),
                if meta.is_dir() { 0 } else { meta.len() },
            ));
        }
        out.sort();
        Ok(out)
    }
    let (la, lb) = (list(a)?, list(b)?);
    if la != lb {
        return Ok(false);
    }
    for (name, is_dir, _) in la {
        if is_dir && !same_tree(&a.join(&name), &b.join(&name))? {
            return Ok(false);
        }
    }
    Ok(true)
}

/// The old and new default folders: config, data, cache (Windows keeps the cache inside the data
/// folder, so it moves with it). A folder named by an environment variable is the user's own and
/// is never moved.
fn folders() -> Vec<(PathBuf, PathBuf)> {
    let mut v = Vec::new();
    let named = |var| std::env::var_os(var).is_some_and(|d| !d.is_empty());
    if !named(crate::settings::CONFIG_DIR_ENV)
        && let Some(base) = dirs::config_dir()
    {
        v.push((base.join("lucidra"), base.join("nyra")));
    }
    if !named(crate::paths::DATA_DIR_ENV)
        && let Some(base) = dirs::data_local_dir()
    {
        v.push((base.join("lucidra"), base.join("nyra")));
    }
    if !cfg!(windows)
        && !named(crate::paths::CACHE_DIR_ENV)
        && let Some(base) = dirs::cache_dir()
    {
        v.push((base.join("lucidra"), base.join("nyra")));
    }
    v
}

/// Run once at start, before anything reads a folder; logs each result once.
pub fn from_lucidra() {
    for (old, new) in folders() {
        match migrate_dir(&old, &new, |a, b| std::fs::rename(a, b)) {
            Outcome::Skipped => {}
            Outcome::Renamed => eprintln!("nyra: moved {} to {}", old.display(), new.display()),
            Outcome::Copied(why) => eprintln!(
                "nyra: copied {} to {} (rename failed: {why}); the old folder is kept",
                old.display(),
                new.display()
            ),
            Outcome::Failed(why) => eprintln!(
                "nyra: could not move {} to {}: {why}; the old folder is untouched",
                old.display(),
                new.display()
            ),
        }
    }
}

#[cfg(test)]
#[path = "migrate_tests.rs"]
mod tests;
