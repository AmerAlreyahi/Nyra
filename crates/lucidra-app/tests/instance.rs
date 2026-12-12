// SPDX-License-Identifier: GPL-3.0-or-later
//! Single instance end to end (ADR 0015, docs/specs/single-instance.md): the real `lucidra`
//! binary, started while an instance of its library runs, hands its paths over and exits at once,
//! without a window (this test endpoint stands in for the running app; the CI runners and this
//! container have no display for a second window anyway). Its own data, cache and runtime
//! folders: never the user's.
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use lucidra_platform::instance::{self, Claim, Endpoint, Item};

fn temp(name: &str) -> PathBuf {
    // /tmp on Unix: macOS's temp_dir (/var/folders/…/T/) makes the socket path longer than
    // sun_path allows, and Endpoint::new then (rightly) turns single instance off.
    // Canonical on Unix: on macOS /tmp links to /private/tmp, and forwarded paths are canonical.
    let root = if cfg!(unix) {
        PathBuf::from("/tmp").canonicalize().unwrap()
    } else {
        std::env::temp_dir()
    };
    let d = root.join(format!("lucidra-si-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

/// Where the binary looks for the endpoint with these folders (`paths::instance_dir`).
fn instance_dir(data: &Path, cache: &Path, runtime: &Path) -> PathBuf {
    match (cfg!(windows), cfg!(target_os = "linux")) {
        (true, _) => data.to_path_buf(),
        (false, true) => runtime.join("lucidra"),
        (false, false) => cache.to_path_buf(),
    }
}

/// Runs the binary with `args`; its status and how long it took (killed after 20 s).
fn launch(
    args: &[&std::ffi::OsStr],
    data: &Path,
    cache: &Path,
    runtime: &Path,
) -> (bool, Duration) {
    let started = Instant::now();
    let mut child = Command::new(env!("CARGO_BIN_EXE_lucidra"))
        .args(args)
        .env("LUCIDRA_DATA_DIR", data)
        .env("LUCIDRA_CACHE_DIR", cache)
        .env("XDG_RUNTIME_DIR", runtime)
        // (no display: if it did not forward, it would fail to make its window, not hang)
        .env_remove("DISPLAY")
        .env_remove("WAYLAND_DISPLAY")
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let deadline = started + Duration::from_secs(20);
    loop {
        if let Some(st) = child.try_wait().unwrap() {
            return (st.success(), started.elapsed());
        }
        if Instant::now() > deadline {
            let _ = child.kill();
            let _ = child.wait();
            panic!("the second launch hung");
        }
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn ac_si_1_a_second_launch_forwards_files_and_folders_and_exits_without_a_window() {
    let base = temp("cli");
    let (data, cache, runtime) = (base.join("data"), base.join("cache"), base.join("run"));
    for d in [&data, &cache, &runtime] {
        std::fs::create_dir_all(d).unwrap();
    }
    let at = Endpoint::new(&instance_dir(&data, &cache, &runtime), &data).unwrap();
    let Claim::Primary(running) = instance::claim(&at, &[], Duration::from_secs(1)) else {
        panic!("the stand-in for the running app");
    };
    let (to, got) = mpsc::channel();
    running
        .serve(move |items| {
            let _ = to.send(items);
        })
        .unwrap();
    // a photo with an Arabic name and spaces, a folder
    let photos = base.join("My Photos");
    std::fs::create_dir_all(&photos).unwrap();
    let photo = photos.join("رحلة وادي رم.jpg");
    std::fs::write(&photo, b"x").unwrap();
    let (ok, took) = launch(
        &[photo.as_os_str(), photos.as_os_str()],
        &data,
        &cache,
        &runtime,
    );
    assert!(ok, "the second launch exits 0");
    assert!(took < Duration::from_secs(5), "{took:?}");
    assert_eq!(
        got.recv_timeout(Duration::from_secs(2)).unwrap(),
        vec![
            Item {
                path: photo.clone(),
                folder: false
            },
            Item {
                path: photos.clone(),
                folder: true
            }
        ]
    );
    // a relative path arrives absolute (the running app has another working directory)
    let mut child = Command::new(env!("CARGO_BIN_EXE_lucidra"));
    let st = child
        .arg("رحلة وادي رم.jpg")
        .current_dir(&photos)
        .env("LUCIDRA_DATA_DIR", &data)
        .env("LUCIDRA_CACHE_DIR", &cache)
        .env("XDG_RUNTIME_DIR", &runtime)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .unwrap();
    assert!(st.success());
    assert_eq!(
        got.recv_timeout(Duration::from_secs(2)).unwrap(),
        vec![Item {
            path: photo,
            folder: false
        }]
    );
    // no path: the running window only comes to the front
    let (ok, _) = launch(&[], &data, &cache, &runtime);
    assert!(ok);
    assert!(got.recv_timeout(Duration::from_secs(2)).unwrap().is_empty());
    drop(running);
    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn ac_si_8_the_self_tests_never_forward() {
    let base = temp("selftest");
    let (data, cache, runtime) = (base.join("data"), base.join("cache"), base.join("run"));
    let at = Endpoint::new(&instance_dir(&data, &cache, &runtime), &data).unwrap();
    let Claim::Primary(running) = instance::claim(&at, &[], Duration::from_secs(1)) else {
        panic!()
    };
    let (to, got) = mpsc::channel::<Vec<Item>>();
    running
        .serve(move |items| {
            let _ = to.send(items);
        })
        .unwrap();
    // (a file that does not decode: the self-test runs and fails on its own, nothing forwarded)
    let bad = base.join("not an image.jpg");
    std::fs::write(&bad, b"no").unwrap();
    let (ok, _) = launch(
        &["--self-test-image".as_ref(), bad.as_os_str()],
        &data,
        &cache,
        &runtime,
    );
    assert!(!ok, "the self-test ran (and failed on the bad file)");
    let (ok, _) = launch(&["--version".as_ref()], &data, &cache, &runtime);
    assert!(ok);
    assert!(got.recv_timeout(Duration::from_millis(300)).is_err());
    drop(running);
    let _ = std::fs::remove_dir_all(&base);
}
