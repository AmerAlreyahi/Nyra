// SPDX-License-Identifier: GPL-3.0-or-later
//! Running a query on a read connection (AC-SR-2, AC-SR-5).
use rusqlite::{Connection, params_from_iter};

use super::ast::Query;
use super::sql::{self, DATE};
use crate::db;
use crate::ident::{self, Id};

/// The assets matching `q`, newest first (by the date the Timeline shows them under), at most
/// `limit` of them. Blocking: a search thread calls it, never the UI thread.
pub fn ids(conn: &Connection, q: &Query, limit: Option<usize>) -> rusqlite::Result<Vec<Id>> {
    let roots = db::roots(conn)?;
    let Some(sql) = sql::compile(q, &roots) else {
        return Ok(Vec::new());
    };
    let mut params = sql.params;
    params.push(limit.map_or(-1, |n| n as i64).into());
    let mut st = conn.prepare_cached(&format!(
        "SELECT coalesce(a.content_id, a.id) FROM assets a WHERE a.missing_since IS NULL AND a.hidden = 0 AND ({}) ORDER BY {DATE} DESC, a.id LIMIT ?",
        sql.cond
    ))?;
    let mut rows = st.query(params_from_iter(params))?;
    let mut out = Vec::new();
    while let Some(r) = rows.next()? {
        if let Some(id) = ident::parse(r.get_ref(0)?.as_str()?) {
            out.push(id);
        }
    }
    Ok(out)
}
