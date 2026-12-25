// SPDX-License-Identifier: GPL-3.0-or-later
//! The catalog's migrations are one ordered sequence (v0.1.0 integration): 5 identity (#72),
//! 6 tags (#82), 7 sidecars (#84), 8 people (#85), 9 Trash (#86), 10 the stored sort date (search perf), 11 the rejected tags' index, 13 playlists,
//! 14 films. A catalog as `main` has it
//! (schema 4) opens to the newest with every table, keeps its rows, and opening it again changes
//! nothing.
use lucidra_library::db::{self, MIGRATIONS};
use rusqlite::{Connection, params};

#[test]
fn ac_mig_a_catalog_from_main_s_schema_opens_to_the_newest_in_order() {
    assert_eq!(MIGRATIONS.len(), 14, "ten migrations since schema 4");
    let dir = std::env::temp_dir().join(format!("lucidra-mig-seq-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    {
        let conn = Connection::open(dir.join(db::FILE)).unwrap();
        conn.pragma_update(None, "journal_mode", "WAL").unwrap();
        for sql in &MIGRATIONS[..4] {
            conn.execute_batch(sql).unwrap();
        }
        conn.pragma_update(None, "user_version", 4).unwrap();
        conn.execute(
            "INSERT INTO roots(path, added_at, updated_at) VALUES(x'2f70', 0, 0)",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO assets(id, kind, size, favorite, updated_at) VALUES('aa', 'image', 10, 1, 0)",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO asset_paths(asset_id, root_id, rel_path, mtime, size) VALUES('aa', 1, x'61', 5, 10)",
            [],
        )
        .unwrap();
    }
    for pass in 0..2 {
        let (w, _) = db::open(&dir, db::BUSY).unwrap();
        let c = w.conn();
        let v: u32 = c
            .query_row("PRAGMA user_version", [], |r| r.get(0))
            .unwrap();
        assert_eq!(v as usize, MIGRATIONS.len(), "pass {pass}");
        for t in [
            "gone_paths",
            "tags",
            "ml_done",
            "sidecars",
            "people",
            "faces",
            "face_rejects",
            "trash",
            "playlists",
            "film_words",
            "film_folders",
            "film_notes",
        ] {
            let n: i64 = c
                .query_row(
                    "SELECT count(*) FROM sqlite_master WHERE type = 'table' AND name = ?1",
                    params![t],
                    |r| r.get(0),
                )
                .unwrap();
            assert_eq!(n, 1, "table {t} (pass {pass})");
        }
        // (the favourite and its path survived every step; schema 6 marked the image for a re-read)
        let fav: i64 = c
            .query_row("SELECT favorite FROM assets WHERE id = 'aa'", [], |r| {
                r.get(0)
            })
            .unwrap();
        assert_eq!(fav, 1);
        // (schema 10 dated the old row from its path: no taken_at, path mtime 5 ms -> 0 s)
        let d: Option<i64> = c
            .query_row("SELECT sort_date FROM assets WHERE id = 'aa'", [], |r| {
                r.get(0)
            })
            .unwrap();
        assert_eq!(d, Some(0));
        let rekey: i64 = c
            .query_row("SELECT rekey FROM asset_paths", [], |r| r.get(0))
            .unwrap();
        assert_eq!(rekey, 1);
    }
    let _ = std::fs::remove_dir_all(&dir);
}
