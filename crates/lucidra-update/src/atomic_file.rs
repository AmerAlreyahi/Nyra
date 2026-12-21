// SPDX-License-Identifier: GPL-3.0-or-later
//! Replace a small state file without ever leaving half of it: write a temp file next to it,
//! flush it to the disk, rename it over the old one. A crash or a full disk leaves the old file
//! (or the new one), never a truncated one. The one place for it (`std::fs::write` truncates
//! first); the journal and state files use this.
use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};

/// Replaces `path` with `bytes` (see the module doc).
pub fn write(path: &Path, bytes: &[u8]) -> io::Result<()> {
    write_with(path, |f| f.write_all(bytes))
}

/// Like [`write`], with the temp file filled by `fill` (an error from it leaves `path` alone).
pub fn write_with(path: &Path, fill: impl FnOnce(&mut File) -> io::Result<()>) -> io::Result<()> {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let dir = path.parent().filter(|d| !d.as_os_str().is_empty());
    let mut name = path
        .file_name()
        .ok_or(io::ErrorKind::InvalidInput)?
        .to_os_string();
    name.push(format!(
        ".{}-{}.tmp",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    let tmp = dir.map_or_else(|| name.clone().into(), |d| d.join(&name));
    let done = (|| {
        let mut f = OpenOptions::new().write(true).create_new(true).open(&tmp)?;
        fill(&mut f)?;
        f.sync_all()?;
        drop(f);
        fs::rename(&tmp, path)
    })();
    if done.is_err() {
        let _ = fs::remove_file(&tmp);
        return done;
    }
    // ponytail: the rename itself is made durable on Unix only (a directory handle); Windows
    // has no portable equivalent and the old file survives either way.
    #[cfg(unix)]
    if let Ok(d) = dir.map_or_else(|| File::open("."), File::open) {
        let _ = d.sync_all();
    }
    Ok(())
}

#[cfg(test)]
#[path = "atomic_file_tests.rs"]
mod tests;
