// SPDX-License-Identifier: GPL-3.0-or-later
//! AC-SAVER-8 (library half). Source scans, so a second way to pause the library, or a poll at
//! the gate, fails the gate instead of waiting for a review to notice.
use std::fs;
use std::path::{Path, PathBuf};

fn sources(dir: &Path, out: &mut Vec<PathBuf>) {
    for e in fs::read_dir(dir).unwrap().flatten() {
        let p = e.path();
        if p.is_dir() {
            sources(&p, out);
        } else if p.extension().is_some_and(|x| x == "rs")
            && !p
                .file_name()
                .unwrap()
                .to_string_lossy()
                .ends_with("_tests.rs")
        {
            out.push(p);
        }
    }
}

/// Lines of code (comments dropped).
fn code(p: &Path) -> Vec<String> {
    fs::read_to_string(p)
        .unwrap()
        .lines()
        .filter(|l| !l.trim_start().starts_with("//"))
        .map(String::from)
        .collect()
}

fn src() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("src")
}

/// `ac_saver_8_no_polling`: the gate blocks in a condvar; it never sleeps or times out.
#[test]
fn ac_saver_8_no_polling_at_the_gate() {
    let gate = src().join("gate.rs");
    for bad in [
        "sleep(",
        "recv_timeout(",
        "wait_timeout(",
        "motion::beats",
        "time::every",
    ] {
        assert!(
            !code(&gate).iter().any(|l| l.contains(bad)),
            "gate.rs polls: `{bad}`"
        );
    }
}

/// `ac_saver_8_one_gate`: the only pause is `gate.rs`. `walk.rs` (the folder stack's wake-up) and
/// `index.rs` (the in-flight rows' back-pressure) keep their own condvars: they wait for work or
/// room, they do not hold work back for a reason.
#[test]
fn ac_saver_8_one_gate() {
    let mut files = Vec::new();
    sources(&src(), &mut files);
    for f in files {
        let name = f.file_name().unwrap().to_string_lossy().into_owned();
        if ["gate.rs", "walk.rs", "index.rs"].contains(&name.as_str()) {
            continue;
        }
        for l in code(&f) {
            assert!(
                !l.contains("Condvar"),
                "{name}: a second wait/pause path: {l}"
            );
            let low = l.to_lowercase();
            assert!(
                !(l.contains("AtomicBool") && (low.contains("pause") || low.contains("hold"))),
                "{name}: another pause flag (use gate::Gate): {l}"
            );
        }
    }
}
