// SPDX-License-Identifier: GPL-3.0-or-later
use super::*;

/// AC-ACT-6a/d: free space is read from the OS, never more than the total, and a missing path
/// reads as nothing (the card shows "—").
#[test]
fn ac_act_6d_space_of_a_real_folder_and_of_a_missing_one() {
    let s = space(&std::env::temp_dir()).expect("temp dir has a volume");
    assert!(s.total > 0 && s.free <= s.total, "{s:?}");
    assert_eq!(space(Path::new("/no/such/folder-nyra-act")), None);
}

/// AC-ACT-6e: a Windows path is labelled by its drive letter (upper case), a share by its name.
#[cfg(windows)]
#[test]
fn ac_act_6e_windows_labels() {
    assert_eq!(
        volume(Path::new(r"c:\Pictures")).label,
        Label::Letter("C:".into())
    );
    assert_eq!(
        volume(Path::new(r"\\nas\photos\2020")).label,
        Label::Share(r"\\nas\photos".into())
    );
}

/// AC-ACT-6e: on Unix a folder is labelled by its mount point's name; roots on one volume share
/// the key.
#[cfg(unix)]
#[test]
fn ac_act_6e_unix_roots_on_one_volume_share_a_key() {
    let tmp = std::env::temp_dir();
    let a = volume(&tmp);
    assert_eq!(
        a,
        volume(&tmp.join("..").canonicalize().unwrap_or(tmp.clone()))
    );
    assert!(a.key.is_absolute());
    assert_eq!(volume(Path::new("/")).label, Label::System);
}
