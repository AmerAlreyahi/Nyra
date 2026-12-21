// SPDX-License-Identifier: GPL-3.0-or-later
//! SQLite persistence and user actions for people & faces (`docs/specs/people.md`).
//!
//! All mutations on `people`, `faces`, `face_rejects`, and `ml_done` (job 2) go through this
//! module via [`db::Writer`]. By guard `ac_people_guard_never_merge`, `UPDATE people` and
//! `merged_into` live only in this file.

use std::collections::{HashMap, HashSet};

use rusqlite::{Connection, OptionalExtension, params};

use crate::db::{Writer, js, log_change, now_ms};
use crate::ident::{self, Id};
use crate::search;

use super::cluster::{
    self, AssignedF16, Config, FaceId, MIN_FACE_PX, MIN_FACES, PersonId, PersonRef, Unassigned,
};
use super::embed::{Embedding, decode_f16_le, decode_f16_words, encode_f16_le};

/// Migration 7: `people`, `faces` (keyed on permanent `assets(id)`), and `face_rejects`.
pub const MIGRATION: &str = r#"
    CREATE TABLE people(
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        name TEXT,
        cover_face INTEGER,
        hidden INT NOT NULL DEFAULT 0,
        merged_into INTEGER,
        created_at INT NOT NULL, updated_at INT NOT NULL);
    CREATE TABLE faces(
        id INTEGER PRIMARY KEY,
        asset_id TEXT NOT NULL REFERENCES assets(id) ON DELETE CASCADE,
        x REAL NOT NULL, y REAL NOT NULL, w REAL NOT NULL, h REAL NOT NULL,
        px INT NOT NULL,
        score REAL NOT NULL,
        embedding BLOB NOT NULL,
        model TEXT NOT NULL,
        person_id INTEGER REFERENCES people(id) ON DELETE SET NULL,
        by_user INT NOT NULL DEFAULT 0);
    CREATE INDEX faces_asset ON faces(asset_id);
    CREATE INDEX faces_person ON faces(person_id) WHERE person_id IS NOT NULL;
    CREATE TABLE face_rejects(
        face_id INTEGER NOT NULL REFERENCES faces(id) ON DELETE CASCADE,
        person_id INTEGER NOT NULL REFERENCES people(id) ON DELETE CASCADE,
        PRIMARY KEY(face_id, person_id)) WITHOUT ROWID;
"#;

/// `ml_done.job` id for face detection & embedding (`docs/specs/people.md`, `tagging.md`).
pub const ML_JOB_FACES: i64 = 2;

/// One detected face submitted for an asset (`embedding` is 128-D `f32`, L2-normalised on store).
#[derive(Debug, Clone, PartialEq)]
pub struct NewFace {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub px: i32,
    pub score: f32,
    pub embedding: Embedding,
}

/// Summary row for the People grid (`AC-PEOPLE-4`) and Hidden people grid (`AC-PEOPLE-8`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PersonSummary {
    pub id: PersonId,
    pub name: Option<String>,
    pub cover_face: Option<FaceId>,
    pub hidden: bool,
    pub face_count: usize,
    pub photo_count: usize,
}

/// Person page item list and date span (`AC-PEOPLE-5`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PersonPhotos {
    /// Distinct live item ids (permanent `assets.id`), newest first.
    pub item_ids: Vec<Id>,
    /// Distinct live content ids (`coalesce(content_id, id)`), matching `search::run::ids`.
    pub content_ids: Vec<Id>,
    pub min_taken_at: Option<i64>,
    pub max_taken_at: Option<i64>,
}

/// Stored face/person totals shown in Settings › Face data (`AC-PEOPLE-10`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct FaceCounts {
    pub faces: usize,
    pub people: usize,
}

/// Snapshot read before running [`cluster::assign`] so concurrent user edits win on apply.
#[derive(Debug, Clone)]
pub struct ClusterSnapshot {
    pub assigned: Vec<AssignedF16>,
    pub unassigned: Vec<Unassigned>,
    pub rejects: Vec<(FaceId, PersonId)>,
    /// Named people, and faces on trashed or missing photos (they never start a person).
    pub extras: cluster::Extras,
}

/// How close two named people's best matches may be before the face stays unassigned (PhotoPrism
/// `FACE_MATCH_MARGIN`; calibrated on LFW, see docs/perf.md "Faces calibration").
pub const MATCH_MARGIN: f32 = 0.03;
/// Assignments written per transaction (the writer is free between batches).
pub const APPLY_BATCH: usize = 256;

/// Counts from [`apply_cluster_assignments`] / [`cluster_unassigned`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ClusterApplyReport {
    pub applied: usize,
    pub skipped_cas: usize,
    pub created_people: usize,
}

/// Undo token returned by [`merge_people`] (`AC-PEOPLE-7`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MergeUndo {
    pub keep_id: PersonId,
    pub other_id: PersonId,
    pub adopted_other_name: bool,
    /// `(face_id, old_by_user)` for every face moved from `other_id` to `keep_id`.
    pub moved_faces: Vec<(FaceId, i64)>,
    /// Rejects on `keep_id` removed when `other_id`'s faces moved into `keep_id`.
    pub removed_rejects: Vec<FaceId>,
}

/// Undo token returned by [`reject_photo`] (`AC-PEOPLE-9`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RejectUndo {
    pub person_id: PersonId,
    pub asset_id: String,
    pub prev_cover_face: Option<FaceId>,
    /// `(face_id, old_by_user)` for every face unlinked from `person_id` on `asset_id`.
    pub faces: Vec<(FaceId, i64)>,
}

/// Normalises a person name: trimmed, empty -> `None`, at most 100 Unicode scalar values.
pub fn normalize_name(raw: Option<&str>) -> Option<String> {
    let trimmed = raw?.trim();
    if trimmed.is_empty() {
        return None;
    }
    Some(trimmed.chars().take(100).collect())
}

/// Stores detected faces for permanent item `asset_id` and updates `ml_done` (job 2) in one
/// transaction. Drops any box smaller than [`MIN_FACE_PX`] (`24 px`). Replaces prior face rows
/// for `asset_id` (e.g. after a pixel crop edit).
pub fn record_asset_faces(
    w: &mut Writer,
    asset_id: &str,
    model: &str,
    content_id: &str,
    detections: &[NewFace],
) -> rusqlite::Result<Vec<FaceId>> {
    let now = now_ms();
    let tx = w.conn().unchecked_transaction()?;
    tx.execute("DELETE FROM faces WHERE asset_id = ?1", params![asset_id])?;

    let mut inserted = Vec::new();
    {
        let mut st = tx.prepare_cached(
            "INSERT INTO faces(asset_id, x, y, w, h, px, score, embedding, model, person_id, by_user) \
             VALUES(?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, NULL, 0)",
        )?;
        for d in detections {
            if d.px < MIN_FACE_PX {
                continue;
            }
            let blob = encode_f16_le(&d.embedding);
            st.execute(params![
                asset_id,
                f64::from(d.x),
                f64::from(d.y),
                f64::from(d.w),
                f64::from(d.h),
                d.px,
                f64::from(d.score),
                blob.as_slice(),
                model,
            ])?;
            inserted.push(FaceId(tx.last_insert_rowid()));
        }
    }

    tx.execute(
        "INSERT OR REPLACE INTO ml_done(asset_id, job, model, content_id, at) \
         VALUES(?1, ?2, ?3, ?4, ?5)",
        params![asset_id, ML_JOB_FACES, model, content_id, now],
    )?;
    log_change(&tx, w.device(), "faces", asset_id, "record", None)?;
    tx.commit()?;
    Ok(inserted)
}

/// The pixels are the ones the faces were found in (a metadata-only edit): the faces and their
/// people stay, only the content id the result is for moves (`AC-PEOPLE-2d`).
pub fn faces_unchanged(
    w: &mut Writer,
    asset_id: &str,
    model: &str,
    content_id: &str,
) -> rusqlite::Result<()> {
    w.conn().execute(
        "INSERT INTO ml_done(asset_id, job, model, content_id, at) VALUES(?1, ?2, ?3, ?4, ?5) \
         ON CONFLICT(asset_id, job) DO UPDATE SET model = excluded.model, \
         content_id = excluded.content_id, at = excluded.at",
        params![asset_id, ML_JOB_FACES, model, content_id, now_ms()],
    )?;
    Ok(())
}

/// Loads the read-only clustering snapshot (`assigned` as `f16` words, `unassigned` as `f32`, and
/// `face_rejects`), excluding merged-away people and including hidden people (`people.md`).
pub fn load_cluster_snapshot(conn: &Connection) -> rusqlite::Result<ClusterSnapshot> {
    let mut assigned = Vec::new();
    {
        let mut st = conn.prepare(
            "SELECT f.id, f.person_id, f.embedding \
             FROM faces f \
             JOIN people p ON p.id = f.person_id \
             WHERE f.person_id IS NOT NULL AND p.merged_into IS NULL \
             ORDER BY f.id",
        )?;
        let mut rows = st.query([])?;
        while let Some(r) = rows.next()? {
            let id = FaceId(r.get(0)?);
            let person_id = PersonId(r.get(1)?);
            let blob = r.get_ref(2)?.as_blob()?;
            if let Some(embedding) = decode_f16_words(blob) {
                assigned.push(AssignedF16 {
                    id,
                    person_id,
                    embedding,
                });
            }
        }
    }

    let mut unassigned = Vec::new();
    let mut no_seed = HashSet::new();
    {
        let mut st = conn.prepare(
            "SELECT f.id, f.px, f.score, f.embedding, \
                    a.missing_since IS NOT NULL OR a.trashed_at IS NOT NULL OR a.id IS NULL \
             FROM faces f LEFT JOIN assets a ON a.id = f.asset_id \
             WHERE f.person_id IS NULL ORDER BY f.id",
        )?;
        let mut rows = st.query([])?;
        while let Some(r) = rows.next()? {
            let id = FaceId(r.get(0)?);
            let px: i32 = r.get(1)?;
            let score: f64 = r.get(2)?;
            let blob = r.get_ref(3)?.as_blob()?;
            if r.get::<_, bool>(4)? {
                no_seed.insert(id);
            }
            if let Some(embedding) = decode_f16_le(blob) {
                unassigned.push(Unassigned {
                    id,
                    px,
                    score: score as f32,
                    embedding,
                });
            }
        }
    }

    let mut rejects = Vec::new();
    {
        let mut st = conn.prepare("SELECT face_id, person_id FROM face_rejects")?;
        let mut rows = st.query([])?;
        while let Some(r) = rows.next()? {
            rejects.push((FaceId(r.get(0)?), PersonId(r.get(1)?)));
        }
    }

    let named = {
        let mut st =
            conn.prepare("SELECT id FROM people WHERE name IS NOT NULL AND merged_into IS NULL")?;
        let ids = st.query_map([], |r| Ok(PersonId(r.get(0)?)))?;
        ids.collect::<rusqlite::Result<HashSet<_>>>()?
    };
    Ok(ClusterSnapshot {
        assigned,
        unassigned,
        rejects,
        extras: cluster::Extras {
            named,
            margin: MATCH_MARGIN,
            no_seed,
        },
    })
}

/// Applies `assignments` produced by [`cluster::assign`] / [`cluster::assign_f16`] using
/// compare-and-set semantics so concurrent user edits (names, rejects, manual assignments, merges)
/// between snapshot and apply always win (`AC-PEOPLE-3c`).
pub fn apply_cluster_assignments(
    w: &mut Writer,
    assignments: &[(FaceId, PersonRef)],
    min_faces_for_new: usize,
) -> rusqlite::Result<ClusterApplyReport> {
    // batches of APPLY_BATCH assignments, a new person's faces always in one batch: each batch is
    // its own short transaction, so the writer is free for other work between them
    let mut total = ClusterApplyReport::default();
    let mut batch: Vec<(FaceId, PersonRef)> = Vec::new();
    let mut flush =
        |w: &mut Writer, batch: &mut Vec<(FaceId, PersonRef)>| -> rusqlite::Result<()> {
            let r = apply_batch(w, batch, min_faces_for_new)?;
            total.applied += r.applied;
            total.skipped_cas += r.skipped_cas;
            total.created_people += r.created_people;
            batch.clear();
            Ok(())
        };
    let mut ordered = assignments.to_vec();
    // (existing-person assignments first, then each new person's faces together)
    ordered.sort_by_key(|(f, p)| {
        (
            matches!(p, PersonRef::New(_)),
            if let PersonRef::New(n) = p { *n } else { 0 },
            *f,
        )
    });
    let mut last_new: Option<u32> = None;
    for a in ordered {
        let key = if let PersonRef::New(n) = a.1 {
            Some(n)
        } else {
            None
        };
        if batch.len() >= APPLY_BATCH && key != last_new {
            flush(w, &mut batch)?;
        }
        last_new = key;
        batch.push(a);
    }
    flush(w, &mut batch)?;
    Ok(total)
}

fn apply_batch(
    w: &mut Writer,
    assignments: &[(FaceId, PersonRef)],
    min_faces_for_new: usize,
) -> rusqlite::Result<ClusterApplyReport> {
    if assignments.is_empty() {
        return Ok(ClusterApplyReport::default());
    }

    let now = now_ms();
    let tx = w.conn().unchecked_transaction()?;
    let mut report = ClusterApplyReport::default();
    let mut touched_assets: HashSet<String> = HashSet::new();

    let mut existing_groups: Vec<(FaceId, PersonId)> = Vec::new();
    let mut new_groups: HashMap<u32, Vec<FaceId>> = HashMap::new();
    for &(fid, pref) in assignments {
        match pref {
            PersonRef::Existing(pid) => existing_groups.push((fid, pid)),
            PersonRef::New(idx) => new_groups.entry(idx).or_default().push(fid),
        }
    }

    {
        let mut person_active = tx.prepare_cached(
            "SELECT name IS NOT NULL AND hidden = 0 FROM people WHERE id = ?1 AND merged_into IS NULL",
        )?;
        let mut cas_assign = tx.prepare_cached(
            "UPDATE faces SET person_id = ?2 \
             WHERE id = ?1 AND person_id IS NULL AND by_user = 0 \
             AND NOT EXISTS(SELECT 1 FROM face_rejects WHERE face_id = ?1 AND person_id = ?2)",
        )?;
        let mut face_asset = tx.prepare_cached("SELECT asset_id FROM faces WHERE id = ?1")?;

        for (fid, pid) in existing_groups {
            let Some(searchable) = person_active
                .query_row(params![pid.0], |r| r.get::<_, bool>(0))
                .optional()?
            else {
                report.skipped_cas += 1;
                continue;
            };
            let n = cas_assign.execute(params![fid.0, pid.0])?;
            if n == 1 {
                report.applied += 1;
                if searchable
                    && let Some(aid) = face_asset
                        .query_row(params![fid.0], |r| r.get(0))
                        .optional()?
                {
                    touched_assets.insert(aid);
                }
            } else {
                report.skipped_cas += 1;
            }
        }
    }

    if !new_groups.is_empty() {
        let mut new_keys: Vec<u32> = new_groups.keys().copied().collect();
        new_keys.sort_unstable();

        let mut is_eligible = tx.prepare_cached(
            "SELECT EXISTS(SELECT 1 FROM faces WHERE id = ?1 AND person_id IS NULL AND by_user = 0)",
        )?;
        let mut ins_person = tx.prepare_cached(
            "INSERT INTO people(name, cover_face, hidden, merged_into, created_at, updated_at) \
             VALUES(NULL, NULL, 0, NULL, ?1, ?1)",
        )?;
        let mut cas_assign_new = tx.prepare_cached(
            "UPDATE faces SET person_id = ?2 WHERE id = ?1 AND person_id IS NULL AND by_user = 0",
        )?;

        let min_req = min_faces_for_new.max(1);
        for key in new_keys {
            let fids = &new_groups[&key];
            let mut eligible = Vec::new();
            for &fid in fids {
                if is_eligible.query_row(params![fid.0], |r| r.get::<_, bool>(0))? {
                    eligible.push(fid);
                } else {
                    report.skipped_cas += 1;
                }
            }
            if eligible.len() < min_req {
                report.skipped_cas += eligible.len();
                continue;
            }
            ins_person.execute(params![now])?;
            let new_pid = tx.last_insert_rowid();
            report.created_people += 1;
            log_change(
                &tx,
                w.device(),
                "person",
                &new_pid.to_string(),
                "insert",
                None,
            )?;
            for fid in eligible {
                let n = cas_assign_new.execute(params![fid.0, new_pid])?;
                if n == 1 {
                    report.applied += 1;
                } else {
                    report.skipped_cas += 1;
                }
            }
        }
    }

    if !touched_assets.is_empty() {
        let mut ids: Vec<String> = touched_assets.into_iter().collect();
        ids.sort_unstable();
        search::fts::reindex_all(&tx, &ids)?;
    }

    tx.commit()?;
    Ok(report)
}

/// Runs a full incremental clustering pass: loads snapshot, calls [`cluster::assign_f16`], and
/// applies assignments with compare-and-set.
pub fn cluster_unassigned(w: &mut Writer, cfg: &Config) -> rusqlite::Result<ClusterApplyReport> {
    let assignments = compute_assignments(w.conn(), cfg)?;
    apply_cluster_assignments(w, &assignments, cfg.min_faces)
}

/// The grouping of the faces without a person, from a snapshot read on `conn` (a reader: the
/// writer is not held while this runs).
pub fn compute_assignments(
    conn: &Connection,
    cfg: &Config,
) -> rusqlite::Result<Vec<(FaceId, PersonRef)>> {
    let snap = load_cluster_snapshot(conn)?;
    if snap.unassigned.is_empty() {
        return Ok(Vec::new());
    }
    Ok(cluster::assign_with(
        &snap.assigned,
        &snap.unassigned,
        &snap.rejects,
        cfg,
        &snap.extras,
    ))
}

/// A live person's name (`None` inside: unnamed; outside: no such person, or merged away).
pub fn person_name(
    conn: &Connection,
    person_id: PersonId,
) -> rusqlite::Result<Option<Option<String>>> {
    conn.query_row(
        "SELECT name FROM people WHERE id = ?1 AND merged_into IS NULL",
        params![person_id.0],
        |r| r.get(0),
    )
    .optional()
}

/// Another live person already named `name` (trimmed, case-insensitive): who, and the name as
/// stored. The prompt "Same person?" asks about it (docs/specs/people.md).
pub fn person_named(
    conn: &Connection,
    name: &str,
    except: PersonId,
) -> rusqlite::Result<Option<(PersonId, String)>> {
    conn.query_row(
        "SELECT id, name FROM people WHERE merged_into IS NULL AND id <> ?1 \
         AND lower(name) = lower(?2) ORDER BY id LIMIT 1",
        params![except.0, name.trim()],
        |r| Ok((PersonId(r.get(0)?), r.get(1)?)),
    )
    .optional()
}

/// Lists people visible in the main People grid (`hidden = 0`, named or `>= min_faces` faces)
/// or hidden people (`hidden = 1`).
///
/// Order (`AC-PEOPLE-4b`): named first, then unnamed; within each group by distinct live photo
/// count descending, then by `id` ascending.
pub fn list_people(conn: &Connection, hidden: bool) -> rusqlite::Result<Vec<PersonSummary>> {
    let hidden_i = i64::from(hidden);
    // one aggregate over the faces of live photos (not one sub-query per person), then the cover
    let mut st = conn.prepare(
        "WITH live AS ( \
             SELECT f.person_id AS pid, count(*) AS faces, count(DISTINCT f.asset_id) AS photos \
             FROM faces f JOIN assets a ON a.id = f.asset_id \
             WHERE f.person_id IS NOT NULL AND a.missing_since IS NULL AND a.trashed_at IS NULL \
             GROUP BY f.person_id), \
         best AS ( \
             SELECT id, person_id, row_number() OVER ( \
                 PARTITION BY person_id ORDER BY px DESC, score DESC, id ASC) AS rn \
             FROM faces WHERE person_id IS NOT NULL) \
         SELECT p.id, p.name, \
                coalesce((SELECT f.id FROM faces f WHERE f.id = p.cover_face AND f.person_id = p.id), \
                         b.id), \
                p.hidden, live.faces, live.photos \
         FROM people p \
         JOIN live ON live.pid = p.id \
         LEFT JOIN best b ON b.person_id = p.id AND b.rn = 1 \
         WHERE p.merged_into IS NULL AND p.hidden = ?1 \
           AND (?1 = 1 OR p.name IS NOT NULL OR live.faces >= ?2) \
         ORDER BY (p.name IS NOT NULL) DESC, live.photos DESC, p.id ASC",
    )?;
    let rows = st.query_map(params![hidden_i, MIN_FACES as i64], |r| {
        Ok(PersonSummary {
            id: PersonId(r.get(0)?),
            name: r.get(1)?,
            cover_face: r.get::<_, Option<i64>>(2)?.map(FaceId),
            hidden: r.get::<_, i64>(3)? != 0,
            face_count: r.get::<_, i64>(4)? as usize,
            photo_count: r.get::<_, i64>(5)? as usize,
        })
    })?;
    rows.collect()
}

/// Returns distinct live items for `person_id` (a photo with multiple faces of the person appears
/// once) and the `taken_at` span (`AC-PEOPLE-5`).
pub fn person_photos(conn: &Connection, person_id: PersonId) -> rusqlite::Result<PersonPhotos> {
    let mut st = conn.prepare(
        "SELECT DISTINCT a.id, coalesce(a.content_id, a.id), a.taken_at, \
                coalesce(a.taken_at, CAST(p.mtime / 1000 AS INT)) AS d \
         FROM faces f \
         JOIN assets a ON a.id = f.asset_id \
         JOIN asset_paths p ON p.asset_id = a.id \
         JOIN people pe ON pe.id = f.person_id \
         WHERE f.person_id = ?1 AND pe.merged_into IS NULL AND a.missing_since IS NULL \
         GROUP BY a.id \
         ORDER BY d DESC, a.id",
    )?;
    let mut item_ids = Vec::new();
    let mut content_ids = Vec::new();
    let mut min_taken: Option<i64> = None;
    let mut max_taken: Option<i64> = None;
    let mut rows = st.query(params![person_id.0])?;
    while let Some(r) = rows.next()? {
        if let (Some(item), Some(content)) = (
            ident::parse(r.get_ref(0)?.as_str()?),
            ident::parse(r.get_ref(1)?.as_str()?),
        ) {
            item_ids.push(item);
            content_ids.push(content);
        }
        if let Some(t) = r.get::<_, Option<i64>>(2)? {
            min_taken = Some(min_taken.map_or(t, |m| m.min(t)));
            max_taken = Some(max_taken.map_or(t, |m| m.max(t)));
        }
    }
    Ok(PersonPhotos {
        item_ids,
        content_ids,
        min_taken_at: min_taken,
        max_taken_at: max_taken,
    })
}

/// Stored face and active person counts (`AC-PEOPLE-10`).
pub fn face_counts(conn: &Connection) -> rusqlite::Result<FaceCounts> {
    let faces: i64 = conn.query_row("SELECT count(*) FROM faces", [], |r| r.get(0))?;
    let people: i64 = conn.query_row(
        "SELECT count(*) FROM people WHERE merged_into IS NULL",
        [],
        |r| r.get(0),
    )?;
    Ok(FaceCounts {
        faces: faces as usize,
        people: people as usize,
    })
}

fn person_asset_ids(conn: &Connection, person_id: PersonId) -> rusqlite::Result<Vec<String>> {
    let mut st = conn.prepare_cached("SELECT DISTINCT asset_id FROM faces WHERE person_id = ?1")?;
    let rows = st.query_map(params![person_id.0], |r| r.get(0))?;
    rows.collect()
}

/// Renames `person_id` (empty / whitespace clears the name to `NULL`, trimmed, max 100 chars) and
/// reindexes FTS for all of the person's items in the same transaction (`AC-PEOPLE-6`).
pub fn rename_person(
    w: &mut Writer,
    person_id: PersonId,
    raw_name: Option<&str>,
) -> rusqlite::Result<bool> {
    let name = normalize_name(raw_name);
    let now = now_ms();
    let tx = w.conn().unchecked_transaction()?;
    let n = tx.execute(
        "UPDATE people SET name = ?2, updated_at = ?3 WHERE id = ?1 AND merged_into IS NULL",
        params![person_id.0, name, now],
    )?;
    if n == 0 {
        return Ok(false);
    }
    let assets = person_asset_ids(&tx, person_id)?;
    search::fts::reindex_all(&tx, &assets)?;
    // (the id only: the log never holds a person's name, so deleting face data leaves none)
    log_change(
        &tx,
        w.device(),
        "person",
        &person_id.0.to_string(),
        "rename",
        None,
    )?;
    tx.commit()?;
    Ok(true)
}

/// Merges `other_id` into `keep_id` in one transaction (`AC-PEOPLE-7`):
/// - moves every face of `other_id` into `keep_id` (`by_user = 1`),
/// - keeps `keep_id`'s name, or takes `other_id`'s name if `keep_id` is unnamed,
/// - sets `merged_into = keep_id` on `other_id` so it disappears immediately,
/// - returns a [`MergeUndo`] token to revert exactly this merge.
pub fn merge_people(
    w: &mut Writer,
    keep_id: PersonId,
    other_id: PersonId,
) -> rusqlite::Result<Option<MergeUndo>> {
    if keep_id == other_id {
        return Ok(None);
    }
    let now = now_ms();
    let tx = w.conn().unchecked_transaction()?;

    let keep_name: Option<String> = match tx
        .query_row(
            "SELECT name FROM people WHERE id = ?1 AND merged_into IS NULL",
            params![keep_id.0],
            |r| r.get(0),
        )
        .optional()?
    {
        Some(n) => n,
        None => return Ok(None),
    };
    let other_name: Option<String> = match tx
        .query_row(
            "SELECT name FROM people WHERE id = ?1 AND merged_into IS NULL",
            params![other_id.0],
            |r| r.get(0),
        )
        .optional()?
    {
        Some(n) => n,
        None => return Ok(None),
    };

    let mut moved_faces = Vec::new();
    let mut touched_assets: HashSet<String> = HashSet::new();
    {
        let mut st =
            tx.prepare("SELECT id, by_user, asset_id FROM faces WHERE person_id = ?1 ORDER BY id")?;
        let mut rows = st.query(params![other_id.0])?;
        while let Some(r) = rows.next()? {
            moved_faces.push((FaceId(r.get(0)?), r.get(1)?));
            touched_assets.insert(r.get(2)?);
        }
    }

    let mut removed_rejects = Vec::new();
    {
        let mut chk =
            tx.prepare_cached("DELETE FROM face_rejects WHERE face_id = ?1 AND person_id = ?2")?;
        for &(fid, _) in &moved_faces {
            if chk.execute(params![fid.0, keep_id.0])? > 0 {
                removed_rejects.push(fid);
            }
        }
    }

    tx.execute(
        "UPDATE faces SET person_id = ?1, by_user = 1 WHERE person_id = ?2",
        params![keep_id.0, other_id.0],
    )?;

    let adopted_other_name = keep_name.is_none() && other_name.is_some();
    if adopted_other_name {
        for aid in person_asset_ids(&tx, keep_id)? {
            touched_assets.insert(aid);
        }
        tx.execute(
            "UPDATE people SET name = ?2, updated_at = ?3 WHERE id = ?1",
            params![keep_id.0, other_name, now],
        )?;
    }

    tx.execute(
        "UPDATE people SET merged_into = ?2, updated_at = ?3 WHERE id = ?1",
        params![other_id.0, keep_id.0, now],
    )?;

    let mut assets: Vec<String> = touched_assets.into_iter().collect();
    assets.sort_unstable();
    search::fts::reindex_all(&tx, &assets)?;

    log_change(
        &tx,
        w.device(),
        "person",
        &other_id.0.to_string(),
        "merge",
        Some(&format!("{{\"into\":{}}}", keep_id.0)),
    )?;
    tx.commit()?;

    Ok(Some(MergeUndo {
        keep_id,
        other_id,
        adopted_other_name,
        moved_faces,
        removed_rejects,
    }))
}

/// Undoes a merge returned by [`merge_people`]: moves exactly those faces back and clears
/// `merged_into` (`AC-PEOPLE-7c`). Returns `false` if `other_id` was already purged.
pub fn undo_merge(w: &mut Writer, undo: &MergeUndo) -> rusqlite::Result<bool> {
    let now = now_ms();
    let tx = w.conn().unchecked_transaction()?;

    let cur_merged: Option<Option<i64>> = tx
        .query_row(
            "SELECT merged_into FROM people WHERE id = ?1",
            params![undo.other_id.0],
            |r| r.get(0),
        )
        .optional()?;
    if cur_merged != Some(Some(undo.keep_id.0)) {
        return Ok(false);
    }

    tx.execute(
        "UPDATE people SET merged_into = NULL, updated_at = ?2 WHERE id = ?1",
        params![undo.other_id.0, now],
    )?;

    if undo.adopted_other_name {
        tx.execute(
            "UPDATE people SET name = NULL, updated_at = ?2 WHERE id = ?1",
            params![undo.keep_id.0, now],
        )?;
    }

    let mut touched_assets: HashSet<String> = HashSet::new();
    {
        let mut mv =
            tx.prepare_cached("UPDATE faces SET person_id = ?2, by_user = ?3 WHERE id = ?1")?;
        let mut asset_q = tx.prepare_cached("SELECT asset_id FROM faces WHERE id = ?1")?;
        for &(fid, old_by_user) in &undo.moved_faces {
            mv.execute(params![fid.0, undo.other_id.0, old_by_user])?;
            if let Some(aid) = asset_q.query_row(params![fid.0], |r| r.get(0)).optional()? {
                touched_assets.insert(aid);
            }
        }
    }

    {
        let mut ins_rej = tx.prepare_cached(
            "INSERT OR IGNORE INTO face_rejects(face_id, person_id) VALUES(?1, ?2)",
        )?;
        for &fid in &undo.removed_rejects {
            ins_rej.execute(params![fid.0, undo.keep_id.0])?;
        }
    }

    if undo.adopted_other_name {
        for aid in person_asset_ids(&tx, undo.keep_id)? {
            touched_assets.insert(aid);
        }
    }
    let mut assets: Vec<String> = touched_assets.into_iter().collect();
    assets.sort_unstable();
    search::fts::reindex_all(&tx, &assets)?;

    log_change(
        &tx,
        w.device(),
        "person",
        &undo.other_id.0.to_string(),
        "undo_merge",
        None,
    )?;
    tx.commit()?;
    Ok(true)
}

/// Permanently deletes people marked `merged_into` (all of them when `person_id` is `None`, e.g.
/// at startup, or one specific person when its undo entry expires).
pub fn purge_merged(w: &mut Writer, person_id: Option<PersonId>) -> rusqlite::Result<usize> {
    let tx = w.conn().unchecked_transaction()?;
    let n = match person_id {
        Some(pid) => tx.execute(
            "DELETE FROM people WHERE id = ?1 AND merged_into IS NOT NULL",
            params![pid.0],
        )?,
        None => tx.execute("DELETE FROM people WHERE merged_into IS NOT NULL", [])?,
    };
    if n > 0 {
        let id = person_id.map_or_else(|| "*".to_string(), |p| p.0.to_string());
        log_change(&tx, w.device(), "person", &id, "purge_merged", None)?;
    }
    tx.commit()?;
    Ok(n)
}

/// Hides or unhides `person_id` and reindexes FTS (`AC-PEOPLE-8`).
pub fn set_hidden(w: &mut Writer, person_id: PersonId, hidden: bool) -> rusqlite::Result<bool> {
    let now = now_ms();
    let tx = w.conn().unchecked_transaction()?;
    let n = tx.execute(
        "UPDATE people SET hidden = ?2, updated_at = ?3 \
         WHERE id = ?1 AND merged_into IS NULL AND hidden != ?2",
        params![person_id.0, i64::from(hidden), now],
    )?;
    if n == 0 {
        return Ok(false);
    }
    let assets = person_asset_ids(&tx, person_id)?;
    search::fts::reindex_all(&tx, &assets)?;
    log_change(
        &tx,
        w.device(),
        "person",
        &person_id.0.to_string(),
        if hidden { "hide" } else { "unhide" },
        None,
    )?;
    tx.commit()?;
    Ok(true)
}

/// "Not this person" on `asset_id`: clears `person_id` on every face of `person_id` in that
/// photo and records `face_rejects` so clustering never puts those faces back in `person_id`
/// (`AC-PEOPLE-9`).
pub fn reject_photo(
    w: &mut Writer,
    person_id: PersonId,
    asset_id: &str,
) -> rusqlite::Result<Option<RejectUndo>> {
    let now = now_ms();
    let tx = w.conn().unchecked_transaction()?;

    let prev_cover_face: Option<i64> = tx
        .query_row(
            "SELECT cover_face FROM people WHERE id = ?1 AND merged_into IS NULL",
            params![person_id.0],
            |r| r.get(0),
        )
        .optional()?
        .flatten();

    let mut faces = Vec::new();
    {
        let mut st = tx.prepare(
            "SELECT id, by_user FROM faces WHERE person_id = ?1 AND asset_id = ?2 ORDER BY id",
        )?;
        let mut rows = st.query(params![person_id.0, asset_id])?;
        while let Some(r) = rows.next()? {
            faces.push((FaceId(r.get(0)?), r.get(1)?));
        }
    }
    if faces.is_empty() {
        return Ok(None);
    }

    let mut cleared_cover = None;
    {
        let mut ins_rej = tx.prepare_cached(
            "INSERT OR IGNORE INTO face_rejects(face_id, person_id) VALUES(?1, ?2)",
        )?;
        let mut clr =
            tx.prepare_cached("UPDATE faces SET person_id = NULL, by_user = 0 WHERE id = ?1")?;
        for &(fid, _) in &faces {
            ins_rej.execute(params![fid.0, person_id.0])?;
            clr.execute(params![fid.0])?;
            if prev_cover_face == Some(fid.0) {
                cleared_cover = Some(fid);
            }
        }
    }

    if cleared_cover.is_some() {
        tx.execute(
            "UPDATE people SET cover_face = NULL, updated_at = ?2 WHERE id = ?1",
            params![person_id.0, now],
        )?;
    }

    search::fts::reindex(&tx, asset_id)?;
    log_change(
        &tx,
        w.device(),
        "person",
        &person_id.0.to_string(),
        "reject_photo",
        Some(&format!("{{\"asset\":{}}}", js(asset_id))),
    )?;
    tx.commit()?;

    Ok(Some(RejectUndo {
        person_id,
        asset_id: asset_id.to_string(),
        prev_cover_face: cleared_cover,
        faces,
    }))
}

/// Undoes [`reject_photo`] (`AC-PEOPLE-9`).
pub fn undo_reject(w: &mut Writer, undo: &RejectUndo) -> rusqlite::Result<bool> {
    let now = now_ms();
    let tx = w.conn().unchecked_transaction()?;
    let exists: bool = tx.query_row(
        "SELECT EXISTS(SELECT 1 FROM people WHERE id = ?1 AND merged_into IS NULL)",
        params![undo.person_id.0],
        |r| r.get(0),
    )?;
    if !exists {
        return Ok(false);
    }

    {
        let mut del_rej =
            tx.prepare_cached("DELETE FROM face_rejects WHERE face_id = ?1 AND person_id = ?2")?;
        let mut restore = tx.prepare_cached(
            "UPDATE faces SET person_id = ?2, by_user = ?3 WHERE id = ?1 AND person_id IS NULL",
        )?;
        for &(fid, old_by_user) in &undo.faces {
            del_rej.execute(params![fid.0, undo.person_id.0])?;
            restore.execute(params![fid.0, undo.person_id.0, old_by_user])?;
        }
    }

    if let Some(cf) = undo.prev_cover_face {
        tx.execute(
            "UPDATE people SET cover_face = ?2, updated_at = ?3 \
             WHERE id = ?1 AND cover_face IS NULL",
            params![undo.person_id.0, cf.0, now],
        )?;
    }

    search::fts::reindex(&tx, &undo.asset_id)?;
    log_change(
        &tx,
        w.device(),
        "person",
        &undo.person_id.0.to_string(),
        "undo_reject_photo",
        None,
    )?;
    tx.commit()?;
    Ok(true)
}

/// "Use as Sara's photo": sets `cover_face` to `person_id`'s largest face in `asset_id` and
/// marks that face `by_user = 1` (`AC-PEOPLE-9`).
pub fn set_cover_face(
    w: &mut Writer,
    person_id: PersonId,
    asset_id: &str,
) -> rusqlite::Result<Option<FaceId>> {
    let now = now_ms();
    let tx = w.conn().unchecked_transaction()?;
    let face_id: Option<i64> = tx
        .query_row(
            "SELECT id FROM faces WHERE person_id = ?1 AND asset_id = ?2 \
             ORDER BY px DESC, score DESC, id ASC LIMIT 1",
            params![person_id.0, asset_id],
            |r| r.get(0),
        )
        .optional()?;
    let Some(fid) = face_id else {
        return Ok(None);
    };
    tx.execute("UPDATE faces SET by_user = 1 WHERE id = ?1", params![fid])?;
    let n = tx.execute(
        "UPDATE people SET cover_face = ?2, updated_at = ?3 WHERE id = ?1 AND merged_into IS NULL",
        params![person_id.0, fid, now],
    )?;
    if n == 0 {
        return Ok(None);
    }
    log_change(
        &tx,
        w.device(),
        "person",
        &person_id.0.to_string(),
        "set_cover",
        Some(&format!("{{\"face\":{fid}}}")),
    )?;
    tx.commit()?;
    Ok(Some(FaceId(fid)))
}

/// Deletes all face data (`face_rejects`, `faces`, `people`, `ml_done` job 2), reindexes FTS for
/// affected items, wipes deleted rows from both the database file (`PRAGMA secure_delete = ON` +
/// `VACUUM`) and its WAL (`PRAGMA wal_checkpoint(TRUNCATE)`), and rebuilds `search_fts` after
/// `VACUUM` so `assets.rowid` stays aligned (`AC-PEOPLE-10`, Guard 3).
pub fn delete_all_face_data(w: &mut Writer) -> rusqlite::Result<()> {
    let conn = w.conn();
    conn.pragma_update(None, "secure_delete", "ON")?;

    {
        let tx = conn.unchecked_transaction()?;
        let affected: Vec<String> = {
            let mut st = tx.prepare("SELECT DISTINCT asset_id FROM faces")?;
            let rows = st.query_map([], |r| r.get(0))?;
            rows.collect::<rusqlite::Result<Vec<_>>>()?
        };

        tx.execute("DELETE FROM face_rejects", [])?;
        tx.execute("DELETE FROM faces", [])?;
        tx.execute("DELETE FROM people", [])?;
        // (nothing of a person stays in the change log either)
        tx.execute(
            "DELETE FROM change_log WHERE entity IN ('person', 'people', 'faces', 'face')",
            [],
        )?;
        tx.execute("DELETE FROM ml_done WHERE job = ?1", params![ML_JOB_FACES])?;

        search::fts::reindex_all(&tx, &affected)?;
        log_change(&tx, w.device(), "people", "*", "delete_all", None)?;
        tx.commit()?;
    }

    // Compact and purge any residual pages/freelist from the main database file, then rebuild
    // `search_fts` in case `VACUUM` renumbered any `assets.rowid`, and truncate the WAL.
    // (a failed VACUUM, say the disk is nearly full, must not skip the checkpoint: the WAL still
    // holds the deleted rows' pages until it is truncated)
    let vacuumed = conn.execute_batch("VACUUM;");
    let rebuilt = conn
        .execute("UPDATE meta SET value = '0' WHERE key = 'fts_built'", [])
        .map(|_| ())
        .and_then(|()| search::fts::backfill(conn));
    let checkpointed = w.checkpoint();
    vacuumed?;
    rebuilt?;
    checkpointed?;
    Ok(())
}

#[cfg(test)]
#[path = "store_tests.rs"]
mod tests;
