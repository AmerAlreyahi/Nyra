// SPDX-License-Identifier: GPL-3.0-or-later
//! What the catalog knows of both sides, and what the disk says now.
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

use lucidra_core::remote::{self, Source};
use rusqlite::Connection;

use super::{Item, Sum};
use crate::pathbytes;

/// Files hashed, sent or fetched at once.
pub(super) const HANDS: usize = 4;

/// A file of the library's own.
#[derive(Debug, Clone)]
pub(super) struct Local {
    pub path: PathBuf,
    pub size: u64,
    pub taken: Option<i64>,
    pub favorite: bool,
    pub title: Option<String>,
}

/// The library's own files, photos and films or (`songs`) songs.
pub(super) fn locals(conn: &Connection, songs: bool) -> rusqlite::Result<Vec<Local>> {
    let mut st = conn.prepare(
        "SELECT r.path, p.rel_path, p.size, a.taken_at, a.favorite, a.title FROM roots r \
         JOIN asset_paths p ON p.root_id = r.id JOIN assets a ON a.id = p.asset_id \
         WHERE r.kind = 'local' AND r.enabled = 1 AND a.missing_since IS NULL AND (a.kind = 'audio') = ?1",
    )?;
    let rows = st.query_map([songs], |r| {
        let root = pathbytes::from_bytes(r.get_ref(0)?.as_blob()?);
        Ok(Local {
            path: root.join(pathbytes::from_bytes(r.get_ref(1)?.as_blob()?)),
            size: r.get::<_, i64>(2)? as u64,
            taken: r.get(3)?,
            favorite: r.get(4)?,
            title: r.get(5)?,
        })
    })?;
    rows.collect()
}

/// The server's items, newest first.
pub(super) fn items(conn: &Connection, s: &Source) -> rusqlite::Result<Vec<Item>> {
    let mut st = conn.prepare(
        "SELECT p.rel_path, a.size, a.full_hash, a.taken_at, a.favorite, a.title, a.is_live_pair \
         FROM asset_paths p JOIN assets a ON a.id = p.asset_id WHERE p.root_id = ?1 \
         ORDER BY a.sort_date DESC",
    )?;
    let Some(root) = crate::remote::root_id(conn, s)? else {
        return Ok(Vec::new());
    };
    let mut rows = st.query([root])?;
    let mut out = Vec::new();
    while let Some(r) = rows.next()? {
        // (`remote::rel`: two folders, the item's number, its name)
        let rel = pathbytes::from_bytes(r.get_ref(0)?.as_blob()?);
        let mut parts = rel.iter();
        let (Some(a), Some(b), Some(id), Some(name)) =
            (parts.next(), parts.next(), parts.next(), parts.next())
        else {
            continue;
        };
        let Some(id) = id.to_str().and_then(remote::unhex) else {
            continue;
        };
        out.push(Item {
            id,
            name: name.to_string_lossy().into_owned(),
            folder: Path::new(a).join(b),
            size: r.get::<_, i64>(1)?.max(0) as u64,
            sum: r.get::<_, Option<String>>(2)?.and_then(|t| of_base64(&t)),
            taken: r.get(3)?,
            favorite: r.get(4)?,
            title: r.get(5)?,
            live: r.get::<_, Option<bool>>(6)?.unwrap_or(false),
        });
    }
    Ok(out)
}

/// The items the views leave out now.
pub(super) fn left_out(conn: &Connection, s: &Source) -> rusqlite::Result<super::Twins> {
    let Some(root) = crate::remote::root_id(conn, s)? else {
        return Ok(super::Twins::new());
    };
    let mut st = conn.prepare(
        "SELECT p.asset_id FROM asset_paths p JOIN assets a ON a.id = p.asset_id \
         WHERE p.root_id = ?1 AND a.hidden = 1",
    )?;
    let mut rows = st.query([root])?;
    let mut out = super::Twins::new();
    while let Some(r) = rows.next()? {
        // (an id is the source, then the item)
        let id = crate::ident::parse(r.get_ref(0)?.as_str()?);
        out.extend(id.and_then(|id| super::ItemId::try_from(&id[16..]).ok()));
    }
    Ok(out)
}

/// A file's size and time (ms).
pub(super) type Stat = (u64, i64);

/// The file's size and time now; `None`: there is no such file.
pub(super) fn stat(path: &Path) -> Option<Stat> {
    let m = std::fs::metadata(path).ok().filter(|m| m.is_file())?;
    let at = m.modified().ok()?;
    let ms = match at.duration_since(std::time::UNIX_EPOCH) {
        Ok(d) => d.as_millis() as i64,
        Err(e) => -(e.duration().as_millis() as i64),
    };
    Some((m.len(), ms))
}

/// The system says there is no such file: not that it cannot be read now, nor that its drive does not answer.
pub(super) fn is_gone(path: &Path) -> bool {
    matches!(std::fs::symlink_metadata(path), Err(e) if e.kind() == std::io::ErrorKind::NotFound)
}

/// A checksum in base64, as the server's lists have it.
pub(super) fn of_base64(text: &str) -> Option<Sum> {
    let (mut bits, mut n, mut out) = (0u32, 0, Vec::with_capacity(20));
    for b in text.trim_end_matches('=').bytes() {
        let v = match b {
            b'A'..=b'Z' => b - b'A',
            b'a'..=b'z' => b - b'a' + 26,
            b'0'..=b'9' => b - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return None,
        };
        (bits, n) = (bits << 6 | u32::from(v), n + 6);
        if n >= 8 {
            n -= 8;
            out.push((bits >> n) as u8);
            bits &= (1 << n) - 1;
        }
    }
    out.try_into().ok()
}

/// `f` over `all` on [`HANDS`] threads; an error ends it (the first is answered).
pub(super) fn each<'a, T: Sync, E: Send>(
    all: &'a [T],
    f: impl Fn(&'a T) -> Result<(), E> + Sync,
) -> Result<(), E> {
    let (next, bad) = (AtomicUsize::new(0), Mutex::new(None));
    std::thread::scope(|s| {
        for _ in 0..HANDS.min(all.len()) {
            s.spawn(|| {
                while let Some(one) = all.get(next.fetch_add(1, Ordering::Relaxed)) {
                    if let Err(e) = f(one) {
                        next.store(all.len(), Ordering::Relaxed);
                        let mut bad = bad.lock().unwrap_or_else(|e| e.into_inner());
                        bad.get_or_insert(e);
                    }
                }
            });
        }
    });
    let bad = bad.into_inner().unwrap_or_else(|e| e.into_inner());
    bad.map_or(Ok(()), Err)
}
