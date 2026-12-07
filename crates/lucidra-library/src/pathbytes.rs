// SPDX-License-Identifier: GPL-3.0-or-later
//! Paths as the database stores them (ADR 0013 §2): the OS's own bytes, never a lossy string, so a
//! non-UTF-8 name on Linux or an unpaired surrogate on Windows still opens. Unix: the raw bytes;
//! Windows: the UTF-16 units, little-endian. A catalog is per machine (its paths are this
//! machine's), so the encoding never travels.
use std::ffi::OsString;
use std::path::{Path, PathBuf};

/// `path`'s stored bytes.
pub fn to_bytes(path: &Path) -> Vec<u8> {
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStrExt;
        path.as_os_str().as_bytes().to_vec()
    }
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStrExt;
        path.as_os_str()
            .encode_wide()
            .flat_map(u16::to_le_bytes)
            .collect()
    }
}

/// The path of stored `bytes` (what [`to_bytes`] wrote).
pub fn from_bytes(bytes: &[u8]) -> PathBuf {
    PathBuf::from(os_string(bytes))
}

/// The OS string of stored `bytes`.
pub fn os_string(bytes: &[u8]) -> OsString {
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStrExt;
        std::ffi::OsStr::from_bytes(bytes).to_os_string()
    }
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStringExt;
        let (units, _) = bytes.as_chunks::<2>();
        let wide: Vec<u16> = units.iter().map(|b| u16::from_le_bytes(*b)).collect();
        OsString::from_wide(&wide)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ac_lib_9_arabic_and_odd_names_round_trip() {
        for p in ["صور/رحلة وادي رم/IMG_1.jpg", "a b/ç.png", "x"] {
            assert_eq!(from_bytes(&to_bytes(Path::new(p))), Path::new(p));
        }
    }

    #[cfg(unix)]
    #[test]
    fn ac_lib_9_a_non_utf8_name_round_trips() {
        use std::os::unix::ffi::OsStrExt;
        let p = Path::new(std::ffi::OsStr::from_bytes(b"dir/\xff\xfe.jpg"));
        assert_eq!(from_bytes(&to_bytes(p)), p);
    }
}
