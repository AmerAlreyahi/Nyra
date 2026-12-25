// SPDX-License-Identifier: GPL-3.0-or-later
//! Missing, not deleted (ADR 0024 §6-7): a path that is gone moves to `gone_paths`, an item left
//! with no live path is marked missing and hidden, and only [`purge`] (30 days later, or the
//! user's "Forget") deletes items. Nothing else in the library deletes from `assets`: the source
//! guard fails the gate if it does.
use std::path::PathBuf;

use rusqlite::{Connection, params};

use crate::db::{log_change, now_ms};
use crate::search;

/// How long an item stays in the catalog after its last file went (the grace period).
pub const GRACE_MS: i64 = 30 * 24 * 60 * 60 * 1000;

/// What a finished scan of a root saw (what [`sweep`] needs to know to trust it).
#[derive(Debug, Clone, Default)]
pub struct ScanEnd {
    /// Media files the walk found.
    pub found: u64,
    /// The volume the root's folder is on now ([`filekey::volume`]).
    pub volume: Option<Vec<u8>>,
    /// Folders (relative to the root, `""` for the root itself) the walk could not list in full:
    /// what is under them was not looked at, so nothing under them is swept.
    pub unreadable: Vec<PathBuf>,
    /// The paths (relative to the root, without extension) with a film's note beside them.
    pub notes: Vec<PathBuf>,
}

/// How a sweep ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Swept {
    /// The paths this many paths were gone and are now missing.
    Gone(usize),
    /// The scan found nothing where there were files, and the root's volume is not the one
    /// recorded: an unmounted drive's empty mount point. Nothing was swept; the root is offline.
    Offline,
}

/// After a complete scan of root `id`: the paths it did not see are gone, the items nothing keeps
/// are missing, the old missing go for good. `temp.seen` holds what the scan saw.
pub(crate) fn sweep(
    conn: &Connection,
    device: &str,
    id: i64,
    end: &ScanEnd,
    now: i64,
) -> rusqlite::Result<Swept> {
    let had: bool = conn.query_row(
        "SELECT EXISTS(SELECT 1 FROM asset_paths WHERE root_id = ?1)",
        params![id],
        |r| r.get(0),
    )?;
    let recorded: Option<Vec<u8>> =
        conn.query_row("SELECT volume FROM roots WHERE id = ?1", params![id], |r| {
            r.get(0)
        })?;
    if end.found == 0 && had && recorded != end.volume {
        conn.execute("DELETE FROM temp.seen WHERE root = ?1", params![id])?;
        return Ok(Swept::Offline);
    }
    // what was not looked at counts as seen
    for dir in &end.unreadable {
        let rel = crate::pathbytes::to_bytes(dir);
        let (lo, hi) = subtree(&rel);
        conn.execute(
            "INSERT OR IGNORE INTO temp.seen(root, rel) SELECT root_id, rel_path FROM asset_paths \
             WHERE root_id = ?1 AND rel_path >= ?2 AND (?3 IS NULL OR rel_path < ?3)",
            params![id, lo, hi],
        )?;
    }
    let gone = retire(conn, device, UNSEEN, id, now)?;
    conn.execute("DELETE FROM temp.seen WHERE root = ?1", params![id])?;
    if end.found > 0 {
        conn.execute(
            "UPDATE roots SET volume = ?2 WHERE id = ?1",
            params![id, end.volume],
        )?;
    }
    purge(conn, device, now)?;
    Ok(Swept::Gone(gone))
}

/// The paths of root `?1` that the running scan did not see.
const UNSEEN: &str = "root_id = ?1 AND NOT EXISTS (SELECT 1 FROM temp.seen s \
                      WHERE s.root = asset_paths.root_id AND s.rel = asset_paths.rel_path)";

/// The key range of everything under folder `rel` (`rel` empty: everything): from `rel/` up to,
/// not including, the next byte after the separator.
fn subtree(rel: &[u8]) -> (Vec<u8>, Option<Vec<u8>>) {
    if rel.is_empty() {
        return (Vec::new(), None);
    }
    #[cfg(windows)]
    let sep: &[u8] = &[b'\\', 0]; // (UTF-16 little-endian; the next unit after `\` is `]`)
    #[cfg(windows)]
    let next: &[u8] = &[b']', 0];
    #[cfg(not(windows))]
    let sep: &[u8] = b"/";
    #[cfg(not(windows))]
    let next: &[u8] = b"0";
    let mut lo = rel.to_vec();
    lo.extend_from_slice(sep);
    let mut hi = rel.to_vec();
    hi.extend_from_slice(next);
    (lo, Some(hi))
}

/// Moves the paths of root `?1` where `cond` holds to `gone_paths` and marks the items left with
/// no live path as missing. Returns how many paths moved.
pub(crate) fn retire(
    conn: &Connection,
    device: &str,
    cond: &str,
    root: i64,
    now: i64,
) -> rusqlite::Result<usize> {
    let touched: Vec<String> = conn
        .prepare(&format!(
            "SELECT DISTINCT asset_id FROM asset_paths WHERE {cond}"
        ))?
        .query_map(params![root], |r| r.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    if touched.is_empty() {
        return Ok(0);
    }
    conn.execute(
        &format!(
            "INSERT INTO change_log(entity, entity_id, op, payload, ts, device_id) \
             SELECT 'asset_path', asset_id, 'delete', NULL, ?2, ?3 FROM asset_paths \
             WHERE {cond}"
        ),
        params![root, now, device],
    )?;
    conn.execute(
        &format!(
            "INSERT OR REPLACE INTO gone_paths(root_id, rel_path, asset_id, mtime, size, file_key, \
             gone_at) SELECT root_id, rel_path, asset_id, mtime, size, file_key, ?2 \
             FROM asset_paths WHERE {cond}"
        ),
        params![root, now],
    )?;
    let gone = conn.execute(
        &format!("DELETE FROM asset_paths WHERE {cond}"),
        params![root],
    )?;
    let mut mark = conn.prepare_cached(
        "UPDATE assets SET missing_since = ?2 WHERE id = ?1 AND missing_since IS NULL \
         AND NOT EXISTS (SELECT 1 FROM asset_paths p WHERE p.asset_id = assets.id)",
    )?;
    for id in &touched {
        if mark.execute(params![id, now])? > 0 {
            log_change(conn, device, "asset", id, "missing", None)?;
        }
    }
    search::fts::reindex_all(conn, &touched)?;
    Ok(gone)
}

/// Deletes the items that have been missing for the grace period, and the gone paths older than
/// it; everything that hangs off an item goes with it (`ON DELETE CASCADE`). Returns how many
/// items. Runs at the end of a sweep, never on a timer.
pub(crate) fn purge(conn: &Connection, device: &str, now: i64) -> rusqlite::Result<usize> {
    purge_before(conn, device, now.saturating_sub(GRACE_MS))
}

/// The items Nyra's Trash keeps (a subquery of their ids): neither purged nor forgotten, and their
/// gone paths stay, so a restore finds the item. The one copy (a source guard fails a second).
pub(crate) const KEPT_BY_TRASH: &str = "SELECT asset_id FROM trash WHERE asset_id IS NOT NULL";

fn purge_before(conn: &Connection, device: &str, before: i64) -> rusqlite::Result<usize> {
    let old: Vec<String> = conn
        .prepare_cached(&format!(
            "SELECT id FROM assets WHERE missing_since IS NOT NULL AND missing_since <= ?1 \
                 AND id NOT IN ({KEPT_BY_TRASH})"
        ))?
        .query_map(params![before], |r| r.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    for id in &old {
        log_change(conn, device, "asset", id, "purge", None)?;
        conn.prepare_cached("DELETE FROM assets WHERE id = ?1")?
            .execute(params![id])?;
    }
    // (the old paths of an item Nyra's Trash still keeps stay: restoring finds its item by them)
    conn.prepare_cached(&format!(
        "DELETE FROM gone_paths WHERE gone_at <= ?1 AND asset_id NOT IN ({KEPT_BY_TRASH})"
    ))?
    .execute(params![before])?;
    Ok(old.len())
}

/// "Forget": deletes every missing item now (the user's action, never a timer). Returns how many.
pub(crate) fn forget_missing(conn: &Connection, device: &str) -> rusqlite::Result<usize> {
    purge_before(conn, device, now_ms())
}
