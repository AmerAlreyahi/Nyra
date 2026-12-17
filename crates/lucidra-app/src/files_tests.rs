// SPDX-License-Identifier: GPL-3.0-or-later
//! The app's one trash path (AC-SEL-5, AC-SEL-6) on real files.
#![allow(clippy::disallowed_methods)]

/// AC-SEL-5: a batch goes to the OS trash on one call, an answer per file, and a file that is not
/// there fails alone (the rest still go).
#[cfg(not(target_os = "macos"))]
#[test]
fn ac_sel_5_trash_many_answers_each_file() {
    use super::*;
    use lucidra_platform::testing::{Scratch, forget, has_trash};
    let d = Scratch::new("tm");
    if !has_trash(&d) {
        return;
    }
    let (a, b) = (d.file("a.jpg", "A"), d.file("b.jpg", "B"));
    let gone = a.with_file_name("gone.jpg");
    let got = trash_many(vec![a.clone(), gone.clone(), b.clone()]);
    assert_eq!(got.len(), 3);
    assert!(got[0].1.is_ok() && got[2].1.is_ok());
    assert!(got[1].1.is_err(), "a file that is not there fails alone");
    assert!(!a.exists() && !b.exists());
    // AC-SEL-6: Undo all is one listing and each answer
    let back = restore_many(vec![b.clone(), a.clone()]);
    assert!(back.iter().all(|(_, r)| r.is_ok()), "{back:?}");
    assert_eq!(std::fs::read_to_string(&a).unwrap(), "A");
    forget(&a);
    forget(&b);
}

/// AC-SEL-5 guard ("fix once, guard forever"): `lucidra_platform::trash::{trash, restore}` is
/// called from `files.rs` only, and `clippy.toml` forbids it everywhere else.
#[test]
fn ac_sel_5_one_trash_path_guard() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut stack = vec![root];
    let mut bad = Vec::new();
    while let Some(dir) = stack.pop() {
        for e in std::fs::read_dir(dir).unwrap().flatten() {
            let p = e.path();
            if p.is_dir() {
                stack.push(p);
            } else if p.extension().is_some_and(|x| x == "rs")
                && p.file_name()
                    .is_some_and(|n| n != "files.rs" && n != "files_tests.rs")
            {
                let s = std::fs::read_to_string(&p).unwrap();
                if s.contains("platform::trash::trash")
                    || s.contains("platform::trash::restore")
                    || s.contains("trash::trash(")
                    || s.contains("trash::restore(")
                {
                    bad.push(p);
                }
            }
        }
    }
    assert!(bad.is_empty(), "a third trash path: {bad:?}");
    let clippy = std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../clippy.toml"),
    )
    .unwrap();
    for m in ["trash::trash", "trash::restore", "trash::restore_many"] {
        assert!(clippy.contains(&format!("lucidra_platform::{m}")), "{m}");
    }
}
