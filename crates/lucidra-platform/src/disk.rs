// SPDX-License-Identifier: GPL-3.0-or-later
//! Disk facts for the Storage card (spec ACT, AC-ACT-6): free and total bytes of the volume that
//! holds a path, and which volume that is (its label: "C:", a share, a mount point's name).
//! Blocking OS calls (`statvfs`, `GetDiskFreeSpaceExW`, a `stat` per ancestor): call them from a
//! thread, never from `view` or `update` (a hung network share blocks them).
use std::path::{Component, Path, PathBuf, Prefix};

/// Free and total bytes of a volume.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Space {
    pub free: u64,
    pub total: u64,
}

/// What a volume is called.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Label {
    /// A Windows drive letter: `C:`.
    Letter(String),
    /// A network share: `\\server\share`.
    Share(String),
    /// A mount point's last folder name (macOS, Linux): `Photos`.
    Mount(String),
    /// The volume of `/`.
    System,
}

/// The volume holding a path: roots on the same volume share one `key` (and one row).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Volume {
    pub key: PathBuf,
    pub label: Label,
}

/// Free and total bytes of the volume holding `path`; `None` when the OS does not say (the path
/// is gone, an unplugged drive).
pub fn space(path: &Path) -> Option<Space> {
    imp::space(path)
}

/// The label a Windows path names by itself (`C:`, `\\server\share`): no OS call. `None` on
/// macOS and Linux, where the mount point decides (a `stat` per ancestor: `volume`).
pub fn prefix_label(path: &Path) -> Option<Label> {
    let Some(Component::Prefix(p)) = path.components().next() else {
        return None;
    };
    Some(match p.kind() {
        Prefix::Disk(d) | Prefix::VerbatimDisk(d) => {
            Label::Letter(format!("{}:", (d as char).to_ascii_uppercase()))
        }
        Prefix::UNC(server, share) | Prefix::VerbatimUNC(server, share) => Label::Share(format!(
            "\\\\{}\\{}",
            server.to_string_lossy(),
            share.to_string_lossy()
        )),
        _ => Label::System,
    })
}

/// The volume holding `path`.
pub fn volume(path: &Path) -> Volume {
    if let Some(label) = prefix_label(path) {
        let key = match &label {
            Label::Letter(x) | Label::Share(x) | Label::Mount(x) => PathBuf::from(x),
            Label::System => PathBuf::from("\\"),
        };
        return Volume { key, label };
    }
    let key = imp::mount_point(path);
    let label = match key.file_name() {
        Some(n) => Label::Mount(n.to_string_lossy().into_owned()),
        None => Label::System,
    };
    Volume { key, label }
}

#[cfg(unix)]
mod imp {
    use super::*;
    use std::os::unix::ffi::OsStrExt;
    use std::os::unix::fs::MetadataExt;

    pub fn space(path: &Path) -> Option<Space> {
        let c = std::ffi::CString::new(path.as_os_str().as_bytes()).ok()?;
        // SAFETY: `c` is a valid NUL-terminated path; `st` is only read when statvfs returns 0.
        let st = unsafe {
            let mut st = std::mem::MaybeUninit::<libc::statvfs>::zeroed();
            if libc::statvfs(c.as_ptr(), st.as_mut_ptr()) != 0 {
                return None;
            }
            st.assume_init()
        };
        let unit = st.f_frsize as u64;
        // (`f_bavail`: what an ordinary user may still write, as the file manager shows)
        Some(Space {
            free: st.f_bavail as u64 * unit,
            total: st.f_blocks as u64 * unit,
        })
    }

    /// The highest ancestor on the same device as `path`: the mount point.
    pub fn mount_point(path: &Path) -> PathBuf {
        let Ok(dev) = std::fs::metadata(path).map(|m| m.dev()) else {
            return PathBuf::from("/");
        };
        let mut at = path.to_path_buf();
        while let Some(up) = at.parent() {
            match std::fs::metadata(up).map(|m| m.dev()) {
                Ok(d) if d == dev => at = up.to_path_buf(),
                _ => break,
            }
        }
        at
    }
}

#[cfg(windows)]
mod imp {
    use super::*;
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;

    pub fn space(path: &Path) -> Option<Space> {
        let wide: Vec<u16> = path.as_os_str().encode_wide().chain(Some(0)).collect();
        let (mut free, mut total, mut _all) = (0u64, 0u64, 0u64);
        // SAFETY: `wide` is NUL-terminated; the three outputs are valid for writes.
        let ok = unsafe { GetDiskFreeSpaceExW(wide.as_ptr(), &mut free, &mut total, &mut _all) };
        (ok != 0).then_some(Space { free, total })
    }

    pub fn mount_point(_: &Path) -> PathBuf {
        PathBuf::from("\\")
    }
}

#[cfg(not(any(unix, windows)))]
mod imp {
    use super::*;
    pub fn space(_: &Path) -> Option<Space> {
        None
    }
    pub fn mount_point(_: &Path) -> PathBuf {
        PathBuf::from("/")
    }
}

#[cfg(test)]
#[path = "disk_tests.rs"]
mod tests;
