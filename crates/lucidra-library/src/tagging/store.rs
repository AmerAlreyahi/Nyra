// SPDX-License-Identifier: GPL-3.0-or-later
//! The one place that writes model results (guard `ac_tag_guard_one_writer`): `INSERT INTO tags`,
//! `DELETE FROM tags` and the `ml_done` rows live here and nowhere else. Everything runs in the
//! library writer's transaction (ENG-10), keyed by the permanent item id.
use lucidra_tag::cats;
use rusqlite::{Connection, params};

use crate::kind::Kind;
use crate::{categories, pathbytes, search};

/// `ml_done.job` of the categories.
pub const JOB_CATEGORIES: i64 = 1;
/// `tags.source` of a model's answer.
pub const SOURCE_MODEL: i64 = 1;

/// What the helper found for one item.
#[derive(Debug, Clone, PartialEq)]
pub enum Outcome {
    /// The categories (best first) and the hash of the picture they were made from.
    Tagged {
        phash: u64,
        tags: Vec<(String, f32)>,
    },
    /// Same pixels as before: the tags stay, only the content id the result is for moves.
    Unchanged,
    /// The item cannot be read: done, with no tags (it is not asked again until it changes).
    Unreadable,
}

/// One result, ready to write.
#[derive(Debug, Clone, PartialEq)]
pub struct Write {
    /// The permanent item id (`assets.id`).
    pub item: String,
    /// The content the result is for (`assets.content_id`).
    pub content_id: String,
    /// The model id stored with it (`tags.model`, `ml_done.model`).
    pub model: String,
    pub outcome: Outcome,
}

/// Writes one result: the item's old model tags go, the new ones come (a tag the user rejected
/// elsewhere stays rejected), `ml_done` and the picture hash are set and the search row is made
/// again, all or nothing.
pub fn apply(conn: &Connection, w: &Write, now: i64) -> rusqlite::Result<()> {
    match &w.outcome {
        Outcome::Unchanged => {}
        Outcome::Tagged { phash, tags } => {
            // (a screen shows other pictures: it gets no scene category)
            let screen = is_capture(conn, &w.item)?;
            let tags: Vec<_> = (tags.iter())
                .filter(|(tag, _)| !screen || tag == cats::SCREENSHOT)
                .cloned()
                .collect();
            replace_tags(conn, &w.item, &w.model, &tags)?;
            conn.prepare_cached("UPDATE assets SET phash = ?2 WHERE id = ?1")?
                .execute(params![w.item, phash.to_le_bytes().as_slice()])?;
        }
        Outcome::Unreadable => replace_tags(conn, &w.item, &w.model, &[])?,
    }
    conn.prepare_cached(
        "INSERT INTO ml_done(asset_id, job, model, content_id, at) VALUES(?1, ?2, ?3, ?4, ?5) \
         ON CONFLICT(asset_id, job) DO UPDATE SET model = excluded.model, \
         content_id = excluded.content_id, at = excluded.at",
    )?
    .execute(params![w.item, JOB_CATEGORIES, w.model, w.content_id, now])?;
    if w.outcome != Outcome::Unchanged {
        search::fts::reindex(conn, &w.item)?;
    }
    Ok(())
}

/// Whether the rules know `item` as a screenshot (unless the user said it is not) or, by its
/// name, a screen recording.
fn is_capture(conn: &Connection, item: &str) -> rusqlite::Result<bool> {
    let mut st = conn.prepare_cached(
        "SELECT a.kind, coalesce(a.is_screenshot, 0) = 1 AND NOT EXISTS(SELECT 1 FROM tags t \
         WHERE t.asset_id = a.id AND t.tag = 'screenshot' AND t.rejected = 1), p.rel_path \
         FROM assets a LEFT JOIN asset_paths p ON p.asset_id = a.id WHERE a.id = ?1",
    )?;
    let mut rows = st.query(params![item])?;
    while let Some(r) = rows.next()? {
        let kind: String = r.get(0)?;
        let name: Option<Vec<u8>> = r.get(2)?;
        let recording = kind == Kind::Video.as_str()
            && name.is_some_and(|n| {
                let path = pathbytes::from_bytes(&n);
                let file = path.file_name().unwrap_or_default().to_string_lossy();
                categories::is_screen_recording(&file)
            });
        if r.get(1)? || recording {
            return Ok(true);
        }
    }
    Ok(false)
}

/// `ml_done`: `job` was done on `item` (whatever job: categories here, faces in `people`). The one
/// writer of the table besides [`apply`] (guard `ac_tag_guard_one_writer_only_store_rs_writes_model_results`).
pub fn mark_done(
    conn: &Connection,
    item: &str,
    job: i64,
    model: &str,
    content_id: &str,
    at: i64,
) -> rusqlite::Result<()> {
    conn.prepare_cached(
        "INSERT INTO ml_done(asset_id, job, model, content_id, at) VALUES(?1, ?2, ?3, ?4, ?5) \
         ON CONFLICT(asset_id, job) DO UPDATE SET model = excluded.model, \
         content_id = excluded.content_id, at = excluded.at",
    )?
    .execute(params![item, job, model, content_id, at])?;
    Ok(())
}

/// Forgets every `ml_done` row of `job` (its results were deleted).
pub fn forget_job(conn: &Connection, job: i64) -> rusqlite::Result<()> {
    conn.prepare_cached("DELETE FROM ml_done WHERE job = ?1")?
        .execute(params![job])?;
    Ok(())
}

/// The user rejected `tag` (in another app's sidecar): an existing row is marked, else a rejected
/// row of source 3 (the sidecar's) is made so the tag is never put back.
pub fn reject_tag(conn: &Connection, item: &str, tag: &str) -> rusqlite::Result<()> {
    conn.prepare_cached("UPDATE tags SET rejected = 1 WHERE asset_id = ?1 AND tag = ?2")?
        .execute(params![item, tag])?;
    conn.prepare_cached(
        "INSERT OR IGNORE INTO tags(asset_id, tag, source, rejected) VALUES(?1, ?2, 3, 1)",
    )?
    .execute(params![item, tag])?;
    Ok(())
}

/// The keywords a sidecar carries are the item's `kw:` tags of source 3: the old ones go.
pub fn replace_keywords<S: AsRef<str>>(
    conn: &Connection,
    item: &str,
    keywords: &[S],
) -> rusqlite::Result<()> {
    conn.prepare_cached("DELETE FROM tags WHERE asset_id = ?1 AND source = 3 AND tag LIKE 'kw:%'")?
        .execute(params![item])?;
    let mut ins = conn.prepare_cached(
        "INSERT OR IGNORE INTO tags(asset_id, tag, source, rejected) VALUES(?1, ?2, 3, 0)",
    )?;
    for kw in keywords {
        ins.execute(params![item, format!("kw:{}", kw.as_ref())])?;
    }
    Ok(())
}

fn replace_tags(
    conn: &Connection,
    item: &str,
    model: &str,
    tags: &[(String, f32)],
) -> rusqlite::Result<()> {
    conn.prepare_cached("DELETE FROM tags WHERE asset_id = ?1 AND source = ?2 AND rejected = 0")?
        .execute(params![item, SOURCE_MODEL])?;
    let mut add = conn.prepare_cached(
        "INSERT INTO tags(asset_id, tag, source, score, model) VALUES(?1, ?2, ?3, ?4, ?5) \
         ON CONFLICT(asset_id, tag, source) DO NOTHING",
    )?;
    for (tag, score) in tags {
        add.execute(params![item, tag, SOURCE_MODEL, f64::from(*score), model])?;
    }
    // (the item's sidecar carries these tags: the next XMP pass rewrites it)
    crate::db::stale_sidecars_of(conn, item)
}

/// A fork (an edited copy gets an item of its own, ADR 0024 rule 5) keeps what the user decided
/// (tags that are not a model's, and rejections); what a model said is made again.
pub fn copy_user_tags(conn: &Connection, from: &str, to: &str) -> rusqlite::Result<()> {
    conn.prepare_cached(
        "INSERT INTO tags(asset_id, tag, source, score, model, rejected) \
         SELECT ?1, tag, source, score, model, rejected FROM tags \
         WHERE asset_id = ?2 AND (source <> ?3 OR rejected = 1)",
    )?
    .execute(params![to, from, SOURCE_MODEL])?;
    crate::db::stale_sidecars_of(conn, to)
}

/// What the helper found for one item's faces.
#[derive(Debug, Clone, PartialEq)]
pub enum FaceOutcome {
    /// The faces (possibly none) found in the thumbnail.
    Found(Vec<crate::people::NewFace>),
    /// Same pixels as before: the faces stay, only the content id moves.
    Unchanged,
    /// The item cannot be read: done, with no faces.
    Unreadable,
}

/// One faces result, ready to write (written by `people::store`, the one writer of faces).
#[derive(Debug, Clone, PartialEq)]
pub struct FaceWrite {
    pub item: String,
    pub content_id: String,
    pub model: String,
    pub outcome: FaceOutcome,
}
