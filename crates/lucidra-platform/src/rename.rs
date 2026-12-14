// SPDX-License-Identifier: GPL-3.0-or-later
//! Rename a file in its own folder (the Viewer's F2). Never replaces another file, never moves
//! it to another folder, never deletes anything: a refused or failed rename changes nothing.
use std::path::{Path, PathBuf};

use crate::fileop::Failure;
use crate::names::{self, Rules};
use crate::noreplace;

/// Renames `from` to `name` in the same folder and gives the new path. `name` equal to the
/// current name is a success that does nothing.
///
/// A name that exists already is refused, except the same entry under another case (`a.jpg` →
/// `A.jpg` on a case-insensitive disk). The move itself never replaces (`noreplace`), so a name
/// that appears between the look and the move is refused too.
pub fn rename(from: &Path, name: &str) -> Result<PathBuf, Failure> {
    rename_under(from, name, Rules::here())
}

/// [`rename`] under `rules` (the tests try Windows' rules on any OS).
pub fn rename_under(from: &Path, name: &str, rules: Rules) -> Result<PathBuf, Failure> {
    names::check(name, rules).map_err(Failure::Name)?;
    move_to(from, from.with_file_name(name))
}

/// Gives `to` back its old name, byte for byte (an Undo of a rename: the name existed, so it is
/// not checked against the rules again; it may not even be UTF-8). `to` must be in `from`'s folder.
pub fn rename_back(from: &Path, to: &Path) -> Result<PathBuf, Failure> {
    if from.parent() != to.parent() {
        return Err(Failure::Failed("a rename stays in its folder".into()));
    }
    move_to(from, to.to_path_buf())
}

/// `from` to `to` in one folder: refuses a taken name, never replaces.
fn move_to(from: &Path, to: PathBuf) -> Result<PathBuf, Failure> {
    if to == from {
        return Ok(to);
    }
    std::fs::symlink_metadata(from).map_err(|e| Failure::of_io(&e))?;
    if std::fs::symlink_metadata(&to).is_ok() {
        // taken: only the same entry (a case-only change) may go on
        if !same_file(from, &to) {
            return Err(Failure::Exists);
        }
        case_only(from, &to)?;
    } else {
        noreplace::rename(from, &to).map_err(|e| Failure::of_io(&e))?;
    }
    Ok(to)
}

/// `from` → `to` where both spell one entry (a case-insensitive disk): through a unique temp name
/// (the disk would call a direct move a no-op or a replace). Each step is a no-replace move; when
/// the second fails (a different entry has the exact new name, as two hard links on a
/// case-sensitive disk) the first is undone, so the file keeps its name.
fn case_only(from: &Path, to: &Path) -> Result<(), Failure> {
    // a visible name that keeps the original (`A.jpg.lucidra-rename-<pid>-<n>`); a stale one of an
    // earlier crash is skipped by taking the next number (each step is a no-replace move)
    let base = from.file_name().unwrap_or_default().to_os_string();
    let mut n = 0u32;
    let tmp = loop {
        let mut name = base.clone();
        name.push(format!(".lucidra-rename-{}-{n}", std::process::id()));
        let tmp = from.with_file_name(name);
        match noreplace::rename(from, &tmp) {
            Ok(()) => break tmp,
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists && n < 100 => n += 1,
            Err(e) => return Err(Failure::of_io(&e)),
        }
    };
    match noreplace::rename(&tmp, to) {
        Ok(()) => Ok(()),
        Err(e) => match noreplace::rename(&tmp, from) {
            Err(_) => Err(Failure::Failed(format!(
                "the file is now at {} ({e})",
                tmp.display()
            ))),
            Ok(()) => Err(Failure::of_io(&e)),
        },
    }
}

/// Both paths are one directory entry under two spellings of one name (a case-insensitive disk
/// resolves both to it). Decided by the entries' own identity (device + inode, volume + file
/// index), never by what a link points to: a link and its target are two entries, and so are two
/// hard links. When an identity cannot be read the answer is "not the same" (the safe one).
fn same_file(a: &Path, b: &Path) -> bool {
    let low = |p: &Path| p.file_name().map(|n| n.to_string_lossy().to_lowercase());
    low(a) == low(b) && matches!((identity(a), identity(b)), (Some(a), Some(b)) if a == b)
}

/// The entry's own identity, not following a final link.
#[cfg(unix)]
fn identity(p: &Path) -> Option<(u64, u64)> {
    use std::os::unix::fs::MetadataExt;
    let m = std::fs::symlink_metadata(p).ok()?;
    Some((m.dev(), m.ino()))
}

#[cfg(windows)]
fn identity(p: &Path) -> Option<(u64, u64)> {
    use std::os::windows::fs::OpenOptionsExt;
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::Storage::FileSystem::{
        BY_HANDLE_FILE_INFORMATION, FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT,
        GetFileInformationByHandle,
    };
    // open the entry itself (a link is not followed), for its attributes only
    let f = std::fs::OpenOptions::new()
        .access_mode(0)
        .custom_flags(FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT)
        .open(p)
        .ok()?;
    // SAFETY: a plain out-struct and a handle that lives as long as `f`.
    let mut i: BY_HANDLE_FILE_INFORMATION = unsafe { std::mem::zeroed() };
    if unsafe { GetFileInformationByHandle(f.as_raw_handle() as _, &mut i) } == 0 {
        return None;
    }
    Some((
        i.dwVolumeSerialNumber as u64,
        (i.nFileIndexHigh as u64) << 32 | i.nFileIndexLow as u64,
    ))
}

#[cfg(test)]
#[path = "rename_tests.rs"]
mod tests;
