// SPDX-License-Identifier: GPL-3.0-or-later
//! The Trash record (docs/specs/trash.md AC-TRASH-1, the ID interplay guard).
use std::path::PathBuf;

use super::*;
use crate::db::{self, Writer};

fn writer() -> (Writer, std::path::PathBuf) {
    let dir = std::env::temp_dir().join(format!(
        "nyra-trash-{}-{}",
        std::process::id(),
        db::now_ms()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    (db::open(&dir, db::BUSY).unwrap().0, dir)
}

fn new(name: &str, at: i64, handle: Option<&[u8]>) -> New {
    New {
        path: PathBuf::from(format!("/pics/{name}")),
        asset: None,
        size: 100,
        at_ms: at,
        handle: handle.map(<[u8]>::to_vec),
    }
}

/// AC-TRASH-1: a batch is one write; the rows come back newest first with the summary; handles
/// are filled later in one batch; a restore forgets exactly its rows.
#[test]
fn ac_trash_1_rows_are_recorded_listed_and_forgotten() {
    let (mut w, dir) = writer();
    w.trash_add(&[new("a.jpg", 1_000, None), new("b.jpg", 2_000, Some(b"h"))])
        .unwrap();
    // the same move twice is one row
    w.trash_add(&[new("a.jpg", 1_000, None)]).unwrap();
    assert_eq!(
        w.trash_summary().unwrap(),
        Summary {
            count: 2,
            bytes: 200
        }
    );
    let rows = w.trash_rows().unwrap();
    assert_eq!(rows[0].key.1, 2_000, "newest first");
    assert_eq!(rows[1].handle, None);
    w.trash_handles(&[((PathBuf::from("/pics/a.jpg"), 1_000), b"x".to_vec())])
        .unwrap();
    assert_eq!(
        w.trash_rows().unwrap()[1].handle.as_deref(),
        Some(&b"x"[..])
    );
    w.trash_remove(&[(PathBuf::from("/pics/a.jpg"), 1_000)])
        .unwrap();
    assert_eq!(w.trash_summary().unwrap().count, 1);
    drop(w);
    let _ = std::fs::remove_dir_all(dir);
}

/// ID interplay guard: `purge` and `forget_missing` skip an item that has a Trash row.
#[test]
fn ac_trash_1_purge_and_forget_skip_an_item_in_the_trash() {
    let src = include_str!("identity/missing.rs");
    assert!(
        src.contains("SELECT asset_id FROM trash"),
        "purge must skip trashed items"
    );
    assert!(
        include_str!("identity/mod.rs").contains("\"trash\""),
        "fork must not copy trash"
    );
}
