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

use rusqlite::{Connection, OptionalExtension, params};

use crate::categories;
use crate::kind::Kind;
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

/// Builds the FTS `tags` column text for asset `id`: EN and AR names of every category it is in
/// (rule and non-rejected model/user tags) plus any imported XMP keywords (`kw:<word>`).
pub fn tags_for(
    conn: &Connection,
    id: &str,
    kind: Kind,
    size: Option<(u32, u32)>,
    is_screenshot: bool,
    is_selfie: bool,
    is_burst: bool,
) -> rusqlite::Result<String> {
    let rules = categories::rule_categories_for(kind, size, is_screenshot, is_selfie, is_burst);
    let mut st = conn.prepare_cached("SELECT tag, rejected FROM tags WHERE asset_id = ?1")?;
    let mut rows = st.query(params![id])?;
    let mut rejected = std::collections::HashSet::new();
    let mut active_tags = Vec::new();
    while let Some(r) = rows.next()? {
        let tag = r.get_ref(0)?.as_str()?.to_string();
        if r.get::<_, i64>(1)? != 0 {
            rejected.insert(tag);
        } else {
            active_tags.push(tag);
        }
    }
    let mut out = String::new();
    let mut push = |s: &str| {
        if !s.is_empty() {
            if !out.is_empty() {
                out.push(' ');
            }
            out.push_str(s);
        }
    };
    for c in &rules {
        if !rejected.contains(c.id) {
            push(c.en);
            push(c.ar);
        }
    }
    for tag in &active_tags {
        if let Some(kw) = tag.strip_prefix("kw:") {
            push(kw);
        } else if let Some(c) = categories::by_id(tag)
            && !rejected.contains(c.id)
            && !rules.iter().any(|rc| rc.id == c.id)
        {
            push(c.en);
            push(c.ar);
        }
    }
    let mut pst = conn.prepare_cached(
        "SELECT DISTINCT p.name FROM faces f JOIN people p ON p.id = f.person_id \
         WHERE f.asset_id = ?1 AND p.hidden = 0 AND p.name IS NOT NULL",
    )?;
    let mut prows = pst.query(params![id])?;
    while let Some(r) = prows.next()? {
        push(r.get_ref(0)?.as_str()?);
    }
    Ok(out)
}

/// Writes the asset's row again from the asset and every path it has now (a file kept in two
/// folders is found by both names; a copy that is gone is no longer found by its name). An asset
/// with no path has no row. `conn` is the writer's open transaction.
pub fn reindex(conn: &Connection, id: &str) -> rusqlite::Result<()> {
    conn.prepare_cached(
        "DELETE FROM search_fts WHERE rowid = (SELECT rowid FROM assets WHERE id = ?1)",
    )?
    .execute(params![id])?;
    let (mut names_, mut dirs) = (Vec::new(), Vec::new());
    let mut paths = conn.prepare_cached(
        "SELECT rel_path FROM asset_paths WHERE asset_id = ?1 ORDER BY root_id, rel_path",
    )?;
    let mut rows = paths.query(params![id])?;
    while let Some(r) = rows.next()? {
        let (name, dir) = names(&pathbytes::from_bytes(&r.get::<_, Vec<u8>>(0)?));
        names_.push(name);
        dirs.push(dir);
    }
    if names_.is_empty() {
        return Ok(());
    }
    let Some((rowid, kind_s, w, h, is_ss, is_sf, is_burst, title, artist, album, camera)) = conn
        .prepare_cached(
            "SELECT rowid, kind, width, height, coalesce(is_screenshot, 0), \
             coalesce(is_selfie, 0), burst_id IS NOT NULL, title, artist, album, camera_model \
             FROM assets WHERE id = ?1",
        )?
        .query_row(params![id], |r| {
            Ok((
                r.get::<_, i64>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, Option<u32>>(2)?,
                r.get::<_, Option<u32>>(3)?,
                r.get::<_, i64>(4)? != 0,
                r.get::<_, i64>(5)? != 0,
                r.get::<_, i64>(6)? != 0,
                r.get::<_, Option<String>>(7)?,
                r.get::<_, Option<String>>(8)?,
                r.get::<_, Option<String>>(9)?,
                r.get::<_, Option<String>>(10)?,
            ))
        })
        .optional()?
    else {
        return Ok(());
    };
    let kind = Kind::of_str(&kind_s).unwrap_or(Kind::Image);
    let tags = tags_for(conn, id, kind, w.zip(h), is_ss, is_sf, is_burst)?;
    conn.prepare_cached(
        "INSERT INTO search_fts(rowid, asset_id, filename, path, tags, title, artist, album, camera) \
         VALUES(?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
    )?
    .execute(params![
        rowid,
        id,
        names_.join(" "),
        dirs.join(" "),
        tags,
        title,
        artist,
        album,
        camera,
    ])?;
    Ok(())
}

/// [`reindex`] for each of `ids`.
pub fn reindex_all(conn: &Connection, ids: &[String]) -> rusqlite::Result<()> {
    ids.iter().try_for_each(|id| reindex(conn, id))
}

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

/// The index holds the catalog's assets (migration 4's flag is cleared by [`backfill`]).
pub fn ready(conn: &Connection) -> bool {
    conn.query_row("SELECT value FROM meta WHERE key = 'fts_built'", [], |r| {
        r.get::<_, String>(0)
    })
    .is_ok_and(|v| v == "1")
}

/// Builds the index from the catalog once (migration 4 left `fts_built` at 0): one row per asset,
/// from all its paths. Idempotent; a failure leaves the flag, so the next open tries again.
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
    let ids = tx
        .prepare("SELECT id FROM assets")?
        .query_map([], |r| r.get::<_, String>(0))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    reindex_all(&tx, &ids)?;
    tx.execute("UPDATE meta SET value = '1' WHERE key = 'fts_built'", [])?;
    tx.commit()
}
