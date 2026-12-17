// SPDX-License-Identifier: GPL-3.0-or-later
//! Apply a staged, verified update the way its installer kind does (ADR 0026 §7). Called when
//! Nyra quits (or on "Restart now"); never while it runs.
pub mod archive;
pub mod msix;
pub mod pending;
pub mod setup;
pub mod swap;

use std::path::{Path, PathBuf};

use crate::channel::Channel;
use crate::error::Error;

/// Where the running copy lives.
#[derive(Debug, Clone)]
pub struct Live {
    pub exe: PathBuf,
    /// `$APPIMAGE`: the file to replace on the AppImage channel.
    pub appimage: Option<PathBuf>,
}

impl Live {
    pub fn current() -> Live {
        Live {
            exe: std::env::current_exe().unwrap_or_default(),
            appimage: std::env::var_os("APPIMAGE").map(PathBuf::from),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Applied {
    /// New files are in place; the next start runs the new version.
    Swapped,
    /// An installer was started (Setup, Windows' package manager): Nyra must exit now.
    Handed,
}

/// Applies `file` (the verified download of `version`) for `channel`. `gate` makes steps fail in
/// tests; pass `&mut || Ok(())` otherwise. `updates` is the updater's folder (journal, logs).
pub fn run(
    channel: Channel,
    file: &Path,
    version: &str,
    live: &Live,
    updates: &Path,
    relaunch: bool,
    gate: swap::Gate,
) -> Result<Applied, Error> {
    match channel {
        Channel::Setup => {
            let dir = live.exe.parent().ok_or(Error::NotWritable)?;
            setup::launch(file, dir, &updates.join("update.log"), relaunch)?;
            Ok(Applied::Handed)
        }
        Channel::Msix => msix::launch(file).map(|()| Applied::Handed),
        Channel::Zip | Channel::Tar => {
            let dir = live.exe.parent().ok_or(Error::NotWritable)?;
            swap_archive(file, version, dir, None, updates, gate)
        }
        Channel::Dmg => {
            let bundle = bundle_of(&live.exe)?;
            let dir = bundle.parent().ok_or(Error::NotWritable)?;
            swap_archive(file, version, dir, Some(&bundle), updates, gate)
        }
        Channel::AppImage => {
            let target = live.appimage.as_deref().ok_or(Error::NotWritable)?;
            swap_appimage(file, version, target, updates, gate)
        }
        Channel::Store => Err(Error::Unsupported("the Store updates Nyra")),
        Channel::Unmanaged => Err(Error::Unsupported("no installer channel")),
    }
}

/// `Nyra.app` from `…/Nyra.app/Contents/MacOS/nyra`; refused when it cannot be replaced (a
/// translocated or read-only copy: "Move Nyra to Applications to get updates").
fn bundle_of(exe: &Path) -> Result<PathBuf, Error> {
    let bundle = exe
        .parent()
        .and_then(Path::parent)
        .and_then(Path::parent)
        .filter(|b| b.extension().is_some_and(|e| e == "app"))
        .ok_or(Error::Unsupported("not running from an app bundle"))?;
    let s = bundle.to_string_lossy();
    match s.contains("/AppTranslocation/") || s.starts_with("/Volumes/") {
        true => Err(Error::NotWritable),
        false => Ok(bundle.to_path_buf()),
    }
}

/// Unpacks `archive` beside the live files and swaps. `bundle`: the macOS payload's one `Nyra.app`
/// is renamed to the live bundle's name first.
fn swap_archive(
    archive: &Path,
    version: &str,
    live_dir: &Path,
    bundle: Option<&Path>,
    updates: &Path,
    gate: swap::Gate,
) -> Result<Applied, Error> {
    let stage = live_dir.join(format!(".update-{version}"));
    let _ = swap::remove_any(&stage);
    // (creating the folder is the writability probe: a read-only install is "notify only")
    if std::fs::create_dir(&stage).is_err() {
        return Err(Error::NotWritable);
    }
    let done = (|| {
        let root = archive::unpack(archive, &stage, bundle.is_none())?;
        if let Some(bundle) = bundle {
            rename_only_entry(&root, bundle.file_name().unwrap_or_default())?;
        }
        swap::swap_tree(live_dir, &root, gate)
    })();
    // (whatever happens, the staging folder goes: no `.update-*` is left behind)
    let _ = swap::remove_any(&stage);
    finish(updates, done)
}

fn rename_only_entry(root: &Path, name: &std::ffi::OsStr) -> Result<(), Error> {
    let mut it = std::fs::read_dir(root)?.flatten();
    match (it.next(), it.next()) {
        (Some(only), None) if only.file_name() != name => {
            std::fs::rename(only.path(), root.join(name))?;
            Ok(())
        }
        (Some(_), None) => Ok(()),
        _ => Err(Error::ApplyFailed(
            "the app payload is not one bundle".into(),
        )),
    }
}

fn swap_appimage(
    file: &Path,
    version: &str,
    target: &Path,
    updates: &Path,
    gate: swap::Gate,
) -> Result<Applied, Error> {
    let dir = target.parent().ok_or(Error::NotWritable)?;
    let new = dir.join(format!(".nyra-update-{version}.new"));
    let done = (|| {
        // (a copy on the same volume as the target, so the final rename is atomic)
        std::fs::copy(file, &new).map_err(|_| Error::NotWritable)?;
        set_executable(&new)?;
        swap::swap_file(target, &new, gate)
    })();
    let _ = swap::remove_any(&new);
    finish(updates, done)
}

#[cfg(unix)]
fn set_executable(p: &Path) -> Result<(), Error> {
    use std::os::unix::fs::PermissionsExt;
    Ok(std::fs::set_permissions(
        p,
        std::fs::Permissions::from_mode(0o755),
    )?)
}

#[cfg(not(unix))]
fn set_executable(_: &Path) -> Result<(), Error> {
    Ok(())
}

fn finish(updates: &Path, done: Result<Vec<swap::Entry>, Error>) -> Result<Applied, Error> {
    let entries = done?;
    if let Err(e) = pending::record(updates, entries.clone()) {
        // (no journal: nothing could ever be put back, so put it back now)
        swap::rollback(&entries);
        return Err(e.into());
    }
    Ok(Applied::Swapped)
}

#[cfg(test)]
#[path = "apply_tests.rs"]
mod tests;
