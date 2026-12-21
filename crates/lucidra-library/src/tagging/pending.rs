// SPDX-License-Identifier: GPL-3.0-or-later
//! What is left to tag is a query, so a run is resumable for free (ADR 0022 §7, AC-TAG-6): the
//! eligible items (photos and videos the user wants indexed, in folders they ticked, not missing,
//! not in the trash) whose `ml_done` row is absent, is for another model, or is for other bytes.
use std::path::PathBuf;

use rusqlite::{Connection, OptionalExtension};

use super::store::JOB_CATEGORIES;
use crate::people::ML_JOB_FACES;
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
    /// Which results it lacks (the switched-on jobs without one for these bytes).
    pub need_cats: bool,
    pub need_faces: bool,
}

fn eligible(kinds: Kinds) -> String {
    format!(
        "a.missing_since IS NULL AND a.trashed_at IS NULL AND a.kind IN ({}) \
         AND EXISTS(SELECT 1 FROM asset_paths p JOIN roots r ON r.id = p.root_id \
                    WHERE p.asset_id = a.id AND r.smart = 1)",
        kinds.sql()
    )
}

/// Which jobs a run does, each with the model id its results carry (`None`: switched off).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Jobs<'a> {
    pub cats: Option<&'a str>,
    pub faces: Option<&'a str>,
}

const DONE_CATS: &str = "EXISTS(SELECT 1 FROM ml_done d WHERE d.asset_id = a.id AND d.job = ?1 \
                         AND d.model = ?2 AND d.content_id = a.content_id)";
const DONE_FACES: &str = "EXISTS(SELECT 1 FROM ml_done d WHERE d.asset_id = a.id AND d.job = ?3 \
                          AND d.model = ?4 AND d.content_id = a.content_id)";
/// An item is pending while a switched-on job has no result for its bytes.
const PENDING: &str = "((?5 AND NOT {C}) OR (?6 AND NOT {F}))";

fn pending_sql() -> String {
    PENDING
        .replace("{C}", DONE_CATS)
        .replace("{F}", DONE_FACES)
}

fn binds(jobs: Jobs<'_>) -> [rusqlite::types::Value; 6] {
    use rusqlite::types::Value::{Integer, Text};
    [
        Integer(JOB_CATEGORIES),
        Text(jobs.cats.unwrap_or("").into()),
        Integer(ML_JOB_FACES),
        Text(jobs.faces.unwrap_or("").into()),
        Integer(i64::from(jobs.cats.is_some())),
        Integer(i64::from(jobs.faces.is_some())),
    ]
}

/// `(done, total)` of the eligible items for `jobs`.
pub fn counts(conn: &Connection, jobs: Jobs<'_>, kinds: Kinds) -> rusqlite::Result<(u64, u64)> {
    let sql = format!(
        "SELECT count(*), coalesce(sum(NOT {}), 0) FROM assets a WHERE {}",
        pending_sql(),
        eligible(kinds)
    );
    conn.query_row(&sql, rusqlite::params_from_iter(binds(jobs)), |r| {
        Ok((r.get::<_, i64>(1)? as u64, r.get::<_, i64>(0)? as u64))
    })
}

/// The next item after `cursor` (a rowid) that needs a result.
pub fn next(
    conn: &Connection,
    jobs: Jobs<'_>,
    kinds: Kinds,
    cursor: i64,
) -> rusqlite::Result<Option<Item>> {
    let sql = format!(
        "SELECT a.rowid, a.id, a.content_id, a.kind, a.phash, \
                (SELECT d.model = ?2 FROM ml_done d WHERE d.asset_id = a.id AND d.job = ?1), \
                (SELECT r.path FROM asset_paths p JOIN roots r ON r.id = p.root_id \
                   WHERE p.asset_id = a.id ORDER BY (r.smart = 1) DESC, p.root_id, p.rel_path LIMIT 1), \
                (SELECT p.rel_path FROM asset_paths p JOIN roots r ON r.id = p.root_id \
                   WHERE p.asset_id = a.id ORDER BY (r.smart = 1) DESC, p.root_id, p.rel_path LIMIT 1), \
                (?5 AND NOT {c}), (?6 AND NOT {f}), \
                (SELECT d.model = ?4 FROM ml_done d WHERE d.asset_id = a.id AND d.job = ?3) \
         FROM assets a WHERE a.rowid > ?7 AND {} AND {} ORDER BY a.rowid LIMIT 1",
        eligible(kinds),
        pending_sql(),
        c = DONE_CATS,
        f = DONE_FACES,
    );
    let mut values = binds(jobs).to_vec();
    values.push(rusqlite::types::Value::Integer(cursor));
    conn.query_row(&sql, rusqlite::params_from_iter(values), |r| {
        let phash: Option<Vec<u8>> = r.get(4)?;
        let same_cats: Option<bool> = r.get(5)?;
        let root: Vec<u8> = r.get(6)?;
        let rel: Vec<u8> = r.get(7)?;
        let (need_cats, need_faces): (bool, bool) = (r.get(8)?, r.get(9)?);
        let same_faces: Option<bool> = r.get(10)?;
        // the pixels decide (AC-TAG-6d, AC-PEOPLE-2d) only when every job needed was made by
        // the same model for other bytes
        let reusable = (!need_cats || same_cats == Some(true))
            && (!need_faces || same_faces == Some(true));
        Ok(Item {
            rowid: r.get(0)?,
            item: r.get(1)?,
            content_id: r.get(2)?,
            kind: r.get(3)?,
            path: pathbytes::from_bytes(&root).join(pathbytes::from_bytes(&rel)),
            old_phash: phash
                .filter(|_| reusable)
                .and_then(|b| Some(u64::from_le_bytes(b.try_into().ok()?))),
            need_cats,
            need_faces,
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
