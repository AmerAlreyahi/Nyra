// SPDX-License-Identifier: GPL-3.0-or-later
//! "Fix once, guard forever" for item identity (ADR 0024 "Guards"): the two places that insert and
//! delete assets are the only ones, and every table that hangs off an item is handled by `fork`
//! and cascades. A future change that does either elsewhere fails the gate here.
use std::path::{Path, PathBuf};

use super::*;
use crate::db;

/// Every `.rs` file under `crates/*/src` that is not a test file.
fn sources() -> Vec<(PathBuf, String)> {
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
            // (whitespace and case do not hide a statement)
            let flat = text
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ")
                .to_lowercase();
            (p, flat)
        })
        .collect()
}

/// The files whose text holds `needle` as a statement (not the start of a longer name).
fn files_with<'a>(all: &'a [(PathBuf, String)], needle: &str) -> Vec<&'a Path> {
    all.iter()
        .filter(|(_, t)| {
            t.match_indices(needle).any(|(i, _)| {
                !t[i + needle.len()..].starts_with(|c: char| c.is_alphanumeric() || c == '_')
            })
        })
        .map(|(p, _)| p.as_path())
        .collect()
}

fn only(found: Vec<&Path>, file: &str) {
    // (a server's items are the server's: no identity to keep, no missing state, ADR 0031. `remote` writes
    // and drops those, by their own root alone.)
    let src = Path::new("lucidra-library").join("src");
    let theirs = [src.join("remote.rs"), src.join("remote").join("songs.rs")];
    let ok = (found
        .iter()
        .filter(|p| !theirs.iter().any(|t| p.ends_with(t))))
    .all(|p| p.ends_with(Path::new("identity").join(file)));
    assert!(ok, "only identity/{file} may do this, found: {found:?}");
}

#[test]
fn ac_id_guard_one_place_deletes_assets_and_one_inserts_them() {
    let all = sources();
    only(files_with(&all, "delete from assets"), "missing.rs");
    for insert in [
        "insert into assets",
        "insert or ignore into assets",
        "insert or replace into assets",
    ] {
        only(files_with(&all, insert), "mod.rs");
    }
    // (the guard sees the statements: the one place does have them)
    assert!(!files_with(&all, "delete from assets").is_empty());
    assert!(!files_with(&all, "insert into assets").is_empty());
}

#[test]
fn ac_id_guard_every_table_that_references_an_item_cascades_and_is_forked_or_not_on_purpose() {
    let dir = std::env::temp_dir().join(format!("lucidra-guard-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let (w, _) = db::open(&dir, db::BUSY).unwrap();
    let conn = w.conn();
    let tables: Vec<String> = conn
        .prepare("SELECT name FROM sqlite_master WHERE type = 'table'")
        .unwrap()
        .query_map([], |r| r.get(0))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap();
    let mut seen = 0;
    for t in tables {
        let mut st = conn
            .prepare(&format!(
                "SELECT \"table\", on_delete FROM pragma_foreign_key_list('{t}')"
            ))
            .unwrap();
        let fks: Vec<(String, String)> = st
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        for (to, on_delete) in fks {
            if to != "assets" {
                continue;
            }
            seen += 1;
            assert_eq!(
                on_delete, "CASCADE",
                "{t} references assets(id) without ON DELETE CASCADE"
            );
            assert!(
                FORK_COPIED_TABLES.contains(&t.as_str())
                    || FORK_NOT_COPIED_TABLES.contains(&t.as_str()),
                "{t} references assets(id): add it to identity::fork's copy list or say why not"
            );
        }
    }
    assert!(seen >= 2, "the guard saw the tables ({seen})");
}

#[test]
fn ac_id_guard_one_place_says_which_items_nyras_trash_keeps() {
    let all = sources();
    only(files_with(&all, "select asset_id from trash"), "missing.rs");
    let n = all
        .iter()
        .filter(|(p, _)| p.ends_with(Path::new("identity").join("missing.rs")))
        .map(|(_, t)| t.matches("select asset_id from trash").count())
        .sum::<usize>();
    assert_eq!(n, 1, "one definition (KEPT_BY_TRASH), used by every caller");
}
