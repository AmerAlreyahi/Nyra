// SPDX-License-Identifier: GPL-3.0-or-later
use super::*;
use crate::identity::missing::Swept;

fn temp(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("lucidra-db-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    d
}

pub(crate) fn facts(id: u8) -> Box<Facts> {
    Box::new(Facts {
        id: [id; 32],
        kind: Kind::Image,
        ext: "jpg".into(),
        size: 10,
        width: Some(4),
        height: Some(3),
        orientation: Some(1),
        duration_ms: None,
        taken_at: Some(100),
        taken_sub_ms: None,
        modified_at: 5,
        camera: None,
        lens: None,
        is_screenshot: false,
        is_selfie: false,
        title: None,
        artist: None,
        album: None,
        track_no: None,
        disc_no: None,
        year: None,
        genre: None,
        audio_codec: None,
    })
}

#[test]
fn ac_lib_2_new_catalog_is_migrated_wal_with_foreign_keys() {
    let dir = temp("new");
    let (w, opened) = open(&dir, BUSY).unwrap();
    assert_eq!(opened, Opened::Fine);
    let v: u32 = w
        .conn()
        .query_row("PRAGMA user_version", [], |r| r.get(0))
        .unwrap();
    assert_eq!(v as usize, MIGRATIONS.len());
    let mode: String = w
        .conn()
        .query_row("PRAGMA journal_mode", [], |r| r.get(0))
        .unwrap();
    assert_eq!(mode, "wal");
    let fk: i64 = w
        .conn()
        .query_row("PRAGMA foreign_keys", [], |r| r.get(0))
        .unwrap();
    assert_eq!(fk, 1);
    let device = w.device().to_string();
    drop(w);
    // reopening keeps the device id and runs no migration twice
    let (w, _) = open(&dir, BUSY).unwrap();
    assert_eq!(w.device(), device);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn ac_lib_2_every_mutation_is_logged() {
    let dir = temp("log");
    let (mut w, _) = open(&dir, BUSY).unwrap();
    let root = w.add_root(Path::new("/media/pics")).unwrap().unwrap();
    assert!(
        w.add_root(Path::new("/media/pics")).unwrap().is_none(),
        "no duplicate"
    );
    let rows = vec![
        Row::Put {
            root: root.id,
            rel: "a.jpg".into(),
            mtime: 1,
            facts: facts(1),
            key: None,
        },
        Row::Put {
            root: root.id,
            rel: "b/c.jpg".into(),
            mtime: 1,
            facts: facts(2),
            key: None,
        },
    ];
    w.apply(&rows).unwrap();
    fn count(w: &Writer, sql: &str) -> i64 {
        w.conn().query_row(sql, [], |r| r.get(0)).unwrap()
    }
    assert_eq!(count(&w, "SELECT count(*) FROM assets"), 2);
    assert_eq!(
        count(
            &w,
            "SELECT count(*) FROM change_log WHERE entity = 'asset' AND op = 'insert'"
        ),
        2
    );
    assert_eq!(
        count(
            &w,
            "SELECT count(*) FROM change_log WHERE entity = 'asset_path'"
        ),
        2
    );
    // the first scan saw both: nothing goes
    assert_eq!(
        w.sweep(root.id, &Default::default()).unwrap(),
        Swept::Gone(0)
    );
    // a second scan sees only a.jpg: b/c.jpg is swept (its path kept as gone) and its item is
    // missing, not deleted; both logged
    w.apply(&[Row::Seen {
        root: root.id,
        rel: "a.jpg".into(),
    }])
    .unwrap();
    assert_eq!(
        w.sweep(root.id, &Default::default()).unwrap(),
        Swept::Gone(1)
    );
    assert_eq!(count(&w, "SELECT count(*) FROM assets"), 2);
    assert_eq!(
        count(
            &w,
            "SELECT count(*) FROM assets WHERE missing_since IS NOT NULL"
        ),
        1
    );
    assert_eq!(
        count(&w, "SELECT count(*) FROM change_log WHERE op = 'delete'"),
        1
    );
    assert_eq!(
        count(&w, "SELECT count(*) FROM change_log WHERE op = 'missing'"),
        1
    );
    assert!(count(&w, "SELECT last_scan_at FROM roots") > 0);
    // removing the root removes its paths and marks what only it kept as missing, logged
    w.remove_root(root.id).unwrap();
    assert_eq!(count(&w, "SELECT count(*) FROM assets"), 2);
    assert_eq!(
        count(
            &w,
            "SELECT count(*) FROM assets WHERE missing_since IS NOT NULL"
        ),
        2
    );
    assert_eq!(count(&w, "SELECT count(*) FROM asset_paths"), 0);
    assert_eq!(
        count(
            &w,
            "SELECT count(*) FROM change_log WHERE entity = 'root' AND op = 'delete'"
        ),
        1
    );
    assert!(integrity_ok(w.conn()).unwrap());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn ac_lib_2_a_corrupt_catalog_is_moved_aside_and_remade() {
    let dir = temp("corrupt");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join(FILE),
        b"this is not a database, it is junk of some length",
    )
    .unwrap();
    let (w, opened) = open(&dir, BUSY).unwrap();
    let Opened::Replaced(aside) = opened else {
        panic!("not replaced")
    };
    assert!(aside.exists());
    assert!(w.roots().unwrap().is_empty());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn ac_lib_2_a_newer_schema_is_refused_not_touched() {
    let dir = temp("newer");
    std::fs::create_dir_all(&dir).unwrap();
    {
        let c = Connection::open(dir.join(FILE)).unwrap();
        c.pragma_update(None, "user_version", 99).unwrap();
    }
    assert!(matches!(open(&dir, BUSY), Err(Error::Newer(99))));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn review_root_ids_are_never_reused() {
    let dir = temp("reuse");
    let (mut w, _) = open(&dir, BUSY).unwrap();
    let a = w.add_root(Path::new("/media/a")).unwrap().unwrap();
    w.remove_root(a.id).unwrap();
    let b = w.add_root(Path::new("/media/b")).unwrap().unwrap();
    assert_ne!(a.id, b.id, "a removed root's id went to the next root");
    let ids: Vec<String> = w
        .conn()
        .prepare(
            "SELECT DISTINCT entity_id FROM change_log WHERE entity = 'root' AND op = 'insert'",
        )
        .unwrap()
        .query_map([], |r| r.get(0))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap();
    assert_eq!(ids.len(), 2, "the log saw one id for two roots");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn review_migration_2_keeps_paths_and_starts_past_every_logged_root() {
    let dir = temp("mig2");
    std::fs::create_dir_all(&dir).unwrap();
    {
        // a catalog the first slice made: roots 1 and 2 (2 removed, 3 added and removed:
        // only the log remembers them), a path under root 1
        let c = Connection::open(dir.join(FILE)).unwrap();
        c.execute_batch(MIGRATIONS[0]).unwrap();
        c.pragma_update(None, "user_version", 1).unwrap();
        c.execute_batch(
            "INSERT INTO roots(id, path, added_at, updated_at) VALUES(1, x'2f61', 0, 0);
             INSERT INTO assets(id, kind, size, updated_at) VALUES('aa', 'image', 1, 0);
             INSERT INTO asset_paths VALUES('aa', 1, x'61', 0, 1);
             INSERT INTO change_log(entity, entity_id, op, ts, device_id)
                 VALUES('root', '3', 'insert', 0, 'd'), ('root', '3', 'delete', 0, 'd');",
        )
        .unwrap();
    }
    let (mut w, _) = open(&dir, BUSY).unwrap();
    let n: i64 = w
        .conn()
        .query_row(
            "SELECT count(*) FROM asset_paths WHERE root_id = 1",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(n, 1, "the rebuild kept the paths (no cascade)");
    let next = w.add_root(Path::new("/media/new")).unwrap().unwrap();
    assert_eq!(next.id, 4, "past every root id the log has seen");
    assert!(integrity_ok(w.conn()).unwrap());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn review_a_locked_catalog_is_an_error_not_moved_aside() {
    let dir = temp("locked");
    drop(open(&dir, BUSY).unwrap());
    let other = Connection::open(dir.join(FILE)).unwrap();
    other
        .execute_batch(
            "PRAGMA locking_mode = EXCLUSIVE; BEGIN EXCLUSIVE; \
             INSERT INTO meta(key, value) VALUES('x', 'y');",
        )
        .unwrap();
    let got = open(&dir, Duration::from_millis(200));
    assert!(
        matches!(&got, Err(e) if !e.is_damage()),
        "a lock is not damage: {:?}",
        got.as_ref().map(|r| &r.1)
    );
    let moved = std::fs::read_dir(&dir)
        .unwrap()
        .flatten()
        .any(|e| e.file_name().to_string_lossy().contains("corrupt"));
    assert!(!moved, "the locked catalog was moved aside");
    other.execute_batch("ROLLBACK").unwrap();
    drop(other);
    assert_eq!(open(&dir, BUSY).unwrap().1, Opened::Fine);
    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(unix)] // (renames a file another connection has open)
#[test]
fn review_a_damaged_catalog_moves_with_its_log() {
    let dir = temp("withlog");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(FILE);
    {
        let c = Connection::open(&path).unwrap();
        c.execute_batch(
            "PRAGMA journal_mode = WAL; CREATE TABLE t(x); CREATE TABLE u(x);
             WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < 2000)
             INSERT INTO t SELECT printf('%0100d', i) FROM n;",
        )
        .unwrap();
    }
    // a committed transaction only in the log: another connection keeps it open (no
    // checkpoint when ours closes)
    let other = Connection::open(&path).unwrap();
    other
        .execute_batch("PRAGMA wal_autocheckpoint = 0; INSERT INTO u VALUES('kept');")
        .unwrap();
    // a page of `t` in the main file is damaged
    {
        use std::io::{Seek, SeekFrom, Write};
        let mut f = std::fs::OpenOptions::new().write(true).open(&path).unwrap();
        f.seek(SeekFrom::Start(4096 * 4)).unwrap();
        f.write_all(&[0xA5; 4096]).unwrap();
    }
    let (_w, opened) = open(&dir, BUSY).unwrap();
    let Opened::Replaced(aside) = opened else {
        panic!("not replaced")
    };
    let copy = Connection::open_with_flags(&aside, OpenFlags::SQLITE_OPEN_READ_ONLY).unwrap();
    let kept: String = copy
        .query_row("SELECT x FROM u", [], |r| r.get(0))
        .expect("the moved copy lost the transaction in its log");
    assert_eq!(kept, "kept");
    drop(other);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn review_a_second_writer_on_the_same_catalog_is_refused() {
    let dir = temp("twice");
    let first = open(&dir, BUSY).unwrap();
    assert!(matches!(
        open(&dir, Duration::from_millis(100)),
        Err(Error::InUse)
    ));
    drop(first);
    assert!(open(&dir, BUSY).is_ok(), "free again once the first closes");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn js_escapes() {
    assert_eq!(js("a\"b\\c\n"), "\"a\\\"b\\\\c\\u000a\"");
}

/// AC-TAG-14 (tag edit after the first write): `mark_tags_changed` makes the item's written
/// sidecar stale so the next pass rewrites it; another item's stays.
#[test]
fn ac_tag_14_a_tag_change_marks_the_items_sidecar_for_rewrite() {
    let dir = temp("tagstale");
    let (mut w, _) = open(&dir, Duration::from_millis(100)).unwrap();
    let c = w.conn();
    c.execute_batch("PRAGMA foreign_keys = OFF").unwrap();
    for (asset, rel) in [("a", b"a.jpg"), ("b", b"b.jpg")] {
        c.execute(
            "INSERT INTO asset_paths(asset_id, root_id, rel_path, mtime, size) VALUES(?1, 1, ?2, 0, 0)",
            params![asset, rel.as_slice()],
        )
        .unwrap();
        c.execute(
            "INSERT INTO sidecars(root_id, rel_path, name, size, mtime, written_hash) VALUES(1, ?1, 0, 100, 200, x'00')",
            params![rel.as_slice()],
        )
        .unwrap();
    }
    w.mark_tags_changed(&["a".to_string()]).unwrap();
    let stat = |rel: &[u8]| -> (i64, i64) {
        w.conn()
            .query_row(
                "SELECT size, mtime FROM sidecars WHERE rel_path = ?1",
                params![rel],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap()
    };
    assert_eq!(stat(b"a.jpg"), (-1, -1));
    assert_eq!(stat(b"b.jpg"), (100, 200));
    let hash: Vec<u8> = w
        .conn()
        .query_row(
            "SELECT written_hash FROM sidecars WHERE rel_path = x'612e6a7067'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(hash, vec![0], "written_hash is kept");
}

/// AC-TAG-14 on the release candidate: the tag store itself marks the sidecar stale when an item's
/// tags change (model results via `replace_tags`, a fork's copy via `copy_user_tags`), so no writer
/// can forget to call `mark_tags_changed`.
#[test]
fn ac_tag_14_the_tag_store_marks_the_sidecar_when_tags_change() {
    let dir = temp("tagstore-stale");
    let (w, _) = open(&dir, Duration::from_millis(100)).unwrap();
    let c = w.conn();
    c.execute_batch("PRAGMA foreign_keys = OFF").unwrap();
    for (asset, rel) in [("a", b"a.jpg"), ("b", b"b.jpg")] {
        c.execute(
            "INSERT INTO asset_paths(asset_id, root_id, rel_path, mtime, size) VALUES(?1, 1, ?2, 0, 0)",
            params![asset, rel.as_slice()],
        )
        .unwrap();
        c.execute(
            "INSERT INTO sidecars(root_id, rel_path, name, size, mtime, written_hash) VALUES(1, ?1, 0, 100, 200, x'00')",
            params![rel.as_slice()],
        )
        .unwrap();
    }
    c.execute(
        "INSERT INTO tags(asset_id, tag, source, rejected) VALUES('a', 'kw:sea', 3, 0)",
        [],
    )
    .unwrap();
    crate::tagging::store::copy_user_tags(c, "a", "b").unwrap();
    let size = |rel: &[u8]| -> i64 {
        c.query_row(
            "SELECT size FROM sidecars WHERE rel_path = ?1",
            params![rel],
            |r| r.get(0),
        )
        .unwrap()
    };
    assert_eq!(size(b"b.jpg"), -1, "the item that got tags is rewritten");
    assert_eq!(
        size(b"a.jpg"),
        100,
        "the source item's sidecar is untouched"
    );
}
