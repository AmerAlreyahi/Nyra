// SPDX-License-Identifier: GPL-3.0-or-later
use super::*;

fn dir(name: &str) -> std::path::PathBuf {
    let d = std::env::temp_dir().join(format!("lucidra-fk-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

#[test]
fn ac_id_3_key_survives_rename_and_in_place_edit_but_not_replace() {
    let d = dir("same");
    let a = d.join("a.jpg");
    std::fs::write(&a, b"one").unwrap();
    let Some(k) = of(&a) else {
        return; // (this file system gives no creation time: matching falls back to content)
    };
    std::fs::rename(&a, d.join("b.jpg")).unwrap();
    assert_eq!(of(&d.join("b.jpg")), Some(k.clone()), "a rename keeps it");
    std::fs::write(d.join("b.jpg"), b"two, longer").unwrap();
    assert_eq!(
        of(&d.join("b.jpg")),
        Some(k.clone()),
        "an edit in place keeps it"
    );
    std::fs::write(d.join("c.jpg"), b"two, longer").unwrap();
    assert_ne!(
        of(&d.join("c.jpg")),
        Some(k),
        "another file has another key"
    );
}

#[test]
fn ac_id_5_volume_is_stable_inside_one_folder() {
    let d = dir("vol");
    std::fs::create_dir(d.join("sub")).unwrap();
    assert_eq!(volume(&d), volume(&d.join("sub")));
    assert!(volume(&d.join("nope")).is_none());
}
