// SPDX-License-Identifier: GPL-3.0-or-later
//! A rename that cannot replace: it fails with `AlreadyExists` when `to` is taken, atomically,
//! so a program creating the name between our look and our move cannot lose its file. (Plain
//! `std::fs::rename` replaces on Unix and on Windows.) One implementation per OS:
//! Linux `renameat2(RENAME_NOREPLACE)`, macOS `renamex_np(RENAME_EXCL)`, Windows `MoveFileExW`
//! without `MOVEFILE_REPLACE_EXISTING`; a filesystem without the flag falls back to `link` (which
//! also fails on an existing name) followed by dropping the old name.
use std::io;
use std::path::Path;

/// Moves `from` to `to` (same folder in practice); never replaces `to`.
pub fn rename(from: &Path, to: &Path) -> io::Result<()> {
    imp(from, to)
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
fn imp(from: &Path, to: &Path) -> io::Result<()> {
    use std::ffi::CString;
    use std::os::unix::ffi::OsStrExt;
    let c = |p: &Path| {
        CString::new(p.as_os_str().as_bytes())
            .map_err(|_| io::Error::from(io::ErrorKind::InvalidInput))
    };
    let (f, t): (CString, CString) = (c(from)?, c(to)?);
    // SAFETY: two NUL-terminated strings that outlive the call.
    #[cfg(target_os = "linux")]
    let r = unsafe {
        libc::syscall(
            libc::SYS_renameat2,
            libc::AT_FDCWD,
            f.as_ptr(),
            libc::AT_FDCWD,
            t.as_ptr(),
            libc::RENAME_NOREPLACE,
        ) as i32
    };
    #[cfg(target_os = "macos")]
    let r = unsafe { libc::renamex_np(f.as_ptr(), t.as_ptr(), libc::RENAME_EXCL) };
    if r == 0 {
        return Ok(());
    }
    let e = io::Error::last_os_error();
    // the filesystem (or an old kernel) lacks the flag: hard-link the new name (fails if taken),
    // then drop the old one. Until the unlink both names are the file; a failed unlink never
    // takes the new name away unless the old one is proven still there (`link_then_unlink_with`).
    match e.raw_os_error() {
        Some(libc::ENOSYS | libc::EINVAL | libc::ENOTSUP) => link_then_unlink(&f, &t),
        _ => Err(e),
    }
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
pub(crate) fn link_then_unlink(f: &std::ffi::CStr, t: &std::ffi::CStr) -> io::Result<()> {
    link_then_unlink_with(f, t, &unlink)
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
fn unlink(p: &std::ffi::CStr) -> io::Result<()> {
    // SAFETY: a NUL-terminated string.
    match unsafe { libc::unlink(p.as_ptr()) } {
        0 => Ok(()),
        _ => Err(io::Error::last_os_error()),
    }
}

/// The entry's own device and inode (no final link followed), or `None`.
#[cfg(any(target_os = "linux", target_os = "macos"))]
fn identity(p: &std::ffi::CStr) -> Option<(u64, u64)> {
    // SAFETY: a NUL-terminated string and a zeroed out-struct the call fills.
    let mut st: libc::stat = unsafe { std::mem::zeroed() };
    (unsafe { libc::lstat(p.as_ptr(), &mut st) } == 0)
        .then_some((st.st_dev as u64, st.st_ino as u64))
}

/// [`link_then_unlink`] with the unlink of the old name as `drop_old` (a test forces its failures).
///
/// Never leaves fewer than one name: the new name is dropped again only when the old one is
/// proven to still be there and to be the same file. An `ENOENT` from the unlink means the old
/// name is already gone (a retried unlink on a network disk): that is success, and the new name
/// is then the only copy, so it stays.
#[cfg(any(target_os = "linux", target_os = "macos"))]
pub(crate) fn link_then_unlink_with(
    f: &std::ffi::CStr,
    t: &std::ffi::CStr,
    drop_old: &dyn Fn(&std::ffi::CStr) -> io::Result<()>,
) -> io::Result<()> {
    // linkat with flags 0 never follows a final symlink (plain `link` may, on macOS)
    // SAFETY: NUL-terminated strings.
    if unsafe { libc::linkat(libc::AT_FDCWD, f.as_ptr(), libc::AT_FDCWD, t.as_ptr(), 0) } != 0 {
        return Err(io::Error::last_os_error());
    }
    match drop_old(f) {
        Ok(()) => Ok(()),
        Err(e) if e.raw_os_error() == Some(libc::ENOENT) => Ok(()),
        Err(e) => {
            // the old name could not be dropped: take the new one away again, but only when the
            // old one is still there and is the same file (else the new one is the only copy)
            if identity(f).is_some() && identity(f) == identity(t) {
                let _ = unlink(t);
            }
            Err(e)
        }
    }
}

#[cfg(windows)]
fn imp(from: &Path, to: &Path) -> io::Result<()> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Storage::FileSystem::MoveFileExW;
    let w = |p: &Path| {
        p.as_os_str()
            .encode_wide()
            .chain(Some(0))
            .collect::<Vec<u16>>()
    };
    let (f, t) = (w(from), w(to));
    // SAFETY: two NUL-terminated UTF-16 strings that outlive the call; flags 0: no replace.
    if unsafe { MoveFileExW(f.as_ptr(), t.as_ptr(), 0) } == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}
