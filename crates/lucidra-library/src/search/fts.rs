// SPDX-License-Identifier: GPL-3.0-or-later
//! The FTS5 index of the assets (PLAN.md §6.2 `search_fts`, AC-SR-5), kept in step with them in the
//! same transactions: the indexer writes a row with each asset (`apply`), a trigger deletes it
//! with the asset, and migration 4 plus [`backfill`] build it for a catalog that has assets
//! already.
//!
//! The index row's `rowid` is the asset's own `rowid`, so a match joins to its asset by key.
// ponytail: that holds while nothing renumbers `assets` (a `VACUUM` would: none runs). If one
// ever does, set `meta.fts_built` to 0 after it and the next open rebuilds the index.
use std::path::Path;

use rusqlite::{Connection, params};

use crate::pathbytes;

/// Migration 4: the table (words match by prefix, case and accents ignored), its delete trigger,
/// and the flag [`backfill`] clears once the index holds the catalog's assets.
pub const MIGRATION: &str = r#"
    CREATE VIRTUAL TABLE search_fts USING fts5(
        asset_id UNINDEXED, filename, path, tags, title, artist, album, camera,
        tokenize = 'unicode61 remove_diacritics 2', prefix = '2 3');
    CREATE TRIGGER search_fts_delete AFTER DELETE ON assets
        BEGIN DELETE FROM search_fts WHERE rowid = old.rowid; END;
    INSERT INTO meta(key, value) VALUES('fts_built', '0');
"#;

/// Removes an asset's row (before [`PUT`] writes it again).
pub const DROP: &str =
    "DELETE FROM search_fts WHERE rowid = (SELECT rowid FROM assets WHERE id = ?1)";

/// Writes an asset's row: `?1` its id, `?2` file name, `?3` folder, `?4` title, `?5` artist,
/// `?6` album, `?7` camera.
pub const PUT: &str = "INSERT INTO search_fts(rowid, asset_id, filename, path, tags, title, artist, album, camera) \
    SELECT rowid, id, ?2, ?3, '', ?4, ?5, ?6, ?7 FROM assets WHERE id = ?1";

/// The words a path gives the index: its file name and its folders (below the library folder).
pub fn names(rel: &Path) -> (String, String) {
    let name = rel
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let dir = rel
        .parent()
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_default();
    (name, dir)
}

/// Builds the index from the catalog once (migration 4 left `fts_built` at 0): one row per asset,
/// from its first path. Idempotent; a failure leaves the flag, so the next open tries again.
pub fn backfill(conn: &Connection) -> rusqlite::Result<()> {
    let built: Option<String> = conn
        .query_row("SELECT value FROM meta WHERE key = 'fts_built'", [], |r| {
            r.get(0)
        })
        .ok();
    if built.as_deref() != Some("0") {
        return Ok(());
    }
    let tx = conn.unchecked_transaction()?;
    tx.execute("DELETE FROM search_fts", [])?;
    {
        let mut all = tx.prepare(
            "SELECT a.rowid, a.id, a.title, a.artist, a.album, a.camera_model, \
             (SELECT p.rel_path FROM asset_paths p WHERE p.asset_id = a.id \
              ORDER BY p.root_id, p.rel_path LIMIT 1) FROM assets a",
        )?;
        let mut put = tx.prepare(
            "INSERT INTO search_fts(rowid, asset_id, filename, path, tags, title, artist, album, camera) \
             VALUES(?1, ?2, ?3, ?4, '', ?5, ?6, ?7, ?8)",
        )?;
        let mut rows = all.query([])?;
        while let Some(r) = rows.next()? {
            let rel = r
                .get::<_, Option<Vec<u8>>>(6)?
                .map(|b| pathbytes::from_bytes(&b))
                .unwrap_or_default();
            let (name, dir) = names(&rel);
            put.execute(params![
                r.get::<_, i64>(0)?,
                r.get::<_, String>(1)?,
                name,
                dir,
                r.get::<_, Option<String>>(2)?,
                r.get::<_, Option<String>>(3)?,
                r.get::<_, Option<String>>(4)?,
                r.get::<_, Option<String>>(5)?,
            ])?;
        }
    }
    tx.execute("UPDATE meta SET value = '1' WHERE key = 'fts_built'", [])?;
    tx.commit()
}
