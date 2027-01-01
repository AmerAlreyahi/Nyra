// SPDX-License-Identifier: GPL-3.0-or-later
//! The discs this computer has open: where each one's files are, and what the disc calls itself. Nothing on a disc
//! is read here but its label. Blocking (a drive may have to start turning): a worker thread's.
use std::path::PathBuf;

/// A disc with files on it, in a drive or an image the system opened as one.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Mounted {
    /// Its first folder: `/media/me/COAST_ROAD`, `/Volumes/COAST_ROAD`, `D:\`.
    pub root: PathBuf,
    /// Its label, as it is written on the disc; empty when it has none.
    pub label: String,
}

/// Every one, in the system's order.
pub fn mounted() -> Vec<Mounted> {
    imp::mounted()
}

#[cfg(target_os = "linux")]
mod imp {
    use super::Mounted;

    pub fn mounted() -> Vec<Mounted> {
        let Ok(list) = std::fs::read_to_string("/proc/self/mountinfo") else {
            return Vec::new();
        };
        read(&list)
    }

    /// The discs of `/proc/self/mountinfo`. ("36 35 98:0 / /mnt/disc rw,noatime master:1 - udf /dev/sr0 ro": the
    /// fields before the lone dash vary in number.)
    pub(super) fn read(list: &str) -> Vec<Mounted> {
        let mut out: Vec<Mounted> = Vec::new();
        for line in list.lines() {
            let Some((before, after)) = line.split_once(" - ") else {
                continue;
            };
            if !matches!(after.split(' ').next(), Some("udf" | "iso9660")) {
                continue;
            }
            let mut fields = before.split(' ').skip(3);
            // (a folder of the disc mounted once more is not another disc)
            let (Some("/"), Some(root)) = (fields.next(), fields.next()) else {
                continue;
            };
            let root = std::path::PathBuf::from(plain(root));
            let label = root.file_name().and_then(|n| n.to_str());
            out.push(Mounted {
                label: label.unwrap_or_default().to_string(),
                root,
            });
        }
        out
    }

    /// A path as the kernel writes it there: a space is `\040`.
    fn plain(path: &str) -> String {
        let bytes = path.as_bytes();
        let (mut out, mut i) = (Vec::with_capacity(bytes.len()), 0);
        while let Some(&b) = bytes.get(i) {
            let code = (bytes.get(i + 1..i + 4))
                .filter(|_| b == b'\\')
                .and_then(|c| std::str::from_utf8(c).ok())
                .and_then(|c| u8::from_str_radix(c, 8).ok());
            out.push(code.unwrap_or(b));
            i += if code.is_some() { 4 } else { 1 };
        }
        String::from_utf8_lossy(&out).into_owned()
    }
}

#[cfg(target_os = "macos")]
pub(crate) mod imp {
    use super::Mounted;
    use std::ffi::CStr;
    use std::os::unix::ffi::OsStrExt;

    pub fn mounted() -> Vec<Mounted> {
        of(&[b"udf", b"cd9660"])
    }

    /// What is mounted of these kinds (an audio CD is one too: `cd/macos.rs`).
    pub fn of(kinds: &[&[u8]]) -> Vec<Mounted> {
        // SAFETY: a null buffer asks how many there are.
        let n = unsafe { libc::getfsstat(std::ptr::null_mut(), 0, libc::MNT_NOWAIT) };
        let Ok(n) = usize::try_from(n) else {
            return Vec::new();
        };
        // SAFETY: `statfs` is plain data, for which all zeros is a value.
        let mut all: Vec<libc::statfs> = vec![unsafe { std::mem::zeroed() }; n + 4];
        let size = (all.len() * size_of::<libc::statfs>()) as libc::c_int;
        // SAFETY: a buffer of `size` bytes.
        let n = unsafe { libc::getfsstat(all.as_mut_ptr(), size, libc::MNT_NOWAIT) };
        all.truncate(usize::try_from(n).unwrap_or(0));
        (all.iter())
            .filter_map(|f| {
                // SAFETY: both are C strings the system wrote, inside `f`.
                let (kind, at) = unsafe {
                    (
                        CStr::from_ptr(f.f_fstypename.as_ptr()),
                        CStr::from_ptr(f.f_mntonname.as_ptr()),
                    )
                };
                if !kinds.contains(&kind.to_bytes()) {
                    return None;
                }
                let root = std::path::PathBuf::from(std::ffi::OsStr::from_bytes(at.to_bytes()));
                let label = root.file_name().and_then(|n| n.to_str());
                Some(Mounted {
                    label: label.unwrap_or_default().to_string(),
                    root,
                })
            })
            .collect()
    }
}

#[cfg(windows)]
pub(crate) mod imp {
    use super::Mounted;
    use windows_sys::Win32::Storage::FileSystem::{
        GetDriveTypeW, GetLogicalDrives, GetVolumeInformationW,
    };

    use windows_sys::Win32::System::Diagnostics::Debug::{
        SEM_FAILCRITICALERRORS, SetThreadErrorMode,
    };

    /// `DRIVE_CDROM`: what Windows calls every drive for discs, and an image it opened.
    const DISCS: u32 = 5;

    fn wide(t: &str) -> Vec<u16> {
        t.encode_utf16().chain([0]).collect()
    }

    /// The drives for discs, by their letters.
    pub fn letters() -> Vec<char> {
        // (an old Windows asks for a disc when an empty drive is looked into: this thread is told no)
        // SAFETY: a flag, and no place for the old one.
        unsafe { SetThreadErrorMode(SEM_FAILCRITICALERRORS, std::ptr::null_mut()) };
        // SAFETY: no arguments.
        let drives = unsafe { GetLogicalDrives() };
        (('A'..='Z').enumerate())
            .filter(|(i, _)| drives & (1 << i) != 0)
            .map(|(_, letter)| letter)
            // SAFETY: a string that ends in 0.
            .filter(|l| unsafe { GetDriveTypeW(wide(&format!("{l}:\\")).as_ptr()) } == DISCS)
            .collect()
    }

    pub fn mounted() -> Vec<Mounted> {
        letters()
            .into_iter()
            .filter_map(|letter| {
                let root = format!("{letter}:\\");
                let wide = wide(&root);
                let mut label = [0u16; 261];
                // SAFETY: a buffer with its length; what is not asked for is null. (An empty drive answers 0.)
                let there = unsafe {
                    GetVolumeInformationW(
                        wide.as_ptr(),
                        label.as_mut_ptr(),
                        label.len() as u32,
                        std::ptr::null_mut(),
                        std::ptr::null_mut(),
                        std::ptr::null_mut(),
                        std::ptr::null_mut(),
                        0,
                    )
                };
                let end = label.iter().position(|c| *c == 0).unwrap_or(0);
                (there != 0).then(|| Mounted {
                    root: root.into(),
                    label: String::from_utf16_lossy(&label[..end]),
                })
            })
            .collect()
    }
}

#[cfg(not(any(target_os = "linux", target_os = "macos", windows)))]
mod imp {
    pub fn mounted() -> Vec<super::Mounted> {
        Vec::new()
    }
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::*;

    /// AC-DI-10: the discs among everything that is mounted.
    #[test]
    fn the_discs_among_the_mounts() {
        let list = "22 1 8:2 / / rw,relatime shared:1 - ext4 /dev/sda2 rw\n\
            90 22 11:0 / /media/amer/COAST\\040ROAD ro,nosuid shared:5 master:2 - udf /dev/sr0 ro\n\
            91 22 11:0 /VIDEO_TS /srv/part ro - udf /dev/sr0 ro\n\
            92 22 7:3 / /run/media/Wa\\303\\255l ro - iso9660 /dev/loop3 ro\n\
            a line that says nothing\n";
        let found = imp::read(list);
        let at = |root: &str, label: &str| Mounted {
            root: root.into(),
            label: label.into(),
        };
        assert_eq!(
            found,
            [
                at("/media/amer/COAST ROAD", "COAST ROAD"),
                at("/run/media/Waíl", "Waíl")
            ]
        );
    }

    /// Asking never fails, whatever this computer has.
    #[test]
    fn asking_is_safe() {
        for d in mounted() {
            assert!(d.root.is_absolute());
        }
    }
}
