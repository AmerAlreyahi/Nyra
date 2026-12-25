// SPDX-License-Identifier: GPL-3.0-or-later
//! Who is this file? (ADR 0024, docs/specs/stable-identity.md.) An item's id is permanent: it never
//! changes and is the key of everything the user owns (favourites now; albums, tags, faces later).
//! The content id (the quick id of the bytes as they are now) sits beside it. [`put`] and
//! [`rejoin`] are the one place where a scanned path is matched to an item, and the only place that
//! inserts into `assets` (a source guard fails the gate otherwise); `missing.rs` is the only place
//! that deletes from it. Everything runs in the writer's transaction (ENG-10).
//!
//! Matching, for a path that is new or changed (never for an unchanged one), first hit wins:
//! 1. **path**: the same root and name, live or gone: the same item (an edit, a replace, an Undo);
//! 2. **file key** (`filekey`): the OS's id of the file: a rename or move on one drive;
//! 3. **content**: an item with these bytes: a copy of a live item, or a move back of a missing one;
//! 4. otherwise a new item.
use std::path::Path;

use rusqlite::{Connection, OptionalExtension, params};

use crate::db::{Facts, js, log_change};
use crate::ident;
use crate::pathbytes;
use crate::search;

pub mod filekey;
pub mod missing;

/// Tables with a column referencing `assets(id)` whose rows a fork copies to the new item. A table
/// that references `assets(id)` and is in neither list fails the schema guard (`guard_tests`).
pub const FORK_COPIED_TABLES: &[&str] = &["tags", "film_words"];
/// Tables that reference `assets(id)` and are per path, not per item: a fork leaves them be.
/// `ml_done` and `faces` are derived from the bytes (rules and models write them when the fork's
/// path is scanned), so a fork makes its own.
// ponytail: tags a user makes by hand (none yet) join `FORK_COPIED_TABLES` when they exist.
pub const FORK_NOT_COPIED_TABLES: &[&str] =
    &["asset_paths", "gone_paths", "ml_done", "faces", "trash"];

/// Migration 5 (ADR 0024): the content id beside the item id, missing items, the OS file key, the
/// root's volume, and the paths that went away. `asset_paths` is rebuilt so that it too deletes
/// with its asset (SQLite cannot alter a foreign key).
pub const MIGRATION: &str = r#"
    ALTER TABLE assets ADD COLUMN content_id TEXT;
    UPDATE assets SET content_id = id;
    CREATE INDEX assets_content ON assets(content_id);
    ALTER TABLE assets ADD COLUMN missing_since INT;
    CREATE INDEX assets_missing ON assets(missing_since) WHERE missing_since IS NOT NULL;
    ALTER TABLE roots ADD COLUMN volume BLOB;
    CREATE TABLE asset_paths_v5(
        asset_id TEXT NOT NULL REFERENCES assets(id) ON DELETE CASCADE,
        root_id INT NOT NULL REFERENCES roots(id) ON DELETE CASCADE,
        rel_path BLOB NOT NULL,
        mtime INT NOT NULL,
        size INT NOT NULL,
        rekey INT NOT NULL DEFAULT 0,
        file_key BLOB,
        PRIMARY KEY(root_id, rel_path)) WITHOUT ROWID;
    INSERT INTO asset_paths_v5(asset_id, root_id, rel_path, mtime, size, rekey)
        SELECT asset_id, root_id, rel_path, mtime, size, rekey FROM asset_paths;
    DROP TABLE asset_paths;
    ALTER TABLE asset_paths_v5 RENAME TO asset_paths;
    CREATE INDEX asset_paths_asset ON asset_paths(asset_id);
    CREATE INDEX asset_paths_file ON asset_paths(file_key) WHERE file_key IS NOT NULL;
    CREATE TABLE gone_paths(
        root_id INT NOT NULL,
        rel_path BLOB NOT NULL,
        asset_id TEXT NOT NULL REFERENCES assets(id) ON DELETE CASCADE,
        mtime INT NOT NULL,
        size INT NOT NULL,
        file_key BLOB,
        gone_at INT NOT NULL,
        PRIMARY KEY(root_id, rel_path)) WITHOUT ROWID;
    CREATE INDEX gone_paths_asset ON gone_paths(asset_id);
    CREATE INDEX gone_paths_file ON gone_paths(file_key) WHERE file_key IS NOT NULL;
"#;

/// What every function here needs of the writer's open transaction.
pub(crate) struct Cx<'a> {
    pub conn: &'a Connection,
    pub device: &'a str,
    pub now: i64,
    /// `gone_paths` has rows (so its lookups are worth making; checked once per batch).
    pub gone: bool,
}

impl Cx<'_> {
    fn log(&self, entity: &str, id: &str, op: &str, payload: Option<&str>) -> rusqlite::Result<()> {
        log_change(self.conn, self.device, entity, id, op, payload)
    }
}

/// A scanned path that is new or changed, with its facts.
pub(crate) struct NewPath<'a> {
    pub root: i64,
    pub rel: &'a Path,
    pub mtime: i64,
    pub facts: &'a Facts,
    pub key: Option<&'a [u8]>,
}

/// The item an earlier row of the catalog says this path belongs to.
struct Prior {
    item: String,
    /// Found by the same root and name (not by the file key).
    by_path: bool,
    /// The row is a live path marked `rekey` by migration 3 (its content id is being made again).
    rekey: bool,
    /// The gone row it was found by (dropped when the path is live again).
    gone_row: Option<(i64, Vec<u8>)>,
}

/// Whether `gone_paths` has any row.
pub(crate) fn has_gone(conn: &Connection) -> rusqlite::Result<bool> {
    conn.query_row("SELECT EXISTS(SELECT 1 FROM gone_paths)", [], |r| r.get(0))
}

fn prior(cx: &Cx, root: i64, rel: &[u8], key: Option<&[u8]>) -> rusqlite::Result<Option<Prior>> {
    let c = cx.conn;
    let live = c
        .prepare_cached(
            "SELECT asset_id, rekey FROM asset_paths WHERE root_id = ?1 AND rel_path = ?2",
        )?
        .query_row(params![root, rel], |r| {
            Ok((r.get(0)?, r.get::<_, i64>(1)? != 0))
        })
        .optional()?;
    if let Some((item, rekey)) = live {
        return Ok(Some(Prior {
            item,
            by_path: true,
            rekey,
            gone_row: None,
        }));
    }
    if cx.gone {
        let gone = c
            // (not an item in Nyra's Trash: a new photo saved under its name is another photo; the
            // item comes back by its file key or its bytes, as an Undo or a restore does)
            .prepare_cached(&format!(
                "SELECT asset_id FROM gone_paths WHERE root_id = ?1 AND rel_path = ?2 \
                 AND asset_id NOT IN ({})",
                missing::KEPT_BY_TRASH
            ))?
            .query_row(params![root, rel], |r| r.get(0))
            .optional()?;
        if let Some(item) = gone {
            return Ok(Some(Prior {
                item,
                by_path: true,
                rekey: false,
                gone_row: Some((root, rel.to_vec())),
            }));
        }
    }
    let Some(key) = key else { return Ok(None) };
    let live = c
        .prepare_cached("SELECT asset_id FROM asset_paths WHERE file_key = ?1 LIMIT 1")?
        .query_row(params![key], |r| r.get(0))
        .optional()?;
    if let Some(item) = live {
        return Ok(Some(Prior {
            item,
            by_path: false,
            rekey: false,
            gone_row: None,
        }));
    }
    if !cx.gone {
        return Ok(None);
    }
    c.prepare_cached(
        "SELECT asset_id, root_id, rel_path FROM gone_paths WHERE file_key = ?1 LIMIT 1",
    )?
    .query_row(params![key], |r| {
        Ok(Prior {
            item: r.get(0)?,
            by_path: false,
            rekey: false,
            gone_row: Some((r.get(1)?, r.get(2)?)),
        })
    })
    .optional()
}

/// Whether the file at this known path is another file than the catalog's row says (the OS keys
/// of both are known and differ), so its changed content may be a *different photo* put where the
/// old one was moved from, not an edit (an editor's save-through-a-temp-file looks the same).
fn key_changed(cx: &Cx, root: i64, rel: &[u8], key: Option<&[u8]>) -> rusqlite::Result<bool> {
    let Some(key) = key else { return Ok(false) };
    let old: Option<Option<Vec<u8>>> = cx
        .conn
        .prepare_cached("SELECT file_key FROM asset_paths WHERE root_id = ?1 AND rel_path = ?2")?
        .query_row(params![root, rel], |r| r.get(0))
        .optional()?;
    Ok(matches!(old, Some(Some(o)) if o != key))
}

/// Whether the file this path's row knew (its OS key) is another live path of the item now, and
/// the file here is another one (its key differs): the old file was moved, whatever order the scan
/// reached the two paths in, so this is another photo, not an edited copy (AC-ID-4).
fn moved_elsewhere(
    cx: &Cx,
    item: &str,
    root: i64,
    rel: &[u8],
    key: Option<&[u8]>,
) -> rusqlite::Result<bool> {
    let Some(key) = key else { return Ok(false) };
    cx.conn
        .prepare_cached(
            "SELECT EXISTS(SELECT 1 FROM asset_paths me, asset_paths o \
             WHERE me.root_id = ?1 AND me.rel_path = ?2 AND me.file_key != ?3 \
             AND o.asset_id = ?4 AND o.file_key = me.file_key \
             AND NOT (o.root_id = me.root_id AND o.rel_path = me.rel_path))",
        )?
        .query_row(params![root, rel, key, item], |r| r.get(0))
}

/// A new or changed path was scanned: gives it its item, and makes the item's facts as the file's.
/// `settled`: the scan has seen every path (the sweep is running). Until then a changed file whose
/// OS key changed too and whose item has no other path is left alone (`false` is returned and
/// nothing is written): the item's old file may be turned up at another path later in the scan
/// (moved, with another photo put in its place), and then the new file is an item of its own; if
/// it never turns up, it was an edit and the item is refreshed (AC-ID-1, bug 1).
pub(crate) fn put(cx: &Cx, f: &NewPath<'_>, settled: bool) -> rusqlite::Result<bool> {
    let rel = pathbytes::to_bytes(f.rel);
    let content = ident::hex(&f.facts.id);
    let mut forked_from = None;
    let item = match prior(cx, f.root, &rel, f.key)? {
        Some(p) => {
            let now_content: Option<String> = cx
                .conn
                .prepare_cached("SELECT content_id FROM assets WHERE id = ?1")?
                .query_row(params![p.item], |r| r.get(0))?;
            let same = now_content.as_deref() == Some(content.as_str());
            let item = if same {
                // (the same bytes, a path scanned again: its facts are read again, an edit of
                // the metadata or a newer reader (schema 6 marks every image) shows at once)
                set_facts(cx, &p.item, &content, f.facts)?;
                p.item.clone()
            } else if p.by_path && !p.rekey && other_live_path(cx, &p.item, f.root, &rel)? {
                forked_from = Some(p.item.clone());
                if settled || moved_elsewhere(cx, &p.item, f.root, &rel, f.key)? {
                    // the old file is elsewhere now: this is another photo, with none of its data
                    insert_new(cx, &content, f.facts)?
                } else {
                    // one copy of several was edited: it becomes an item of its own (rule 5)
                    fork(cx, &p.item, &content, f.facts)?
                }
            } else if !settled && p.by_path && !p.rekey && key_changed(cx, f.root, &rel, f.key)? {
                return Ok(false);
            } else {
                refresh(cx, &p.item, &content, f.facts)?;
                p.item.clone()
            };
            if let Some((r, rel)) = &p.gone_row {
                cx.conn
                    .prepare_cached("DELETE FROM gone_paths WHERE root_id = ?1 AND rel_path = ?2")?
                    .execute(params![r, rel])?;
            }
            item
        }
        None => match by_content(cx.conn, &content)? {
            Some(item) => item,
            None => insert_new(cx, &content, f.facts)?,
        },
    };
    revive(cx, &item)?;
    attach(
        cx,
        &item,
        f.root,
        f.rel,
        &rel,
        f.mtime,
        f.facts.size as i64,
        f.key,
    )?;
    search::fts::reindex(cx.conn, &item)?;
    if let Some(old) = forked_from {
        search::fts::reindex(cx.conn, &old)?;
    }
    Ok(true)
}

/// A new path whose sidecar names `item` (AC-TAG-16 rule 3b): when `item` is missing (it has no
/// live path), the path becomes its file again, with its facts as the file's. `false`: no such
/// missing item, nothing was written (the caller puts the path as any new one).
pub(crate) fn claim(cx: &Cx, f: &NewPath<'_>, item: &str) -> rusqlite::Result<bool> {
    let free: bool = cx
        .conn
        .prepare_cached(
            "SELECT EXISTS(SELECT 1 FROM assets WHERE id = ?1 \
             AND NOT EXISTS (SELECT 1 FROM asset_paths WHERE asset_id = ?1))",
        )?
        .query_row(params![item], |r| r.get(0))?;
    if !free {
        return Ok(false);
    }
    let rel = pathbytes::to_bytes(f.rel);
    set_facts(cx, item, &ident::hex(&f.facts.id), f.facts)?;
    revive(cx, item)?;
    attach(
        cx,
        item,
        f.root,
        f.rel,
        &rel,
        f.mtime,
        f.facts.size as i64,
        f.key,
    )?;
    search::fts::reindex(cx.conn, item)?;
    Ok(true)
}

/// A new or changed path whose file is, by size and time, the one the catalog knew under another
/// name or place (or that came back): it joins its item and nothing is read. `false`: the catalog
/// no longer knows it (it was purged since the scan looked): the row is dropped, the next scan
/// reads the file.
pub(crate) fn rejoin(
    cx: &Cx,
    root: i64,
    rel: &Path,
    mtime: i64,
    size: i64,
    key: Option<&[u8]>,
) -> rusqlite::Result<bool> {
    let bytes = pathbytes::to_bytes(rel);
    let Some(p) = prior(cx, root, &bytes, key)? else {
        return Ok(false);
    };
    if let Some((r, rel)) = &p.gone_row {
        cx.conn
            .prepare_cached("DELETE FROM gone_paths WHERE root_id = ?1 AND rel_path = ?2")?
            .execute(params![r, rel])?;
    }
    revive(cx, &p.item)?;
    attach(cx, &p.item, root, rel, &bytes, mtime, size, key)?;
    search::fts::reindex(cx.conn, &p.item)?;
    Ok(true)
}

fn other_live_path(cx: &Cx, item: &str, root: i64, rel: &[u8]) -> rusqlite::Result<bool> {
    cx.conn
        .prepare_cached(
            "SELECT EXISTS(SELECT 1 FROM asset_paths WHERE asset_id = ?1 \
             AND NOT (root_id = ?2 AND rel_path = ?3))",
        )?
        .query_row(params![item, root, rel], |r| r.get(0))
}

/// The item with these bytes: a missing one first, then the oldest.
fn by_content(conn: &Connection, content: &str) -> rusqlite::Result<Option<String>> {
    conn.prepare_cached(
        "SELECT id FROM assets WHERE content_id = ?1 ORDER BY missing_since IS NULL, rowid LIMIT 1",
    )?
    .query_row(params![content], |r| r.get(0))
    .optional()
}

/// The path row of `item`, written (or rewritten) as scanned, and its gone row dropped.
#[allow(clippy::too_many_arguments)] // (a path row's columns)
fn attach(
    cx: &Cx,
    item: &str,
    root: i64,
    rel: &Path,
    bytes: &[u8],
    mtime: i64,
    size: i64,
    key: Option<&[u8]>,
) -> rusqlite::Result<()> {
    cx.conn
        .prepare_cached(
            "INSERT INTO asset_paths(asset_id, root_id, rel_path, mtime, size, file_key) \
             VALUES(?1, ?2, ?3, ?4, ?5, ?6) \
             ON CONFLICT(root_id, rel_path) DO UPDATE SET asset_id = excluded.asset_id, \
             mtime = excluded.mtime, size = excluded.size, file_key = excluded.file_key, rekey = 0",
        )?
        .execute(params![item, root, bytes, mtime, size, key])?;
    if cx.gone {
        cx.conn
            .prepare_cached("DELETE FROM gone_paths WHERE root_id = ?1 AND rel_path = ?2")?
            .execute(params![root, bytes])?;
    }
    let payload = format!(
        "{{\"root\":{root},\"path\":{}}}",
        js(&rel.to_string_lossy())
    );
    cx.log("asset_path", item, "upsert", Some(&payload))
}

/// Takes `item` off the missing list (its file is back).
fn revive(cx: &Cx, item: &str) -> rusqlite::Result<()> {
    let n = cx
        .conn
        .prepare_cached(
            "UPDATE assets SET missing_since = NULL WHERE id = ?1 AND missing_since IS NOT NULL",
        )?
        .execute(params![item])?;
    if n > 0 {
        cx.log("asset", item, "revive", None)?;
    }
    Ok(())
}

/// The parameters of a facts row after `id` and `content_id` (the same order in [`insert`] and [`refresh`]); runs `$st` with them.
macro_rules! run_with_facts {
    ($st:expr, $id:expr, $content:expr, $f:expr, $now:expr) => {{
        let f: &Facts = $f;
        let aspect = match (f.width, f.height) {
            (Some(w), Some(h)) if h > 0 => Some(f64::from(w) / f64::from(h)),
            _ => None,
        };
        // (the screenshot and selfie flags are an image's: NULL for the rest)
        let is_screenshot = (f.kind == crate::Kind::Image).then_some(i64::from(f.is_screenshot));
        let is_selfie = (f.kind == crate::Kind::Image).then_some(i64::from(f.is_selfie));
        $st.execute(params![
            $id,
            $content,
            f.kind.as_str(),
            f.ext,
            f.size as i64,
            f.width,
            f.height,
            aspect,
            f.orientation,
            f.duration_ms.map(|d| d as i64),
            f.taken_at,
            f.taken_sub_ms,
            f.modified_at,
            f.camera,
            f.lens,
            is_screenshot,
            is_selfie,
            f.title,
            f.artist,
            f.album,
            f.track_no,
            f.disc_no,
            f.year,
            f.genre,
            f.audio_codec,
            $now,
        ])
    }};
}

/// An id for a new item: the content id, unless an item (whose content has since changed) holds
/// it; then a hash of it, the time and a counter. Nothing ever rewrites an id.
fn fresh_id(conn: &Connection, content: &str, now: i64) -> rusqlite::Result<String> {
    let mut taken = conn.prepare_cached("SELECT EXISTS(SELECT 1 FROM assets WHERE id = ?1)")?;
    if !taken.query_row(params![content], |r| r.get::<_, bool>(0))? {
        return Ok(content.to_string());
    }
    for n in 0u32.. {
        let mut h = blake3::Hasher::new();
        h.update(b"nyra-item");
        h.update(content.as_bytes());
        h.update(&now.to_le_bytes());
        h.update(&n.to_le_bytes());
        let id = ident::hex(h.finalize().as_bytes());
        if !taken.query_row(params![id], |r| r.get::<_, bool>(0))? {
            return Ok(id);
        }
    }
    unreachable!("a 32-bit counter does not run out")
}

/// A new item for bytes no item has.
fn insert_new(cx: &Cx, content: &str, f: &Facts) -> rusqlite::Result<String> {
    let id = fresh_id(cx.conn, content, cx.now)?;
    insert(cx, &id, content, f)?;
    Ok(id)
}

fn insert(cx: &Cx, id: &str, content: &str, f: &Facts) -> rusqlite::Result<()> {
    let mut st = cx.conn.prepare_cached(
        "INSERT INTO assets(id, content_id, kind, ext, size, width, height, aspect, \
             orientation, duration_ms, taken_at, taken_sub_ms, modified_at, camera_model, lens, \
             is_screenshot, is_selfie, title, artist, album, track_no, disc_no, year, genre, \
             audio_codec, updated_at) \
             VALUES(?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, \
             ?18, ?19, ?20, ?21, ?22, ?23, ?24, ?25, ?26)",
    )?;
    run_with_facts!(st, id, content, f, cx.now)?;
    let payload = format!("{{\"kind\":\"{}\",\"size\":{}}}", f.kind.as_str(), f.size);
    cx.log("asset", id, "insert", Some(&payload))
}

/// `item`'s bytes changed: its content id and every fact are the file's now (user data stays).
fn refresh(cx: &Cx, item: &str, content: &str, f: &Facts) -> rusqlite::Result<()> {
    let mut st = cx.conn.prepare_cached(
        "UPDATE assets SET content_id = ?2, kind = ?3, ext = ?4, size = ?5, width = ?6, \
             height = ?7, aspect = ?8, orientation = ?9, duration_ms = ?10, taken_at = ?11, \
             taken_sub_ms = ?12, modified_at = ?13, camera_model = ?14, lens = ?15, \
             is_screenshot = ?16, is_selfie = ?17, title = ?18, artist = ?19, album = ?20, \
             track_no = ?21, disc_no = ?22, year = ?23, genre = ?24, audio_codec = ?25, \
             updated_at = ?26 WHERE id = ?1",
    )?;
    run_with_facts!(st, item, content, f, cx.now)?;
    cx.log(
        "asset",
        item,
        "update",
        Some(&format!("{{\"content\":\"{content}\"}}")),
    )
}

/// `item`'s facts are the file's now (its content id as given); nothing is logged.
fn set_facts(cx: &Cx, item: &str, content: &str, f: &Facts) -> rusqlite::Result<()> {
    let mut st = cx.conn.prepare_cached(
        "UPDATE assets SET content_id = ?2, kind = ?3, ext = ?4, size = ?5, width = ?6, \
             height = ?7, aspect = ?8, orientation = ?9, duration_ms = ?10, taken_at = ?11, \
             taken_sub_ms = ?12, modified_at = ?13, camera_model = ?14, lens = ?15, \
             is_screenshot = ?16, is_selfie = ?17, title = ?18, artist = ?19, album = ?20, \
             track_no = ?21, disc_no = ?22, year = ?23, genre = ?24, audio_codec = ?25, \
             updated_at = ?26 WHERE id = ?1",
    )?;
    run_with_facts!(st, item, content, f, cx.now)?;
    Ok(())
}

/// The path of an edited copy gets an item of its own, with a copy of the user's data (rule 5).
/// Add a table that holds user data per item here, or to [`FORK_NOT_COPIED_TABLES`]: the schema
/// guard fails until it is in one of the two lists.
fn fork(cx: &Cx, from: &str, content: &str, f: &Facts) -> rusqlite::Result<String> {
    let id = fresh_id(cx.conn, content, cx.now)?;
    insert(cx, &id, content, f)?;
    cx.conn
        .prepare_cached(
            "UPDATE assets SET favorite = o.favorite, rating = o.rating, hidden = o.hidden, \
             trashed_at = o.trashed_at FROM assets o WHERE assets.id = ?1 AND o.id = ?2",
        )?
        .execute(params![id, from])?;
    // what the user decided stays; what a model said is made again
    crate::tagging::store::copy_user_tags(cx.conn, from, &id)?;
    cx.conn
        .prepare_cached(
            "INSERT INTO film_words(asset_id, film, seen) \
             SELECT ?1, film, seen FROM film_words WHERE asset_id = ?2",
        )?
        .execute(params![id, from])?;
    cx.log(
        "asset",
        &id,
        "fork",
        Some(&format!("{{\"from\":\"{from}\"}}")),
    )?;
    Ok(id)
}

#[cfg(test)]
#[path = "guard_tests.rs"]
mod guard_tests;
