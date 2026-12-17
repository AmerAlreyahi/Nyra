// SPDX-License-Identifier: GPL-3.0-or-later
//! Burst detection (`docs/specs/tagging.md` AC-TAG-1b): name-based (`_BURST\d+|BURST\d{3,}`) and
//! timestamp-based (`>= 3` photos with the same camera within `<= 500` ms consecutive gap).
use std::collections::{HashMap, HashSet};
use std::path::Path;

use rusqlite::{Connection, params};

use crate::db::{self, Row};
use crate::ident::{self, Id};
use crate::kind::Kind;
use crate::pathbytes;

/// Maximum consecutive gap (ms) for camera+timestamp bursts.
pub const GAP_MS: i64 = 500;
/// Window padding (seconds) around batch timestamps when querying candidate photos.
const WINDOW_PAD_S: i64 = 2;

/// One photo considered for burst grouping.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Shot {
    pub id: Id,
    pub root_id: i64,
    pub dir: String,
    pub file_name: String,
    pub camera: Option<String>,
    pub taken_ms: Option<i64>,
}

/// If `file_name` matches `_BURST\d+` or `BURST\d{3,}` (case-insensitive), returns the name prefix
/// before the burst marker.
pub fn burst_name_prefix(file_name: &str) -> Option<&str> {
    let low = file_name.to_ascii_lowercase();
    let bytes = low.as_bytes();
    let mut start = 0usize;
    while let Some(rel) = low[start..].find("burst") {
        let pos = start + rel;
        let after = &bytes[pos + 5..];
        let digits = after.iter().take_while(|b| b.is_ascii_digit()).count();
        if pos > 0 && bytes[pos - 1] == b'_' && digits >= 1 {
            return Some(&file_name[..pos - 1]);
        }
        if digits >= 3 {
            return Some(&file_name[..pos]);
        }
        start = pos + 5;
    }
    None
}

/// Pure burst grouping on `shots`: returns `(shot.id, burst_id)` for every input shot.
///
/// - Name-based bursts (`_BURST\d+|BURST\d{3,}`): grouped by `(root_id, dir, prefix)`; `>= 2`
///   shots form a burst whose `burst_id` is the first shot's `id` (by file name, then id).
/// - Camera-time bursts: `>= 3` remaining shots with the same `camera` whose consecutive
///   `taken_ms` differ by `<= 500` ms; `burst_id` is the first shot's `id` (by `taken_ms`, then id).
pub fn group(shots: &[Shot]) -> Vec<(Id, Option<Id>)> {
    let mut assigned: HashMap<Id, Option<Id>> = HashMap::with_capacity(shots.len());
    let mut named: HashMap<(i64, &str, &str), Vec<&Shot>> = HashMap::new();
    let mut by_cam: HashMap<&str, Vec<&Shot>> = HashMap::new();

    for s in shots {
        assigned.entry(s.id).or_insert(None);
        if let Some(prefix) = burst_name_prefix(&s.file_name) {
            named
                .entry((s.root_id, s.dir.as_str(), prefix))
                .or_default()
                .push(s);
        } else if let (Some(cam), Some(_)) = (s.camera.as_deref(), s.taken_ms) {
            by_cam.entry(cam).or_default().push(s);
        }
    }

    for (_, mut list) in named {
        if list.len() < 2 {
            continue;
        }
        list.sort_by(|a, b| a.file_name.cmp(&b.file_name).then_with(|| a.id.cmp(&b.id)));
        let burst_id = list[0].id;
        for s in list {
            assigned.insert(s.id, Some(burst_id));
        }
    }

    for (_, mut list) in by_cam {
        list.sort_by(|a, b| {
            a.taken_ms
                .unwrap_or(0)
                .cmp(&b.taken_ms.unwrap_or(0))
                .then_with(|| a.id.cmp(&b.id))
        });
        assign_time_runs(&list, &mut assigned);
    }

    shots
        .iter()
        .map(|s| (s.id, assigned.get(&s.id).copied().flatten()))
        .collect()
}

fn assign_time_runs(sorted: &[&Shot], assigned: &mut HashMap<Id, Option<Id>>) {
    let mut run_start = 0usize;
    while run_start < sorted.len() {
        let mut run_end = run_start + 1;
        while run_end < sorted.len() {
            let prev = sorted[run_end - 1].taken_ms.unwrap_or(0);
            let next = sorted[run_end].taken_ms.unwrap_or(0);
            if next - prev <= GAP_MS {
                run_end += 1;
            } else {
                break;
            }
        }
        if run_end - run_start >= 3 {
            let burst_id = sorted[run_start].id;
            for s in &sorted[run_start..run_end] {
                assigned.insert(s.id, Some(burst_id));
            }
        }
        run_start = run_end;
    }
}

/// Computes and updates `assets.burst_id` for the cameras/windows and burst-named prefixes touched
/// by `rows`. Returns the asset ids (hex) whose `burst_id` changed so the caller can reindex FTS.
pub fn update(tx: &Connection, rows: &[Row]) -> rusqlite::Result<Vec<String>> {
    let mut named_prefixes: HashSet<(i64, std::path::PathBuf, String)> = HashSet::new();
    let mut cam_times: HashMap<String, Vec<i64>> = HashMap::new();

    for row in rows {
        let (Row::Put {
            root, rel, facts, ..
        }
        | Row::Rejoin {
            root, rel, facts, ..
        }) = row
        else {
            continue;
        };
        if facts.kind != Kind::Image {
            continue;
        }
        let file_name = rel
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        if let Some(prefix) = burst_name_prefix(&file_name) {
            let parent = rel.parent().unwrap_or(Path::new("")).to_path_buf();
            named_prefixes.insert((*root, parent, prefix.to_string()));
        } else if let (Some(cam), Some(taken)) = (&facts.camera, facts.taken_at) {
            cam_times.entry(cam.clone()).or_default().push(taken);
        }
    }

    if named_prefixes.is_empty() && cam_times.is_empty() {
        return Ok(Vec::new());
    }

    let mut changed = Vec::new();
    let mut named_ids: HashSet<Id> = HashSet::new();

    // 1. Name-based bursts in the touched (root, dir, prefix) buckets
    for (root_id, parent, prefix) in &named_prefixes {
        let lo_rel = if parent.as_os_str().is_empty() {
            pathbytes::to_bytes(Path::new(prefix))
        } else {
            pathbytes::to_bytes(&parent.join(prefix))
        };
        let mut hi_rel = lo_rel.clone();
        while let Some(last) = hi_rel.pop() {
            if last < 0xFF {
                hi_rel.push(last + 1);
                break;
            }
        }
        let mut st = tx.prepare_cached(
            "SELECT a.id, p.rel_path, a.burst_id \
             FROM asset_paths p JOIN assets a ON a.id = p.asset_id \
             WHERE p.root_id = ?1 AND a.kind = 'image' \
             AND p.rel_path >= ?2 AND p.rel_path < ?3",
        )?;
        let mut shots = Vec::new();
        let mut old_bursts: HashMap<Id, Option<String>> = HashMap::new();
        let mut q = st.query(params![root_id, lo_rel, hi_rel])?;
        while let Some(r) = q.next()? {
            let Some(id) = ident::parse(r.get_ref(0)?.as_str()?) else {
                continue;
            };
            let rel_path = pathbytes::from_bytes(r.get_ref(1)?.as_blob()?);
            if rel_path.parent().unwrap_or(Path::new("")) != parent.as_path() {
                continue;
            }
            let fname = rel_path
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            if burst_name_prefix(&fname) != Some(prefix.as_str()) {
                continue;
            }
            let old: Option<String> = r.get(2)?;
            old_bursts.insert(id, old);
            named_ids.insert(id);
            shots.push(Shot {
                id,
                root_id: *root_id,
                dir: String::new(),
                file_name: fname,
                camera: None,
                taken_ms: None,
            });
        }
        apply_updates(tx, &shots, &old_bursts, &mut changed)?;
    }

    // 2. Camera + timestamp bursts (indexed range query per merged ±2 s window)
    let mut win_st = tx.prepare_cached(
        "SELECT id, taken_at, taken_sub_ms, burst_id \
         FROM assets \
         WHERE kind = 'image' AND camera_model = ?1 AND taken_at BETWEEN ?2 AND ?3",
    )?;
    let mut bid_st = tx.prepare_cached(
        "SELECT id, taken_at, taken_sub_ms, burst_id \
         FROM assets \
         WHERE burst_id = ?1",
    )?;
    for (cam, mut times) in cam_times {
        times.sort_unstable();
        let windows = merge_windows(&times, WINDOW_PAD_S);
        for (lo, hi) in windows {
            let mut shots = Vec::new();
            let mut old_bursts: HashMap<Id, Option<String>> = HashMap::new();
            let mut seen_ids: HashSet<Id> = HashSet::new();
            let mut extra_bids: HashSet<String> = HashSet::new();
            let mut push_row = |r: &rusqlite::Row<'_>| -> rusqlite::Result<()> {
                let Some(id) = ident::parse(r.get_ref(0)?.as_str()?) else {
                    return Ok(());
                };
                if named_ids.contains(&id) || !seen_ids.insert(id) {
                    return Ok(());
                }
                let taken_s: i64 = r.get(1)?;
                let sub_ms: i64 = r.get::<_, Option<i64>>(2)?.unwrap_or(0);
                let old: Option<String> = r.get(3)?;
                if let Some(b) = &old {
                    extra_bids.insert(b.clone());
                }
                old_bursts.insert(id, old);
                shots.push(Shot {
                    id,
                    root_id: 0,
                    dir: String::new(),
                    file_name: String::new(),
                    camera: Some(cam.clone()),
                    taken_ms: Some(taken_s * 1000 + sub_ms),
                });
                Ok(())
            };
            let mut q = win_st.query(params![cam, lo, hi])?;
            while let Some(r) = q.next()? {
                push_row(r)?;
            }
            if shots.len() < 3 && extra_bids.is_empty() {
                continue;
            }
            if !extra_bids.is_empty() {
                let bids: Vec<String> = extra_bids.into_iter().collect();
                for bid in bids {
                    let mut q2 = bid_st.query(params![bid])?;
                    while let Some(r) = q2.next()? {
                        let Some(id) = ident::parse(r.get_ref(0)?.as_str()?) else {
                            continue;
                        };
                        if named_ids.contains(&id) || !seen_ids.insert(id) {
                            continue;
                        }
                        let Some(taken_s) = r.get::<_, Option<i64>>(1)? else {
                            continue;
                        };
                        let sub_ms: i64 = r.get::<_, Option<i64>>(2)?.unwrap_or(0);
                        let old: Option<String> = r.get(3)?;
                        old_bursts.insert(id, old);
                        shots.push(Shot {
                            id,
                            root_id: 0,
                            dir: String::new(),
                            file_name: String::new(),
                            camera: Some(cam.clone()),
                            taken_ms: Some(taken_s * 1000 + sub_ms),
                        });
                    }
                }
            }
            apply_updates(tx, &shots, &old_bursts, &mut changed)?;
        }
    }

    changed.sort_unstable();
    changed.dedup();
    Ok(changed)
}

fn merge_windows(sorted_times: &[i64], pad: i64) -> Vec<(i64, i64)> {
    let mut windows: Vec<(i64, i64)> = Vec::new();
    for &t in sorted_times {
        let lo = t.saturating_sub(pad);
        let hi = t.saturating_add(pad);
        if let Some(last) = windows.last_mut()
            && lo <= last.1
        {
            last.1 = last.1.max(hi);
        } else {
            windows.push((lo, hi));
        }
    }
    windows
}

fn apply_updates(
    tx: &Connection,
    shots: &[Shot],
    old_bursts: &HashMap<Id, Option<String>>,
    changed: &mut Vec<String>,
) -> rusqlite::Result<()> {
    if shots.is_empty() {
        return Ok(());
    }
    let grouped = group(shots);
    let mut upd = tx.prepare_cached("UPDATE assets SET burst_id = ?2 WHERE id = ?1")?;
    for (id, new_burst) in grouped {
        let new_hex = new_burst.map(|b| db::item_key(&b));
        let old_hex = old_bursts.get(&id).and_then(|o| o.as_deref());
        if new_hex.as_deref() != old_hex {
            let id_hex = db::item_key(&id);
            upd.execute(params![id_hex, new_hex])?;
            changed.push(id_hex);
        }
    }
    Ok(())
}

#[cfg(test)]
#[path = "bursts_tests.rs"]
mod tests;
