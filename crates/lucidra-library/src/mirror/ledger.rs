// SPDX-License-Identifier: GPL-3.0-or-later
//! What was paired: one small database per server beside the catalog. Lost, it is made again from checksums;
//! nothing is deleted for want of a line in it.
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use lucidra_core::remote::{self, ItemId, Source};
use rusqlite::{Connection, params};

use super::Sum;
use crate::pathbytes;

/// A file here.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Line {
    pub size: u64,
    /// The file's own time (ms).
    pub changed: i64,
    pub sum: Option<Sum>,
    /// `None`: only its checksum is known so far.
    pub item: Option<ItemId>,
    /// Nyra downloaded it.
    pub ours: bool,
    /// Its item was deleted there: it does not go up again.
    pub gone: bool,
}

pub(super) struct Ledger(Connection);

fn file(data: &Path, source: &Source) -> PathBuf {
    data.join(format!("sync-{}.db", remote::hex(source)))
}

/// The server is let go: its ledger goes.
pub fn forget(data: &Path, source: &Source) -> bool {
    let at = file(data, source);
    let gone = |end: &str| {
        let mut name = at.clone().into_os_string();
        name.push(end);
        match std::fs::remove_file(name) {
            Err(e) => e.kind() == std::io::ErrorKind::NotFound,
            Ok(()) => true,
        }
    };
    ["", "-wal", "-shm"].iter().all(|end| gone(end))
}

impl Ledger {
    /// `None`: there is none yet.
    pub(super) fn known(data: &Path, source: &Source) -> rusqlite::Result<Option<Ledger>> {
        match file(data, source).exists() {
            true => Ledger::open(data, source).map(Some),
            false => Ok(None),
        }
    }

    pub(super) fn open(data: &Path, source: &Source) -> rusqlite::Result<Ledger> {
        let conn = Connection::open(file(data, source))?;
        conn.busy_timeout(crate::db::BUSY)?;
        conn.execute_batch(
            "PRAGMA journal_mode = WAL; PRAGMA synchronous = NORMAL;
             CREATE TABLE IF NOT EXISTS pairs(
                path BLOB PRIMARY KEY, size INT NOT NULL, changed INT NOT NULL, sum BLOB, item BLOB,
                ours INT NOT NULL, gone INT NOT NULL) WITHOUT ROWID;
             CREATE TABLE IF NOT EXISTS skip(item BLOB PRIMARY KEY) WITHOUT ROWID;",
        )?;
        Ok(Ledger(conn))
    }

    pub(super) fn all(&self) -> rusqlite::Result<HashMap<PathBuf, Line>> {
        let mut st = self
            .0
            .prepare("SELECT path, size, changed, sum, item, ours, gone FROM pairs")?;
        let rows = st.query_map([], |r| {
            Ok((
                pathbytes::from_bytes(r.get_ref(0)?.as_blob()?),
                Line {
                    size: r.get::<_, i64>(1)? as u64,
                    changed: r.get(2)?,
                    sum: r.get(3)?,
                    item: r.get(4)?,
                    ours: r.get(5)?,
                    gone: r.get(6)?,
                },
            ))
        })?;
        rows.collect()
    }

    /// Writes the file's line. A file that was another item's (it was edited) keeps that one from coming down
    /// beside it.
    pub(super) fn put(&self, path: &Path, l: &Line) -> rusqlite::Result<()> {
        self.0
            .prepare_cached(
                "INSERT OR IGNORE INTO skip SELECT item FROM pairs \
                 WHERE path = ?1 AND item IS NOT NULL AND item IS NOT ?2",
            )?
            .execute(params![pathbytes::to_bytes(path), l.item])?;
        self.0
            .prepare_cached("INSERT OR REPLACE INTO pairs VALUES(?1, ?2, ?3, ?4, ?5, ?6, ?7)")?
            .execute(params![
                pathbytes::to_bytes(path),
                l.size as i64,
                l.changed,
                l.sum,
                l.item,
                l.ours,
                l.gone
            ])?;
        Ok(())
    }

    pub(super) fn drop(&self, path: &Path) -> rusqlite::Result<()> {
        self.0
            .prepare_cached("DELETE FROM pairs WHERE path = ?1")?
            .execute([pathbytes::to_bytes(path)])?;
        Ok(())
    }

    /// Items whose file was deleted here: they do not come down again.
    pub(super) fn skipped(&self) -> rusqlite::Result<HashSet<ItemId>> {
        let mut st = self.0.prepare("SELECT item FROM skip")?;
        let rows = st.query_map([], |r| r.get(0))?;
        rows.collect()
    }

    pub(super) fn skip(&self, item: &ItemId) -> rusqlite::Result<()> {
        self.0
            .prepare_cached("INSERT OR IGNORE INTO skip VALUES(?1)")?
            .execute([item])?;
        Ok(())
    }

    /// Runs `f` as one write (a line each would be a disk write each).
    pub(super) fn together<T>(
        &self,
        f: impl FnOnce() -> rusqlite::Result<T>,
    ) -> rusqlite::Result<T> {
        let tx = self.0.unchecked_transaction()?;
        let out = f()?;
        tx.commit()?;
        Ok(out)
    }
}
