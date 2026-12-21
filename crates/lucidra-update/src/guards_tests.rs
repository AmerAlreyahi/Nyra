// SPDX-License-Identifier: GPL-3.0-or-later
//! The guards every later change must pass (docs/specs/updates.md "Guard").
use std::path::{Path, PathBuf};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn rust_files(dir: &Path, out: &mut Vec<PathBuf>) {
    for e in std::fs::read_dir(dir).unwrap().flatten() {
        let p = e.path();
        match p.is_dir() {
            true => rust_files(&p, out),
            false if p.extension().is_some_and(|x| x == "rs") => out.push(p),
            false => {}
        }
    }
}

/// Guard 1: the test overrides (env names, the plain-HTTP client) exist only behind the
/// `update-e2e` feature, so a release build has neither.
#[test]
fn ac_upd_guard_release_has_no_overrides() {
    let mut files = Vec::new();
    rust_files(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("src"),
        &mut files,
    );
    for f in files
        .iter()
        .filter(|f| !f.to_string_lossy().ends_with("_tests.rs") && !f.ends_with("test_support.rs"))
    {
        let src = std::fs::read_to_string(f).unwrap();
        for name in ["NYRA_UPDATE_FEED", "NYRA_UPDATE_KEY", "NYRA_UPDATE_VERSION"] {
            if src.contains(name) {
                assert!(f.ends_with("updater.rs"), "{name} in {f:?}");
                let before = &src[..src.find(name).unwrap()];
                let gate = before
                    .rfind("#[cfg(feature = \"update-e2e\")]")
                    .expect("a feature gate before the override");
                assert!(
                    src[gate..src.find(name).unwrap()].lines().count() < 12,
                    "{name} is not directly under the gate"
                );
            }
        }
        if src.contains("fn insecure") {
            assert!(
                src.contains("#[cfg(any(test, feature = \"update-e2e\"))]\n    pub fn insecure")
            );
        }
    }
    let manifest =
        std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml")).unwrap();
    assert!(manifest.contains("update-e2e = []") && !manifest.contains("default = "));
}

/// Guard 4: no secret key is tracked by git or sits in the tree.
#[test]
fn ac_upd_guard_keys_no_secret_key_in_the_repo() {
    let out = std::process::Command::new("git")
        .arg("-C")
        .arg(root())
        .args(["ls-files", "-z"])
        .output();
    let Some(out) = out.ok().filter(|o| o.status.success()) else {
        return;
    };
    for f in String::from_utf8_lossy(&out.stdout)
        .split('\0')
        .filter(|f| !f.is_empty())
    {
        assert!(!f.ends_with(".key"), "a key file is tracked: {f}");
        let Ok(text) = std::fs::read_to_string(root().join(f)) else {
            continue;
        };
        // (built with concat! so this file does not contain the marker itself)
        assert!(
            !text.contains(concat!(
                "untrusted comment: minisign encrypted ",
                "secret key"
            )) && !text.contains(concat!("untrusted comment: rsign encrypted ", "secret key")),
            "a secret key is in {f}"
        );
    }
}

/// Guard 5: the Inno AppId never changes (an update must upgrade the install in place).
#[test]
fn ac_upd_guard_appid_never_changes() {
    let iss = std::fs::read_to_string(root().join("packaging/windows/nyra.iss")).unwrap();
    assert!(iss.contains("AppId={{3EB7365D-601B-4B45-AAB0-8370E50DE287}"));
}

/// AC-UPD-1: every installer writes its channel word (the app finds it with `channel::detect`).
#[test]
fn ac_upd_1_every_installer_writes_its_channel_file() {
    let read = |p: &str| std::fs::read_to_string(root().join(p)).unwrap();
    assert!(
        read("packaging/windows/nyra.iss").contains("'setup'"),
        "Setup"
    );
    assert!(
        read("packaging/linux/build-appimage.sh").contains("usr/bin/channel"),
        "AppImage"
    );
    assert!(
        read("packaging/macos/build-dmg.sh").contains("Contents/Resources/channel"),
        "dmg"
    );
    let ci = read(".github/workflows/ci.yml");
    for line in [
        "-Value 'msix'",
        "-Value 'zip'",
        "echo tar > dist/nyra-linux-x64/channel",
    ] {
        assert!(ci.contains(line), "ci.yml: {line}");
    }
}

/// Guard: the journal and the state file are replaced through `lucidra_core::atomic_file`, never
/// `std::fs::write` (it truncates first: a crash or a full disk would lose the rollback state).
#[test]
fn ac_upd_guard_state_files_are_written_atomically() {
    for f in ["src/apply/pending.rs", "src/state.rs"] {
        let src = std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join(f)).unwrap();
        assert!(src.contains("atomic_file::write"), "{f}");
        assert!(!src.contains("fs::write("), "{f} truncates in place");
    }
}
