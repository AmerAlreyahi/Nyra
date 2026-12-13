// SPDX-License-Identifier: GPL-3.0-or-later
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
