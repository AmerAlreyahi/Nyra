// SPDX-License-Identifier: GPL-3.0-or-later
//! The OS's own name for a file (ADR 0024 §3): `volume ‖ file id ‖ created`. It survives a rename
//! or a move on one drive, and an edit in place, so the catalog can follow a file without reading
//! it. The creation time is part of the key because a file system may hand a freed inode (or file
//! id) to a new file; where the OS gives no creation time there is no key (`None`) and matching
//! falls back to the content. A key is only ever compared on the machine that made it.
use std::path::Path;
use std::time::UNIX_EPOCH;

/// The key of the file at `path` (links are not followed), or `None` when the OS cannot say.
pub fn of(path: &Path) -> Option<Vec<u8>> {
    let meta = std::fs::symlink_metadata(path).ok()?;
    let created = meta.created().ok()?.duration_since(UNIX_EPOCH).ok()?;
    let (volume, file) = ids(path, &meta)?;
    let mut key = Vec::with_capacity(8 + file.len() + 12);
    key.extend_from_slice(&volume.to_le_bytes());
    key.extend_from_slice(&file);
    key.extend_from_slice(&created.as_secs().to_le_bytes());
    key.extend_from_slice(&created.subsec_nanos().to_le_bytes());
    Some(key)
}

/// The volume (drive, mount) `path` is on, as bytes, or `None` when the OS cannot say. A root's
/// volume is recorded after a scan that found files; a folder that is there but empty on another
/// volume is an unmounted drive, not a library someone emptied (ADR 0024 §7).
pub fn volume(path: &Path) -> Option<Vec<u8>> {
    let meta = std::fs::metadata(path).ok()?;
    Some(ids(path, &meta)?.0.to_le_bytes().to_vec())
}

#[cfg(unix)]
fn ids(_path: &Path, meta: &std::fs::Metadata) -> Option<(u64, Vec<u8>)> {
    use std::os::unix::fs::MetadataExt;
    Some((meta.dev(), meta.ino().to_le_bytes().to_vec()))
}

/// Windows: the 64-bit volume serial and the 128-bit file id (NTFS' sequence number inside it)
/// from one attributes-only open (`FILE_FLAG_BACKUP_SEMANTICS`: folders open too).
#[cfg(windows)]
fn ids(path: &Path, _meta: &std::fs::Metadata) -> Option<(u64, Vec<u8>)> {
    use std::os::windows::ffi::OsStrExt;
    use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
    use windows_sys::Win32::Foundation::INVALID_HANDLE_VALUE;
    use windows_sys::Win32::Storage::FileSystem::{
        CreateFileW, FILE_FLAG_BACKUP_SEMANTICS, FILE_ID_INFO, FILE_SHARE_DELETE, FILE_SHARE_READ,
        FILE_SHARE_WRITE, FileIdInfo, GetFileInformationByHandleEx, OPEN_EXISTING,
    };
    let wide: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
    // SAFETY: `wide` is NUL-terminated and outlives the call; the handle is owned at once.
    let handle = unsafe {
        let h = CreateFileW(
            wide.as_ptr(),
            0,
            FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
            std::ptr::null(),
            OPEN_EXISTING,
            FILE_FLAG_BACKUP_SEMANTICS,
            0,
        );
        if h == INVALID_HANDLE_VALUE {
            return None;
        }
        OwnedHandle::from_raw_handle(h as *mut std::ffi::c_void)
    };
    let mut info = std::mem::MaybeUninit::<FILE_ID_INFO>::zeroed();
    // SAFETY: `info` is a FILE_ID_INFO-sized buffer and the handle is open.
    let ok = unsafe {
        GetFileInformationByHandleEx(
            handle.as_raw_handle() as isize,
            FileIdInfo,
            info.as_mut_ptr().cast(),
            std::mem::size_of::<FILE_ID_INFO>() as u32,
        )
    };
    if ok == 0 {
        return None;
    }
    // SAFETY: the call above filled it.
    let info = unsafe { info.assume_init() };
    Some((info.VolumeSerialNumber, info.FileId.Identifier.to_vec()))
}

#[cfg(test)]
#[path = "filekey_tests.rs"]
mod tests;
