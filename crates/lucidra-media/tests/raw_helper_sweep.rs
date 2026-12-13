// SPDX-License-Identifier: GPL-3.0-or-later
//! Temp files a killed app leaves behind are swept when the first helper starts (re-review 8).
//! One test, one process: the sweep runs once per process.
#![cfg(unix)]
mod common;

use std::os::unix::fs::MetadataExt;
use std::time::{Duration, SystemTime};

use common::*;

#[test]
fn rereview_8_files_of_a_dead_pid_and_old_files_are_swept_at_helper_start() {
    let _g = setup_helper();
    let tmp = temp_dir("sweep");
    unsafe { std::env::set_var("TMPDIR", &tmp) };
    let uid = std::fs::metadata(&tmp).unwrap().uid();
    let private = tmp.join(format!("lucidra-raw-{uid}"));
    std::fs::create_dir_all(&private).unwrap();
    std::fs::set_permissions(
        &private,
        std::os::unix::fs::PermissionsExt::from_mode(0o700),
    )
    .unwrap();
    let dead = {
        let mut c = std::process::Command::new("true").spawn().unwrap();
        let pid = c.id();
        c.wait().unwrap();
        pid
    };
    let me = std::process::id();
    let plant = |name: String| {
        let p = private.join(name);
        std::fs::write(&p, b"x").unwrap();
        p
    };
    let dead_owner = plant(format!("{dead}-00000000000000aa.rgba"));
    let live_owner = plant(format!("{me}-00000000000000bb.rgba"));
    let aged = plant(format!("{me}-00000000000000cc.rgba"));
    std::fs::File::options()
        .write(true)
        .open(&aged)
        .unwrap()
        .set_modified(SystemTime::now() - Duration::from_secs(1200))
        .unwrap();

    let p = tmp.join("shot.dng");
    std::fs::write(&p, valid_dng_bytes()).unwrap();
    assert_valid_dng_opens(&p); // starts the helper

    assert!(!dead_owner.exists(), "a dead pid's file stays");
    assert!(!aged.exists(), "an old file stays");
    assert!(
        live_owner.exists(),
        "a running owner's fresh file was swept"
    );
    lucidra_media::image::raw_helper::shutdown();
}
