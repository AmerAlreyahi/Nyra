// SPDX-License-Identifier: GPL-3.0-or-later
//! AC-SAVER-8 `ac_saver_8_no_polling` (platform half): the OS saver is told to us, so nothing in
//! `src/power/` sleeps, times out or ticks. A fix that adds a poll here fails this test.
use std::fs;
use std::path::Path;

const FORBIDDEN: [&str; 5] = [
    "sleep(",
    "recv_timeout(",
    "wait_timeout(",
    "motion::beats",
    "time::every",
];

#[test]
fn ac_saver_8_no_polling_in_power() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/power");
    let mut files = 0;
    for entry in fs::read_dir(&dir).unwrap().flatten() {
        let path = entry.path();
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        if name.ends_with("_tests.rs") || path.extension().is_none_or(|e| e != "rs") {
            continue;
        }
        files += 1;
        let text = fs::read_to_string(&path).unwrap();
        for bad in FORBIDDEN {
            // (comments may say why there is no timer; code may not have one)
            let hit = text
                .lines()
                .filter(|l| !l.trim_start().starts_with("//"))
                .any(|l| l.contains(bad));
            assert!(!hit, "{name} polls: `{bad}`");
        }
    }
    assert!(
        files >= 3,
        "the guard scans the power folder ({files} files)"
    );
}
