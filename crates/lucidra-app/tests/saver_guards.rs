// SPDX-License-Identifier: GPL-3.0-or-later
//! AC-SAVER-8 `ac_saver_8_one_reader`: Saver mode has one reader. A subsystem that reads the
//! setting or the OS saver itself (instead of `saver::active()`) fails here, so the rule cannot
//! be duplicated and drift.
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

fn name(p: &Path) -> String {
    p.strip_prefix(Path::new(env!("CARGO_MANIFEST_DIR")).join("src"))
        .unwrap()
        .to_string_lossy()
        .replace('\\', "/")
}

/// Lines of code (comments dropped) of every app source file, with its name.
fn code() -> Vec<(String, Vec<String>)> {
    let mut files = Vec::new();
    sources(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("src"),
        &mut files,
    );
    files
        .iter()
        .map(|f| {
            let lines = fs::read_to_string(f)
                .unwrap()
                .lines()
                .filter(|l| !l.trim_start().starts_with("//"))
                .map(String::from)
                .collect();
            (name(f), lines)
        })
        .collect()
}

#[test]
fn ac_saver_8_one_reader() {
    let all = code();
    assert!(
        all.iter().any(|(n, _)| n == "saver.rs"),
        "the guard sees the app's sources"
    );
    for (file, lines) in &all {
        for l in lines {
            // the setting is read in saver.rs only (the Battery row in Settings › General will
            // show the choice: it may name the field, nothing else may)
            assert!(
                !l.contains("general.saver")
                    || file == "saver.rs"
                    || file.starts_with("view/settings/"),
                "{file} reads general.saver: ask saver::active(): {l}"
            );
            // the OS saver is asked in saver.rs only, and only through `power::`
            assert!(
                !l.contains("platform::power::") || file == "saver.rs" || file == "app/boot.rs",
                "{file} asks the OS saver itself: {l}"
            );
            // its message is handled in saver.rs; the update only hands it over
            if l.contains("Message::OsSaver") {
                assert!(
                    file == "saver.rs"
                        || file == "app/subscription.rs"
                        || (file == "app/update.rs" && l.contains("self.os_saver(")),
                    "{file} handles Message::OsSaver itself: {l}"
                );
            }
        }
    }
}
