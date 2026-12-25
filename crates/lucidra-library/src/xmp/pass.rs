// SPDX-License-Identifier: GPL-3.0-or-later
//! Background XMP sidecar sync pass (`docs/specs/tagging.md` AC-TAG-14d, AC-TAG-15, AC-TAG-17).
use std::collections::{BTreeSet, HashMap, HashSet};
use std::ffi::{OsStr, OsString};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant, UNIX_EPOCH};

use rusqlite::Connection;

use crate::categories::{self, Category};
use crate::db;
use crate::gate::Gate;
use crate::kind::{self, Kind};
use crate::pathbytes;

use super::write::Expect;
use super::{
    content_hash, is_xmp_name, read, read_bounded, sidecar_path, stem_sidecar_path, write,
};

/// Maximum DB updates buffered before flushing to `lucidra-db`.
const BATCH_SIZE: usize = 256;
/// Minimum interval between UI progress callbacks (~10 updates/s).
const PROGRESS_EVERY: Duration = Duration::from_millis(100);

/// A batch of DB changes produced by the XMP sidecar pass (applied on `lucidra-db`).
#[derive(Debug, Default)]
pub struct DbBatch {
    pub sidecar_upserts: Vec<SidecarRow>,
    pub keyword_updates: Vec<(String, Vec<String>)>,
    pub rejections: Vec<(String, Vec<&'static str>)>,
}

impl DbBatch {
    fn is_empty(&self) -> bool {
        self.sidecar_upserts.is_empty()
            && self.keyword_updates.is_empty()
            && self.rejections.is_empty()
    }

    fn len(&self) -> usize {
        self.sidecar_upserts.len() + self.keyword_updates.len() + self.rejections.len()
    }
}

/// One row for the `sidecars` table.
#[derive(Debug, Clone)]
pub struct SidecarRow {
    pub root_id: i64,
    pub rel_path: Vec<u8>,
    pub name: i64,
    pub size: i64,
    pub mtime: i64,
    pub written_hash: Option<[u8; 32]>,
}

/// Progress/completion callbacks for [`run`].
pub struct Hooks<'a> {
    pub gate: &'a Gate,
    pub cancel: &'a AtomicBool,
    pub on_progress: &'a (dyn Fn(u64, u64) + Sync),
    pub on_batch: &'a (dyn Fn(DbBatch) -> bool + Sync),
    pub on_failed: &'a (dyn Fn(i64, u64, Vec<String>) + Sync),
}

struct PhotoRow {
    root_id: i64,
    root_path: PathBuf,
    rel_path: Vec<u8>,
    rel: PathBuf,
    asset_id: String,
    width: Option<u32>,
    height: Option<u32>,
    is_screenshot: bool,
    is_selfie: bool,
    is_burst: bool,
}

#[derive(Default)]
struct AssetTags {
    model_or_user: Vec<&'static str>,
    rejected: HashSet<&'static str>,
    has_kw: bool,
}

#[derive(Clone)]
struct DbSidecar {
    size: i64,
    mtime: i64,
    written_hash: Option<[u8; 32]>,
}

#[derive(Default)]
struct DirIndex {
    xmp: HashMap<OsString, (i64, i64)>,
    stems: HashMap<OsString, u32>,
}

/// Runs one sidecar sync pass across all online smart roots in `db_dir`.
pub fn run(db_dir: PathBuf, hooks: &Hooks<'_>) {
    lucidra_core::helper::guard::lower_thread_priority();

    let Ok(conn) = db::open_reader(&db_dir) else {
        return;
    };
    let Ok(work) = load_work(&conn) else {
        return;
    };
    drop(conn);

    let total = work.photos.len() as u64;
    if total == 0 {
        return;
    }
    (hooks.on_progress)(0, total);

    let mut dir_cache: HashMap<PathBuf, Option<DirIndex>> = HashMap::new();
    let mut current_root: Option<i64> = None;
    let mut batch = DbBatch::default();
    let mut failures: HashMap<i64, (u64, Vec<String>)> = HashMap::new();
    let mut last_progress = Instant::now();

    for (idx, photo) in work.photos.iter().enumerate() {
        if hooks.cancel.load(Ordering::Relaxed) {
            break;
        }
        hooks.gate.wait(hooks.cancel);
        if hooks.cancel.load(Ordering::Relaxed) {
            break;
        }

        if current_root != Some(photo.root_id) {
            dir_cache.clear();
            current_root = Some(photo.root_id);
        }

        let wrote = process_photo(
            photo,
            work.tags.get(&photo.asset_id),
            work.sidecars.get(&(photo.root_id, photo.rel_path.clone())),
            &mut dir_cache,
            &mut batch,
            &mut failures,
        );

        // A sidecar written is recorded with its write, never in a later batch a cancel could drop
        // (the next pass would read our own file as another app's edit and reject categories).
        if wrote || batch.len() >= BATCH_SIZE {
            let send = std::mem::take(&mut batch);
            if !(hooks.on_batch)(send) {
                break;
            }
        }

        let done = idx as u64 + 1;
        if done == total || last_progress.elapsed() >= PROGRESS_EVERY {
            (hooks.on_progress)(done, total);
            last_progress = Instant::now();
        }
    }

    if !batch.is_empty() && !hooks.cancel.load(Ordering::Relaxed) {
        let _ = (hooks.on_batch)(batch);
    }

    for (root_id, (count, details)) in failures {
        if count > 0 {
            (hooks.on_failed)(root_id, count, details);
        }
    }
}

struct Work {
    photos: Vec<PhotoRow>,
    tags: HashMap<String, AssetTags>,
    sidecars: HashMap<(i64, Vec<u8>), [Option<DbSidecar>; 2]>,
}

fn load_work(conn: &Connection) -> rusqlite::Result<Work> {
    let mut roots: HashMap<i64, PathBuf> = HashMap::new();
    {
        let mut st = conn.prepare("SELECT id, path FROM roots WHERE enabled = 1 AND smart = 1")?;
        let mut rows = st.query([])?;
        while let Some(r) = rows.next()? {
            let id: i64 = r.get(0)?;
            let path = pathbytes::from_bytes(&r.get::<_, Vec<u8>>(1)?);
            if path.is_dir() {
                roots.insert(id, path);
            }
        }
    }

    let mut photos = Vec::new();
    if !roots.is_empty() {
        let mut st = conn.prepare(
            "SELECT p.root_id, p.rel_path, a.id, a.width, a.height, \
             coalesce(a.is_screenshot, 0), coalesce(a.is_selfie, 0), a.burst_id IS NOT NULL \
             FROM asset_paths p \
             JOIN assets a ON a.id = p.asset_id \
             WHERE a.kind = 'image' \
             ORDER BY p.root_id, p.rel_path",
        )?;
        let mut rows = st.query([])?;
        while let Some(r) = rows.next()? {
            let root_id: i64 = r.get(0)?;
            let Some(root_path) = roots.get(&root_id) else {
                continue;
            };
            let rel_path: Vec<u8> = r.get(1)?;
            let rel = pathbytes::from_bytes(&rel_path);
            photos.push(PhotoRow {
                root_id,
                root_path: root_path.clone(),
                rel_path,
                rel,
                asset_id: r.get(2)?,
                width: r.get(3)?,
                height: r.get(4)?,
                is_screenshot: r.get::<_, i64>(5)? != 0,
                is_selfie: r.get::<_, i64>(6)? != 0,
                is_burst: r.get::<_, i64>(7)? != 0,
            });
        }
    }

    let mut tags_map: HashMap<String, AssetTags> = HashMap::new();
    {
        let mut st = conn.prepare("SELECT asset_id, tag, source, rejected FROM tags")?;
        let mut rows = st.query([])?;
        while let Some(r) = rows.next()? {
            let asset_id: String = r.get(0)?;
            let tag = r.get_ref(1)?.as_str()?;
            let source: i64 = r.get(2)?;
            let rejected: i64 = r.get(3)?;
            let entry = tags_map.entry(asset_id).or_default();
            if tag.starts_with("kw:") {
                if source == 3 && rejected == 0 {
                    entry.has_kw = true;
                }
            } else if let Some(cat) = categories::by_id(tag) {
                if rejected != 0 {
                    entry.rejected.insert(cat.id);
                } else if matches!(source, 1 | 2) && !entry.model_or_user.contains(&cat.id) {
                    entry.model_or_user.push(cat.id);
                }
            }
        }
    }

    let mut sidecars_map: HashMap<(i64, Vec<u8>), [Option<DbSidecar>; 2]> = HashMap::new();
    {
        let mut st = conn
            .prepare("SELECT root_id, rel_path, name, size, mtime, written_hash FROM sidecars")?;
        let mut rows = st.query([])?;
        while let Some(r) = rows.next()? {
            let root_id: i64 = r.get(0)?;
            let rel_path: Vec<u8> = r.get(1)?;
            let name: i64 = r.get(2)?;
            let idx = match name {
                0 => 0usize,
                1 => 1usize,
                _ => continue,
            };
            let hash_blob: Option<Vec<u8>> = r.get(5)?;
            let written_hash = hash_blob.and_then(|b| b.try_into().ok());
            let entry = sidecars_map
                .entry((root_id, rel_path))
                .or_insert([None, None]);
            entry[idx] = Some(DbSidecar {
                size: r.get(3)?,
                mtime: r.get(4)?,
                written_hash,
            });
        }
    }

    Ok(Work {
        photos,
        tags: tags_map,
        sidecars: sidecars_map,
    })
}

fn process_photo(
    photo: &PhotoRow,
    asset_tags: Option<&AssetTags>,
    db_entry: Option<&[Option<DbSidecar>; 2]>,
    dir_cache: &mut HashMap<PathBuf, Option<DirIndex>>,
    batch: &mut DbBatch,
    failures: &mut HashMap<i64, (u64, Vec<String>)>,
) -> bool {
    let full_photo = photo.root_path.join(&photo.rel);
    let Some(parent) = full_photo.parent() else {
        return false;
    };
    if !dir_cache.contains_key(parent) {
        // An unreadable folder (unplugged, no permission) is not "no sidecars": skip its photos
        // and report it once, so nothing is written there on a wrong picture of the folder.
        let scanned = scan_dir(parent);
        if let Err(e) = &scanned {
            record_failure(failures, photo.root_id, parent, &e.to_string());
        }
        dir_cache.insert(parent.to_path_buf(), scanned.ok());
    }
    let Some(dir_idx) = dir_cache.get(parent).and_then(Option::as_ref) else {
        return false;
    };

    let xmp0_path = sidecar_path(&full_photo);
    let xmp0_name = xmp0_path.file_name().map(norm_os_key);
    let disk_0 = xmp0_name.as_ref().and_then(|k| dir_idx.xmp.get(k).copied());

    let xmp1_path = stem_sidecar_path(&full_photo);
    let stem_unique = full_photo
        .file_stem()
        .is_some_and(|s| dir_idx.stems.get(&norm_os_key(s)).copied() == Some(1));
    let disk_1 = if stem_unique {
        xmp1_path
            .as_ref()
            .and_then(|p| p.file_name())
            .and_then(|n| dir_idx.xmp.get(&norm_os_key(n)).copied())
    } else {
        None
    };

    let db_0 = db_entry.and_then(|e| e[0].as_ref());
    let db_1 = db_entry.and_then(|e| e[1].as_ref());

    let mut active = active_categories(photo, asset_tags);
    let mut kw_set: Option<BTreeSet<String>> = None;

    let mut read_1_needed =
        disk_1.is_some_and(|(sz, mt)| db_1.is_none_or(|d| d.size != sz || d.mtime != mt));

    // Check sidecar 0 (`photo.ext.xmp`)
    let mut disk0_state: Option<(Vec<u8>, [u8; 32], bool, bool)> = None;
    let mut disk0_parse_failed = false;

    if let Some((sz0, mt0)) = disk_0 {
        let need_read_0 =
            db_0.is_none_or(|d| d.size != sz0 || d.mtime != mt0 || d.written_hash.is_none());
        if need_read_0 {
            match read_bounded(&xmp0_path) {
                Ok(bytes) => {
                    let hash = content_hash(&bytes);
                    match read::parse(&bytes) {
                        Ok(parsed) => {
                            let nyra_wrote = db_0.and_then(|d| d.written_hash).is_some();
                            let edited =
                                db_0.and_then(|d| d.written_hash).is_some_and(|h| h != hash);
                            let first_sight = !nyra_wrote;
                            if edited || first_sight {
                                let active_ids: Vec<&str> = active.iter().map(|c| c.id).collect();
                                let imp = read::interpret(&parsed, edited, &active_ids);
                                if !imp.rejected_categories.is_empty() {
                                    active.retain(|c| !imp.rejected_categories.contains(&c.id));
                                    batch
                                        .rejections
                                        .push((photo.asset_id.clone(), imp.rejected_categories));
                                }
                                let set = kw_set.get_or_insert_with(BTreeSet::new);
                                set.extend(imp.keywords);
                                if disk_1.is_some() {
                                    read_1_needed = true;
                                }
                            }
                            disk0_state = Some((bytes, hash, edited, first_sight));
                        }
                        Err(err) => {
                            disk0_parse_failed = true;
                            record_failure(failures, photo.root_id, &xmp0_path, &err.to_string());
                        }
                    }
                }
                Err(err) => {
                    disk0_parse_failed = true;
                    record_failure(failures, photo.root_id, &xmp0_path, &err.to_string());
                }
            }
        }
    }

    // Check sidecar 1 (`photo.xmp`, read-only fallback on unique stem)
    if read_1_needed
        && let Some(p1) = &xmp1_path
        && let Some((sz1, mt1)) = disk_1
    {
        match read_bounded(p1) {
            Ok(bytes) => match read::parse(&bytes) {
                Ok(parsed) => {
                    let imp = read::interpret(&parsed, false, &[]);
                    let set = kw_set.get_or_insert_with(BTreeSet::new);
                    set.extend(imp.keywords);
                    if db_1.is_none_or(|d| d.size != sz1 || d.mtime != mt1) {
                        batch.sidecar_upserts.push(SidecarRow {
                            root_id: photo.root_id,
                            rel_path: photo.rel_path.clone(),
                            name: 1,
                            size: sz1,
                            mtime: mt1,
                            written_hash: None,
                        });
                    }
                }
                Err(err) => {
                    record_failure(failures, photo.root_id, p1, &err.to_string());
                }
            },
            Err(err) => {
                record_failure(failures, photo.root_id, p1, &err.to_string());
            }
        }
    }

    if let Some(set) = kw_set {
        let kws: Vec<String> = set.into_iter().collect();
        if !kws.is_empty() || asset_tags.is_some_and(|t| t.has_kw) {
            batch.keyword_updates.push((photo.asset_id.clone(), kws));
        }
    }

    if disk0_parse_failed {
        return false;
    }

    let mut wrote = false;
    let active_en: Vec<&str> = active.iter().map(|c| c.en).collect();
    if let Some((existing_bytes, disk_hash, _edited, _first_sight)) = disk0_state {
        let known_leaves = keyword_leaves();
        let Ok(new_bytes) =
            write::rewrite_existing(&existing_bytes, &photo.asset_id, &active_en, &known_leaves)
        else {
            return false;
        };
        let new_hash = content_hash(&new_bytes);
        if new_hash != disk_hash {
            match write_and_stat(&xmp0_path, &new_bytes, Expect::Hash(disk_hash)) {
                Ok((size, mtime)) => {
                    wrote = true;
                    batch.sidecar_upserts.push(SidecarRow {
                        root_id: photo.root_id,
                        rel_path: photo.rel_path.clone(),
                        name: 0,
                        size,
                        mtime,
                        written_hash: Some(new_hash),
                    })
                }
                // Edited by another app since we read it: not ours to overwrite; the next pass
                // sees the new size/mtime and merges it.
                Err(e) if write::is_changed(&e) => {}
                Err(e) => record_failure(failures, photo.root_id, &xmp0_path, &e.to_string()),
            }
        } else if let Some((sz0, mt0)) = disk_0 {
            batch.sidecar_upserts.push(SidecarRow {
                root_id: photo.root_id,
                rel_path: photo.rel_path.clone(),
                name: 0,
                size: sz0,
                mtime: mt0,
                written_hash: Some(disk_hash),
            });
        }
    } else if disk_0.is_none() && !active_en.is_empty() {
        let new_bytes = write::render_new(&photo.asset_id, &active_en);
        let new_hash = content_hash(&new_bytes);
        match write_and_stat(&xmp0_path, &new_bytes, Expect::Absent) {
            Ok((size, mtime)) => {
                wrote = true;
                batch.sidecar_upserts.push(SidecarRow {
                    root_id: photo.root_id,
                    rel_path: photo.rel_path.clone(),
                    name: 0,
                    size,
                    mtime,
                    written_hash: Some(new_hash),
                })
            }
            // Another app created it meanwhile: leave it, the next pass reads it.
            Err(e) if write::is_changed(&e) => {}
            Err(e) => record_failure(failures, photo.root_id, &xmp0_path, &e.to_string()),
        }
    }
    wrote
}

/// The names a rewrite may take out of a sidecar's keywords: the categories Nyra can have written.
fn keyword_leaves() -> Vec<&'static str> {
    categories::ALL
        .iter()
        .filter(|c| c.source != categories::Source::Query)
        .map(|c| c.en)
        .collect()
}

fn active_categories(photo: &PhotoRow, asset_tags: Option<&AssetTags>) -> Vec<&'static Category> {
    let mut out = categories::rule_categories_for(
        Kind::Image,
        photo.width.zip(photo.height),
        photo.is_screenshot,
        photo.is_selfie,
        photo.is_burst,
    );
    if let Some(t) = asset_tags {
        for &id in &t.model_or_user {
            if let Some(cat) = categories::by_id(id)
                && !out.iter().any(|c| c.id == cat.id)
            {
                out.push(cat);
            }
        }
        out.retain(|c| !t.rejected.contains(c.id));
    }
    out
}

fn write_and_stat(
    sidecar_path: &Path,
    bytes: &[u8],
    expect: Expect,
) -> std::io::Result<(i64, i64)> {
    write::write_atomic_sidecar(sidecar_path, bytes, expect)?;
    let meta = fs::metadata(sidecar_path)?;
    let mtime = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_millis() as i64);
    Ok((meta.len() as i64, mtime))
}

fn scan_dir(dir: &Path) -> std::io::Result<DirIndex> {
    let mut idx = DirIndex::default();
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let Ok(ft) = entry.file_type() else { continue };
        if !ft.is_file() {
            continue;
        }
        let name = entry.file_name();
        if is_xmp_name(&name) {
            if let Ok(meta) = entry.metadata() {
                let mtime = meta
                    .modified()
                    .ok()
                    .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                    .map_or(0, |d| d.as_millis() as i64);
                idx.xmp
                    .insert(norm_os_key(&name), (meta.len() as i64, mtime));
            }
            continue;
        }
        let path = entry.path();
        if kind::by_extension(&path).is_some()
            && let Some(stem) = path.file_stem()
        {
            *idx.stems.entry(norm_os_key(stem)).or_insert(0) += 1;
        }
    }
    Ok(idx)
}

fn norm_os_key(s: &OsStr) -> OsString {
    #[cfg(windows)]
    {
        OsString::from(s.to_string_lossy().to_lowercase())
    }
    #[cfg(not(windows))]
    {
        s.to_os_string()
    }
}

fn record_failure(
    failures: &mut HashMap<i64, (u64, Vec<String>)>,
    root_id: i64,
    path: &Path,
    err: &str,
) {
    let entry = failures.entry(root_id).or_insert((0, Vec::new()));
    entry.0 += 1;
    if entry.1.len() < 20 {
        entry.1.push(format!("{}: {err}", path.display()));
    }
}

#[cfg(test)]
mod keyword_tests {
    /// A rewrite takes Nyra's own keywords out of a sidecar: a user's "Square" or "4K" is not one.
    #[test]
    fn ac_cat_3_shape_categories_are_never_sidecar_keywords() {
        let leaves = super::keyword_leaves();
        for name in ["4K", "8K", "Square", "Vertical", "Desktop wallpapers"] {
            assert!(!leaves.contains(&name), "{name}");
        }
        assert!(leaves.contains(&"Ultrawide") && leaves.contains(&"Cat"));
    }
}
