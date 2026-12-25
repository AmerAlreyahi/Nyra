// SPDX-License-Identifier: GPL-3.0-or-later
//! The Categories page's numbers: how many live items each category has and the newest one (its
//! cover). Never a query per category over the library: the rule categories are one bit each of
//! one column over `assets`, read in parts side by side; the model's are counted from the tag
//! index alone, their covers found by walking the newest items.
//! Blocking: a reader thread calls it, never the UI thread.
use std::collections::HashMap;
use std::path::Path;

use lucidra_media::image::{Rgba, thumb};
use rusqlite::{Connection, params, params_from_iter, types::Value};

use super::{ALL, Source};
use crate::db;
use crate::ident::{self, Id};
use crate::search::{ast::Query, sql};
use crate::thumbs;

/// One category with something in it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Tile {
    pub id: &'static str,
    pub count: u32,
    /// Whether any of them is a video (the count then says "items", not "photos").
    pub videos: bool,
    /// The newest item's content id (what its thumbnail is cached under).
    pub cover: Id,
}

/// A category's running total: items, the newest (date, row), and whether one is a video.
type Sum = (u32, (i64, i64), bool);

const NONE: Sum = (0, (i64::MIN, 0), false);

/// The most parts the rule pass is read in (each on its own connection).
const PARTS: usize = 4;

/// A model tag on this many items or fewer has its newest one looked up directly; a commoner one
/// is met early in a walk from the newest item.
const RARE: u32 = 500;

/// Every category with at least one live item, in [`ALL`]'s order.
pub fn load(conn: &Connection) -> rusqlite::Result<Vec<Tile>> {
    let mut sums = vec![NONE; ALL.len()];
    // (the parts and the tags are read side by side: during a scan they may differ by a batch,
    // and the next reload settles it)
    std::thread::scope(|scope| {
        let parts = rules(scope, conn)?;
        model(conn, &mut sums)?;
        for part in parts {
            let part = part
                .join()
                .unwrap_or_else(|p| std::panic::resume_unwind(p))?;
            for (sum, (count, newest, videos)) in sums.iter_mut().zip(part) {
                sum.0 += count;
                sum.1 = sum.1.max(newest);
                sum.2 |= videos;
            }
        }
        Ok::<_, rusqlite::Error>(())
    })?;
    let mut out = Vec::new();
    let mut key = conn.prepare("SELECT coalesce(content_id, id) FROM assets WHERE rowid = ?1")?;
    for (c, (count, (_, row), videos)) in ALL.iter().zip(sums) {
        if count == 0 {
            continue;
        }
        let text: String = key.query_row([row], |r| r.get(0))?;
        if let Some(cover) = ident::parse(&text) {
            out.push(Tile {
                id: c.id,
                count,
                videos,
                cover,
            });
        }
    }
    Ok(out)
}

/// The side of a cover picture (the cached thumbnail's).
const PICTURE: u32 = thumb::SIDE;

/// `cover`'s picture for its tile: the centre square of its cached thumbnail (never the
/// original; `None` until the grid has made one).
pub fn picture(cache: &Path, cover: &Id) -> Option<Rgba> {
    let bytes = std::fs::read(thumbs::file(cache, cover)).ok()?;
    lucidra_media::cover::row_from_thumb(&thumb::decode_cached(&bytes).ok()?, PICTURE)
}

type Part<'s> = std::thread::ScopedJoinHandle<'s, rusqlite::Result<Vec<Sum>>>;

/// Starts the rule categories' pass (each category's own search query) over the rows in parts.
fn rules<'s>(
    scope: &'s std::thread::Scope<'s, '_>,
    conn: &Connection,
) -> rusqlite::Result<Vec<Part<'s>>> {
    let (mut bits, mut params, mut who) = (Vec::new(), Vec::new(), Vec::new());
    for (i, c) in ALL.iter().enumerate() {
        if c.source == Source::Model {
            continue;
        }
        let query = Query {
            expr: Some(c.expr()),
        };
        let Some(sql) = sql::compile(&query, &[]) else {
            continue;
        };
        bits.push(format!("(coalesce(({}), 0) << {})", sql.cond, who.len()));
        params.extend(sql.params);
        who.push(i);
    }
    // ponytail: one i64 holds 63 rule categories; a second column when there are more.
    debug_assert!(who.len() < 63);
    let sql = format!(
        "SELECT a.rowid, a.sort_date, {}, a.kind = 'video' FROM assets a NOT INDEXED \
         WHERE a.missing_since IS NULL AND a.hidden = 0 AND a.rowid BETWEEN ? AND ?",
        bits.join(" | ")
    );
    // (the connection's own file: the parts read it on connections of their own)
    let dir = conn
        .path()
        .and_then(|p| Path::new(p).parent())
        .map(Path::to_path_buf)
        .ok_or(rusqlite::Error::InvalidPath(Path::new("").into()))?;
    let last: i64 = conn.query_row("SELECT coalesce(max(rowid), 0) FROM assets", [], |r| {
        r.get(0)
    })?;
    let n = std::thread::available_parallelism()
        .map_or(1, std::num::NonZero::get)
        .min(PARTS) as i64;
    let step = last / n + 1;
    Ok((0..n)
        .map(|k| {
            let (sql, dir, who) = (sql.clone(), dir.clone(), who.clone());
            let mut params: Vec<Value> = params.clone();
            params.extend([(k * step + 1).into(), ((k + 1) * step).into()]);
            scope.spawn(move || part(&db::open_reader(&dir)?, &sql, params, &who))
        })
        .collect())
}

fn part(
    conn: &Connection,
    sql: &str,
    params: Vec<Value>,
    who: &[usize],
) -> rusqlite::Result<Vec<Sum>> {
    let mut sums = vec![NONE; ALL.len()];
    let mut st = conn.prepare(sql)?;
    let mut rows = st.query(params_from_iter(params))?;
    while let Some(r) = rows.next()? {
        let mut mask: i64 = r.get(2)?;
        if mask == 0 {
            continue;
        }
        let at = (r.get::<_, Option<i64>>(1)?.unwrap_or(0), r.get(0)?);
        let video: bool = r.get::<_, Option<bool>>(3)?.unwrap_or(false);
        while mask != 0 {
            let sum = &mut sums[who[mask.trailing_zeros() as usize]];
            sum.0 += 1;
            sum.1 = sum.1.max(at);
            sum.2 |= video;
            mask &= mask - 1;
        }
    }
    Ok(sums)
}

/// The model's categories: the tags the user has not rejected.
fn model(conn: &Connection, sums: &mut [Sum]) -> rusqlite::Result<()> {
    let of: HashMap<&str, usize> = ALL
        .iter()
        .enumerate()
        .filter(|(_, c)| c.source == Source::Model)
        .map(|(i, c)| (c.id, i))
        .collect();
    let mut count = conn.prepare(
        "SELECT tag, count(DISTINCT asset_id) FROM tags \
         WHERE rejected = 0 AND asset_id NOT IN \
         (SELECT id FROM assets WHERE missing_since IS NOT NULL) GROUP BY tag",
    )?;
    let mut newest = conn.prepare(
        "SELECT a.sort_date, a.rowid FROM tags t CROSS JOIN assets a ON a.id = t.asset_id \
         WHERE t.tag = ?1 AND t.rejected = 0 AND a.missing_since IS NULL \
         ORDER BY a.sort_date DESC, a.rowid DESC LIMIT 1",
    )?;
    let date = |r: &rusqlite::Row<'_>| {
        Ok::<_, rusqlite::Error>((r.get::<_, Option<i64>>(0)?.unwrap_or(0), r.get(1)?))
    };
    // the common tags still without a cover
    let mut wanted: HashMap<String, usize> = HashMap::new();
    let mut rows = count.query([])?;
    while let Some(r) = rows.next()? {
        let tag: String = r.get(0)?;
        let Some(&i) = of.get(tag.as_str()) else {
            continue;
        };
        sums[i].0 = r.get(1)?;
        if sums[i].0 > RARE {
            wanted.insert(tag, i);
        } else {
            sums[i].1 = newest.query_row(params![tag], date)?;
        }
    }
    with_videos(conn, &of, sums)?;
    if wanted.is_empty() {
        return Ok(());
    }
    let mut walk = conn.prepare(
        "SELECT sort_date, rowid, id FROM assets WHERE missing_since IS NULL \
         ORDER BY sort_date DESC, id",
    )?;
    let mut tags = conn.prepare("SELECT tag FROM tags WHERE asset_id = ?1 AND rejected = 0")?;
    let mut items = walk.query([])?;
    while !wanted.is_empty() {
        let Some(item) = items.next()? else { break };
        let mut found = tags.query(params![item.get_ref(2)?.as_str()?])?;
        while let Some(t) = found.next()? {
            if let Some(i) = wanted.remove(t.get_ref(0)?.as_str()?) {
                sums[i].1 = date(item)?;
            }
        }
    }
    Ok(())
}

/// Marks the model's categories that hold a video. From the videos to their tags, until every
/// category has its answer: asked per tag it read all of them (300k tags: 27 ms became 106 ms).
// ponytail: a category without any video reads the tags of every video; a stored flag if a library
// of mostly videos shows it.
fn with_videos(
    conn: &Connection,
    of: &HashMap<&str, usize>,
    sums: &mut [Sum],
) -> rusqlite::Result<()> {
    let mut open = of.values().filter(|&&i| sums[i].0 > 0).count();
    let mut tags = conn.prepare(
        "SELECT t.tag FROM assets a CROSS JOIN tags t ON t.asset_id = a.id AND t.rejected = 0 \
         WHERE a.kind = 'video' AND a.missing_since IS NULL",
    )?;
    let mut rows = tags.query([])?;
    while open > 0 {
        let Some(r) = rows.next()? else { break };
        if let Some(&i) = of.get(r.get_ref(0)?.as_str()?)
            && !sums[i].2
        {
            sums[i].2 = true;
            open -= 1;
        }
    }
    Ok(())
}

#[cfg(test)]
#[path = "summary_tests.rs"]
mod tests;
