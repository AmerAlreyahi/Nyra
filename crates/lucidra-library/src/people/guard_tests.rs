// SPDX-License-Identifier: GPL-3.0-or-later
//! "Fix once, guard forever" source & signature guards for People (`docs/specs/people.md`).
use std::path::{Path, PathBuf};

fn non_test_sources() -> Vec<(PathBuf, String)> {
    fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
        for e in std::fs::read_dir(dir).unwrap().flatten() {
            let p = e.path();
            if p.is_dir() {
                walk(&p, out);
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
    let crates = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let mut files = Vec::new();
    for c in std::fs::read_dir(crates).unwrap().flatten() {
        if c.path().join("src").is_dir() {
            walk(&c.path().join("src"), &mut files);
        }
    }
    assert!(files.len() > 50, "the scan found the sources");
    files
        .into_iter()
        .map(|p| {
            let text = std::fs::read_to_string(&p).unwrap();
            let flat = text
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ")
                .to_lowercase();
            (p, flat)
        })
        .collect()
}

#[test]
fn ac_people_guard_never_merge() {
    // 1. Type-level guard: `cluster::assign` takes read-only `&[Assigned]`.
    type AssignFn = fn(
        &[super::cluster::Assigned],
        &[super::cluster::Unassigned],
        &[(super::cluster::FaceId, super::cluster::PersonId)],
        &super::cluster::Config,
    ) -> Vec<(super::cluster::FaceId, super::cluster::PersonRef)>;
    let assign_fn: AssignFn = super::cluster::assign;
    assert!(assign_fn(&[], &[], &[], &super::cluster::Config::default()).is_empty());

    // 2. Source-scan guard: `UPDATE people` and `merged_into` appear only in
    // `lucidra-library/src/people/store.rs`.
    let all = non_test_sources();
    let suffix = Path::new("people").join("store.rs");
    for needle in ["update people", "merged_into"] {
        let hits: Vec<&Path> = all
            .iter()
            .filter(|(_, text)| text.contains(needle))
            .map(|(p, _)| p.as_path())
            .collect();
        assert!(!hits.is_empty(), "expected {needle} in people/store.rs");
        assert!(
            hits.iter().all(|p| p.ends_with(&suffix)),
            "`{needle}` must appear only in lucidra-library/src/people/store.rs, found: {hits:?}"
        );
    }
}
