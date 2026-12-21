// SPDX-License-Identifier: GPL-3.0-or-later
//! The one place that writes model results (guard `ac_tag_guard_one_writer`): `INSERT INTO tags`,
//! `DELETE FROM tags` and the `ml_done` rows live here and nowhere else. Everything runs in the
//! library writer's transaction (ENG-10), keyed by the permanent item id.
use rusqlite::{Connection, params};

use crate::search;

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
            replace_tags(conn, &w.item, &w.model, tags)?;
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
    Ok(())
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
    Ok(())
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
