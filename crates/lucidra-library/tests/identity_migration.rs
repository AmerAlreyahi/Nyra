// SPDX-License-Identifier: GPL-3.0-or-later
//! Migration 5 (ADR 0024; docs/specs/stable-identity.md "Migration"): a catalog of schema 4 with
//! favourites and paths marked `rekey` opens at 5 with every row and favourite intact and no file
//! read, in under a second for 100k assets; the paths that were marked resolve to their own items
//! at the next scan (no new item, no lost favourite).
mod common;

use std::time::Instant;

use common::*;
use lucidra_library::db::{self, MIGRATIONS};
use rusqlite::{Connection, params};

const N: usize = 100_000;

fn hex(n: usize) -> String {
    format!("{n:064x}")
}

#[test]
fn ac_id_migration_100k_assets_open_at_5_with_content_ids_and_favourites_intact_in_time() {
    let dir = temp("migrate-100k").join("data");
    std::fs::create_dir_all(&dir).unwrap();
    {
        let conn = Connection::open(dir.join(db::FILE)).unwrap();
        conn.pragma_update(None, "journal_mode", "WAL").unwrap();
        for sql in &MIGRATIONS[..4] {
            conn.execute_batch(sql).unwrap();
        }
        conn.pragma_update(None, "user_version", 4).unwrap();
        // (an existing install has built its search index)
        conn.execute("UPDATE meta SET value = '1' WHERE key = 'fts_built'", [])
            .unwrap();
        conn.execute(
            "INSERT INTO roots(path, added_at, updated_at) VALUES(x'2f70', 0, 0)",
            [],
        )
        .unwrap();
        let tx = conn.unchecked_transaction().unwrap();
        {
            let mut a = tx
                .prepare(
                    "INSERT INTO assets(id, kind, size, favorite, updated_at) VALUES(?1, 'image', 10, ?2, 0)",
                )
                .unwrap();
            let mut p = tx
                .prepare(
                    "INSERT INTO asset_paths(asset_id, root_id, rel_path, mtime, size, rekey) VALUES(?1, 1, ?2, 5, 10, ?3)",
                )
                .unwrap();
            for i in 0..N {
                a.execute(params![hex(i), i64::from(i % 100 == 0)]).unwrap();
                p.execute(params![
                    hex(i),
                    format!("d{}/{i}.jpg", i % 50).as_bytes(),
                    i64::from(i % 2 == 0)
                ])
                .unwrap();
            }
        }
        tx.commit().unwrap();
    }
    let started = Instant::now();
    let (w, _) = db::open(&dir, db::BUSY).unwrap();
    let took = started.elapsed();
    eprintln!("migration 4 -> 5, {N} assets: {took:?}");
    let c = w.conn();
    let v: u32 = c
        .query_row("PRAGMA user_version", [], |r| r.get(0))
        .unwrap();
    assert_eq!(v as usize, MIGRATIONS.len());
    let n = |q: &str| c.query_row(q, [], |r| r.get::<_, i64>(0)).unwrap();
    assert_eq!(
        n("SELECT count(*) FROM assets WHERE content_id = id"),
        N as i64
    );
    assert_eq!(
        n("SELECT count(*) FROM assets WHERE favorite = 1"),
        (N / 100) as i64
    );
    assert_eq!(n("SELECT count(*) FROM asset_paths"), N as i64);
    // Migration 6 (TAG-RULES) marks every image path `rekey = 1` to re-read EXIF facts.
    assert_eq!(
        n("SELECT count(*) FROM asset_paths WHERE rekey = 1"),
        N as i64
    );
    assert_eq!(
        n("SELECT count(*) FROM assets WHERE missing_since IS NOT NULL"),
        0
    );
    assert_eq!(n("SELECT count(*) FROM pragma_foreign_key_check"), 0);
    // (a debug build's SQLite is unoptimised: the budget is for the release build, CI's too)
    let budget = if cfg!(debug_assertions) { 10 } else { 1 };
    assert!(took.as_secs_f64() <= budget as f64, "{took:?} > {budget} s");
}

#[test]
fn ac_id_migration_rekey_paths_resolve_to_their_own_items_at_the_next_scan() {
    let mut rig = Rig::new("migrate-rekey");
    let (id, dir) = rig.root("lib");
    write(&dir.join("a.jpg"), &jpeg(8, 6, 1), 10);
    write(&dir.join("b.jpg"), &jpeg(8, 6, 2), 10);
    // a copy of b: one item, two paths
    std::fs::copy(dir.join("b.jpg"), dir.join("b2.jpg")).unwrap();
    rig.scan(id, &dir);
    let (xa, xb, xb2) = (sqlpath("a.jpg"), sqlpath("b.jpg"), sqlpath("b2.jpg"));
    let content_a: String = rig.sql(&format!("SELECT content_id FROM assets WHERE id = (SELECT asset_id FROM asset_paths WHERE rel_path = {xa})"));
    // the catalog as schema 4 left it: ids of the old quick id, every path marked `rekey`, favourites
    rig.exec(&format!(
        "PRAGMA foreign_keys = OFF;
         UPDATE assets SET id = '{}' WHERE id = (SELECT asset_id FROM asset_paths WHERE rel_path = {xa});
         UPDATE assets SET id = '{}' WHERE id = (SELECT asset_id FROM asset_paths WHERE rel_path = {xb});
         UPDATE asset_paths SET asset_id = (SELECT id FROM assets WHERE id = '{}') WHERE rel_path = {xa};
         UPDATE asset_paths SET asset_id = '{}' WHERE rel_path IN ({xb}, {xb2});
         UPDATE assets SET favorite = 1;
         UPDATE asset_paths SET rekey = 1;
         PRAGMA foreign_keys = ON;",
        hex(0xa), hex(0xb), hex(0xa), hex(0xb)
    ));
    rig.exec(
        "DROP TABLE IF EXISTS face_rejects;
         DROP TABLE IF EXISTS faces;
         DROP TABLE IF EXISTS people;
         DROP INDEX IF EXISTS assets_camera_taken;
         DROP INDEX IF EXISTS assets_burst;
         DROP INDEX IF EXISTS tags_tag;
         DROP TABLE IF EXISTS tags;
         DROP TABLE IF EXISTS ml_done;
         ALTER TABLE roots DROP COLUMN smart;
         ALTER TABLE assets DROP COLUMN is_selfie;
         ALTER TABLE assets DROP COLUMN taken_sub_ms;",
    );
    rig.exec(db::UNDO_MIGRATION_5);
    rig.exec("PRAGMA user_version = 4");
    let mut rig = rig.restart();
    assert_eq!(
        rig.sql::<String>(&format!(
            "SELECT content_id FROM assets WHERE id = '{}'",
            hex(0xa)
        )),
        hex(0xa)
    );
    let s = rig.scan(id, &dir);
    assert_eq!(s.read, 3, "each marked path is read once");
    assert_eq!(rig.items(), 2, "no new item, no fork of the copy");
    assert_eq!(rig.missing(), 0);
    assert_eq!(rig.item(id, "a.jpg"), Some(hex(0xa)));
    assert_eq!(rig.item(id, "b.jpg"), Some(hex(0xb)));
    assert_eq!(rig.item(id, "b2.jpg"), Some(hex(0xb)));
    assert!(rig.is_favorite(&hex(0xa)) && rig.is_favorite(&hex(0xb)));
    assert_eq!(
        rig.sql::<String>(&format!(
            "SELECT content_id FROM assets WHERE id = '{}'",
            hex(0xa)
        )),
        content_a
    );
    assert_eq!(
        rig.sql::<i64>("SELECT count(*) FROM asset_paths WHERE rekey = 1"),
        0
    );
}

/// A stored path as a SQL blob literal (the OS's own bytes: UTF-16 on Windows, so never typed by hand).
fn sqlpath(rel: &str) -> String {
    let hex: String = lucidra_library::pathbytes::to_bytes(std::path::Path::new(rel))
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    format!("x'{hex}'")
}
