// SPDX-License-Identifier: GPL-3.0-or-later
use rusqlite::params;

use super::{Key, New, Summary};
use crate::db::Writer;
use crate::ident;
use crate::pathbytes;

impl Writer {
    /// Records `rows` (one transaction, one batch however many files).
    pub fn trash_add(&mut self, rows: &[New]) -> rusqlite::Result<()> {
        let tx = self.conn().unchecked_transaction()?;
        {
            let mut st = tx.prepare_cached(
                "INSERT OR IGNORE INTO trash(asset_id, path, size, trashed_at, handle) \
                 VALUES(?1, ?2, ?3, ?4, ?5)",
            )?;
            for r in rows {
                st.execute(params![
                    r.asset.as_ref().map(ident::hex),
                    pathbytes::to_bytes(&r.path),
                    r.size as i64,
                    r.at_ms,
                    r.handle
                ])?;
            }
        }
        tx.commit()
    }

    /// The OS handles found for rows (one batch).
    pub fn trash_handles(&mut self, rows: &[(Key, Vec<u8>)]) -> rusqlite::Result<()> {
        let tx = self.conn().unchecked_transaction()?;
        {
            let mut st = tx.prepare_cached(
                "UPDATE trash SET handle = ?3 WHERE path = ?1 AND trashed_at = ?2",
            )?;
            for ((p, at), h) in rows {
                st.execute(params![pathbytes::to_bytes(p), at, h])?;
            }
        }
        tx.commit()
    }

    /// Forgets rows (restored, expired, emptied or gone outside).
    pub fn trash_remove(&mut self, keys: &[Key]) -> rusqlite::Result<()> {
        let tx = self.conn().unchecked_transaction()?;
        {
            let mut st =
                tx.prepare_cached("DELETE FROM trash WHERE path = ?1 AND trashed_at = ?2")?;
            for (p, at) in keys {
                st.execute(params![pathbytes::to_bytes(p), at])?;
            }
        }
        tx.commit()
    }

    pub fn trash_summary(&self) -> rusqlite::Result<Summary> {
        self.conn().query_row(
            "SELECT count(*), coalesce(sum(size), 0) FROM trash",
            [],
            |r| {
                Ok(Summary {
                    count: r.get::<_, i64>(0)? as u64,
                    bytes: r.get::<_, i64>(1)? as u64,
                })
            },
        )
    }
}
