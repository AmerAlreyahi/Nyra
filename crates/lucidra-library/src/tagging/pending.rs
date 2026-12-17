// SPDX-License-Identifier: GPL-3.0-or-later
//! What is left to tag is a query, so a run is resumable for free (ADR 0022 §7, AC-TAG-6): the
//! eligible items (photos and videos the user wants indexed, in folders they ticked, not missing,
//! not in the trash) whose `ml_done` row is absent, is for another model, or is for other bytes.
use std::path::PathBuf;

use rusqlite::{Connection, OptionalExtension, params};

use super::store::JOB_CATEGORIES;
use crate::pathbytes;

/// Which kinds are indexed (Settings › Library › Smart categories › Kinds).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Kinds {
    pub photos: bool,
    pub videos: bool,
}

impl Kinds {
    /// The `kind` values the query takes (`'x'` when none: nothing matches).
    fn sql(self) -> String {
        let mut k = Vec::new();
        if self.photos {
            k.push("'image'");
        }
        if self.videos {
            k.push("'video'");
        }
        if k.is_empty() {
            "'x'".into()
        } else {
            k.join(",")
        }
    }
}

/// One item that needs a result.
#[derive(Debug, Clone, PartialEq)]
pub struct Item {
    /// Its row, for the cursor of a run.
    pub rowid: i64,
    /// The permanent item id.
    pub item: String,
    /// The id of its bytes now (the thumbnail's name).
    pub content_id: String,
    pub kind: String,
    /// Where the file is.
    pub path: PathBuf,
    /// The hash its last tags were made from, when they were made by this model for other bytes
    /// (then the pixels decide whether to run the model again, AC-TAG-6d).
    pub old_phash: Option<u64>,
}

fn eligible(kinds: Kinds) -> String {
    format!(
        "a.missing_since IS NULL AND a.trashed_at IS NULL AND a.kind IN ({}) \
         AND EXISTS(SELECT 1 FROM asset_paths p JOIN roots r ON r.id = p.root_id \
                    WHERE p.asset_id = a.id AND r.smart = 1)",
        kinds.sql()
    )
}

const DONE: &str = "EXISTS(SELECT 1 FROM ml_done d WHERE d.asset_id = a.id AND d.job = ?1 \
                    AND d.model = ?2 AND d.content_id = a.content_id)";

/// `(done, total)` of the eligible items for `model`.
pub fn counts(conn: &Connection, model: &str, kinds: Kinds) -> rusqlite::Result<(u64, u64)> {
    let sql = format!(
        "SELECT count(*), coalesce(sum({DONE}), 0) FROM assets a WHERE {}",
        eligible(kinds)
    );
    conn.query_row(&sql, params![JOB_CATEGORIES, model], |r| {
        Ok((r.get::<_, i64>(1)? as u64, r.get::<_, i64>(0)? as u64))
    })
}

/// The next item after `cursor` (a rowid) that needs a result.
pub fn next(
    conn: &Connection,
    model: &str,
    kinds: Kinds,
    cursor: i64,
) -> rusqlite::Result<Option<Item>> {
    let sql = format!(
        "SELECT a.rowid, a.id, a.content_id, a.kind, a.phash, \
                (SELECT d.model = ?2 FROM ml_done d WHERE d.asset_id = a.id AND d.job = ?1), \
                (SELECT r.path FROM asset_paths p JOIN roots r ON r.id = p.root_id \
                   WHERE p.asset_id = a.id ORDER BY (r.smart = 1) DESC, p.root_id, p.rel_path LIMIT 1), \
                (SELECT p.rel_path FROM asset_paths p JOIN roots r ON r.id = p.root_id \
                   WHERE p.asset_id = a.id ORDER BY (r.smart = 1) DESC, p.root_id, p.rel_path LIMIT 1) \
         FROM assets a WHERE a.rowid > ?3 AND {} AND NOT {DONE} ORDER BY a.rowid LIMIT 1",
        eligible(kinds)
    );
    conn.query_row(&sql, params![JOB_CATEGORIES, model, cursor], |r| {
        let phash: Option<Vec<u8>> = r.get(4)?;
        let same_model: Option<bool> = r.get(5)?;
        let root: Vec<u8> = r.get(6)?;
        let rel: Vec<u8> = r.get(7)?;
        Ok(Item {
            rowid: r.get(0)?,
            item: r.get(1)?,
            content_id: r.get(2)?,
            kind: r.get(3)?,
            path: pathbytes::from_bytes(&root).join(pathbytes::from_bytes(&rel)),
            old_phash: phash
                .filter(|_| same_model == Some(true))
                .and_then(|b| Some(u64::from_le_bytes(b.try_into().ok()?))),
        })
    })
    .optional()
}

/// Folders (root ids) the user unticked.
pub fn roots_off(conn: &Connection) -> rusqlite::Result<Vec<i64>> {
    conn.prepare("SELECT id FROM roots WHERE smart = 0 ORDER BY id")?
        .query_map([], |r| r.get(0))?
        .collect()
}
