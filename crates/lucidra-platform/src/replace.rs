// SPDX-License-Identifier: GPL-3.0-or-later
//! New contents for a file of the user's, all or nothing (the Viewer's turn of a photo): they are
//! written whole beside it, flushed to the disk, and only then take its place in one step. A
//! crash, a full disk or a file in use leaves the old file as it was.
use std::fs::{self, Metadata, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;

use crate::fileop::Failure;

/// The new file's date is the old one's plus this: a photo without a date inside keeps its place
/// among the others, and a thumbnail cache or a backup still sees that the file changed (FAT
/// counts in steps of two seconds).
const LATER: Duration = Duration::from_secs(2);

/// Reads `path`, makes its new contents with `make`, and puts them in its place. `make`'s refusal
/// comes back as it is; nothing is written then.
pub fn edit(
    path: &Path,
    make: impl FnOnce(&[u8]) -> Result<Vec<u8>, Failure>,
) -> Result<(), Failure> {
    let io = |e: io::Error| Failure::of_io(&e);
    // (a link stays a link: the file it points to is the photo)
    let path = &fs::canonicalize(path).map_err(io)?;
    let seen = fs::metadata(path).map_err(io)?;
    // (a rename over a read-only file works on Unix: its owner said no all the same)
    if seen.permissions().readonly() {
        return Err(Failure::Denied);
    }
    let new = make(&fs::read(path).map_err(io)?)?;
    let tmp = Beside::new(path).map_err(io)?;
    tmp.fill(path, &seen, &new).map_err(io)?;
    // another program saved it meanwhile: its work is not thrown away
    let now = fs::metadata(path).map_err(io)?;
    if (now.len(), now.modified().ok()) != (seen.len(), seen.modified().ok()) {
        return Err(Failure::InUse);
    }
    swap(&tmp.0, path).map_err(io)
}

/// The new file beside the old one, removed when it did not take its place.
struct Beside(PathBuf);

impl Beside {
    fn new(path: &Path) -> io::Result<Beside> {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        loop {
            let n = NEXT.fetch_add(1, Ordering::Relaxed);
            let name = format!(".nyra-{}-{n}.tmp", std::process::id());
            let tmp = path.with_file_name(name);
            match OpenOptions::new().write(true).create_new(true).open(&tmp) {
                Ok(_) => return Ok(Beside(tmp)),
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
                Err(e) => return Err(e),
            }
        }
    }

    fn fill(&self, old: &Path, seen: &Metadata, new: &[u8]) -> io::Result<()> {
        // (a copy first: it brings the permissions, and what the OS keeps beside the contents)
        fs::copy(old, &self.0)?;
        let mut f = OpenOptions::new()
            .write(true)
            .truncate(true)
            .open(&self.0)?;
        f.write_all(new)?;
        if let Ok(at) = seen.modified() {
            f.set_modified(at + LATER)?;
        }
        f.sync_all()
    }
}

impl Drop for Beside {
    fn drop(&mut self) {
        // (gone already when it took the file's place)
        let _ = fs::remove_file(&self.0);
    }
}

#[cfg(not(windows))]
fn swap(new: &Path, old: &Path) -> io::Result<()> {
    fs::rename(new, old)
}

/// `ReplaceFileW` keeps the old file's creation date, permissions and extra streams.
#[cfg(windows)]
fn swap(new: &Path, old: &Path) -> io::Result<()> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Storage::FileSystem::ReplaceFileW;
    let wide = |p: &Path| -> Vec<u16> { p.as_os_str().encode_wide().chain([0]).collect() };
    let (n, o) = (wide(new), wide(old));
    // SAFETY: two NUL-terminated strings that outlive the call; the rest are null as documented.
    let ok = unsafe {
        ReplaceFileW(
            o.as_ptr(),
            n.as_ptr(),
            std::ptr::null(),
            0,
            std::ptr::null(),
            std::ptr::null(),
        )
    };
    if ok != 0 {
        return Ok(());
    }
    let e = io::Error::last_os_error();
    match e.raw_os_error() {
        // (denied, or open in another program: the plain way would fail the same)
        Some(5 | 32 | 33) => Err(e),
        // a drive without it (some network and USB drives): both files are still there
        _ if old.exists() && new.exists() => fs::rename(new, old),
        _ => Err(e),
    }
}

#[cfg(test)]
#[path = "replace_tests.rs"]
mod tests;
