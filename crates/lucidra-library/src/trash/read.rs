// SPDX-License-Identifier: GPL-3.0-or-later
use super::Row;
use crate::db::Writer;
use crate::ident;
use crate::kind::Kind;
use crate::pathbytes;

impl Writer {
    pub fn trash_rows(&self) -> rusqlite::Result<Vec<Row>> {
        rows(self.conn())
    }
}

/// Every row, newest first, joined with the item's kind, length and content id (any connection:
/// the reader thread answers `Cmd::ListTrash`).
pub fn rows(conn: &rusqlite::Connection) -> rusqlite::Result<Vec<Row>> {
    {
        let mut st = conn.prepare_cached(
            "SELECT t.path, t.trashed_at, t.asset_id, t.size, t.handle, a.kind, a.duration_ms, a.content_id \
             FROM trash t LEFT JOIN assets a ON a.id = t.asset_id ORDER BY t.trashed_at DESC, t.id DESC",
        )?;
        let rows = st.query_map([], |r| {
            let path: Vec<u8> = r.get(0)?;
            let asset: Option<String> = r.get(2)?;
            let kind: Option<String> = r.get(5)?;
            let content: Option<String> = r.get(7)?;
            Ok(Row {
                key: (pathbytes::from_bytes(&path), r.get(1)?),
                asset: asset.as_deref().and_then(ident::parse),
                size: r.get::<_, i64>(3)?.max(0) as u64,
                handle: r.get(4)?,
                kind: kind.as_deref().and_then(Kind::of_str),
                duration_ms: r
                    .get::<_, Option<i64>>(6)?
                    .map(|d| d.clamp(0, i64::from(u32::MAX)) as u32),
                content_id: content.as_deref().and_then(ident::parse),
            })
        })?;
        rows.collect()
    }
}
