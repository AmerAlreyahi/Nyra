// SPDX-License-Identifier: GPL-3.0-or-later
//! AC-VT-3: without libmpv a frame grab gives `NoLibrary` at once, every time, with no panic, no
//! thread and no file left (its own test process: the library is looked up once per process).
use std::time::{Duration, Instant};

use lucidra_player::mpv::{self, grab};

#[test]
fn ac_vt_3_a_missing_libmpv_is_a_quiet_no_library_and_never_retried() {
    // SAFETY: set before any thread of this test process reads the environment.
    unsafe { std::env::set_var(mpv::LIBMPV_ENV, "/nowhere/libmpv-missing.so") };
    let dir = std::env::temp_dir().join(format!("lucidra-vt-missing-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let film = dir.join("film.mp4");
    std::fs::write(&film, b"not empty").unwrap();
    for _ in 0..3 {
        let t = Instant::now();
        let got = grab::frames(&film, &dir.join("scratch"), &|| false, &mut |_| {
            panic!("no frame without libmpv")
        });
        assert_eq!(got, Err(grab::Fail::NoLibrary));
        assert!(t.elapsed() < Duration::from_secs(1));
    }
    assert!(!dir.join("scratch").exists(), "nothing written");
    assert_eq!(grab::idle_handles(), 0);
    let _ = std::fs::remove_dir_all(&dir);
}
