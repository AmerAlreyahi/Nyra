// SPDX-License-Identifier: GPL-3.0-or-later
use std::io::{Error, Write};

use super::*;

fn dir(tag: &str) -> std::path::PathBuf {
    let d = std::env::temp_dir().join(format!("lucidra-atomic-{tag}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d).unwrap();
    d
}

#[test]
fn replaces_the_file_and_leaves_no_temp() {
    let d = dir("ok");
    let p = d.join("state.json");
    write(&p, b"one").unwrap();
    write(&p, b"two").unwrap();
    assert_eq!(fs::read(&p).unwrap(), b"two");
    assert_eq!(fs::read_dir(&d).unwrap().count(), 1);
    let _ = fs::remove_dir_all(&d);
}

/// A write that dies half way (a full disk) keeps the old file whole and leaves no temp file.
#[test]
fn a_failed_write_keeps_the_old_file() {
    let d = dir("fail");
    let p = d.join("state.json");
    write(&p, b"old state").unwrap();
    let err = write_with(&p, |f| {
        f.write_all(b"new st")?;
        Err(Error::other("disk full"))
    })
    .unwrap_err();
    assert_eq!(err.to_string(), "disk full");
    assert_eq!(fs::read(&p).unwrap(), b"old state");
    assert_eq!(fs::read_dir(&d).unwrap().count(), 1, "no temp left");
    let _ = fs::remove_dir_all(&d);
}
