// SPDX-License-Identifier: GPL-3.0-or-later
//! One root's scan (AC-LIB-3…5, AC-LIB-7): the parallel walk, an incremental check per file
//! (a reader connection looks up its size and mtime; unchanged files are only marked seen), the
//! facts and the quick id of new or changed files, rows sent to the writer in small batches. The
//! in-flight rows are bounded ([`Gate`]): a slow disk for the database slows the walk, it never
//! grows memory. Cancellable between files, and held between files ([`crate::gate`]).
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Condvar, Mutex};

use rusqlite::{Connection, OptionalExtension, params};

use crate::db::{self, Row};
use crate::identity;
use crate::pathbytes;
use crate::probe::{self, Buffers};
use crate::walk::{self, Counts, Found};

/// Rows a worker gathers before it sends them.
pub const SEND_EVERY: usize = 64;
/// Rows that may wait for the writer at once (sent but not yet written).
pub const IN_FLIGHT: usize = 4096;

/// Counts rows sent but not yet written; senders wait while too many are.
#[derive(Default)]
pub struct Gate {
    n: Mutex<usize>,
    room: Condvar,
}

impl Gate {
    /// Waits for room, then counts `k` more (returns at once when `cancel` is set).
    pub fn enter(&self, k: usize, cancel: &AtomicBool) {
        let mut n = self.n.lock().unwrap_or_else(|e| e.into_inner());
        while *n + k > IN_FLIGHT && *n > 0 && !cancel.load(Ordering::Relaxed) {
            n = self
                .room
                .wait_timeout(n, std::time::Duration::from_millis(100))
                .unwrap_or_else(|e| e.into_inner())
                .0;
        }
        *n += k;
    }

    /// `k` rows are written.
    pub fn leave(&self, k: usize) {
        let mut n = self.n.lock().unwrap_or_else(|e| e.into_inner());
        *n = n.saturating_sub(k);
        self.room.notify_all();
    }
}

/// What a scan has done so far (read by the progress line).
#[derive(Debug, Default)]
pub struct Tally {
    /// Media files found by the walk.
    pub found: AtomicU64,
    /// Files checked (unchanged, written or skipped).
    pub done: AtomicU64,
    /// New or changed files written.
    pub changed: AtomicU64,
    /// Files skipped this scan (unreadable, not media).
    pub skipped: AtomicU64,
    /// Files that could not be read (an I/O error: permissions, a dropped network share), and
    /// the first `UNREADABLE_SAMPLE` of their paths (the Activity card lists them).
    pub unreadable: AtomicU64,
    pub unreadable_sample: Mutex<Vec<std::path::PathBuf>>,
}

/// Paths kept of the files that could not be read.
pub const UNREADABLE_SAMPLE: usize = 50;

/// A scan's inputs.
pub struct Scan<'a> {
    pub root_id: i64,
    pub root: &'a Path,
    /// The catalog's folder (each worker opens a reader on it).
    pub db_dir: &'a Path,
    pub stamp: i64,
    pub threads: usize,
    pub skip_hidden: bool,
    pub xmp: bool,
    pub cancel: &'a AtomicBool,
    pub gate: &'a Gate,
    /// The hold every worker asks between files (Saver mode, a user Pause).
    pub hold: &'a crate::gate::Gate,
    pub tally: &'a Tally,
    pub counts: &'a Counts,
}

struct Worker {
    reader: Option<Connection>,
    buf: Buffers,
    rows: Vec<Row>,
}

/// Runs `scan`, handing batches of rows to `send` (the writer) and calling `progress` now and
/// then. Returns when the walk is done or cancelled; the caller sweeps only a scan that was not
/// cancelled (the rows it sent stay: they are true).
pub fn run(scan: &Scan<'_>, send: &(impl Fn(Vec<Row>) + Sync), progress: &(impl Fn() + Sync)) {
    let flush = |w: &mut Worker| {
        if !w.rows.is_empty() {
            let rows = std::mem::replace(&mut w.rows, Vec::with_capacity(SEND_EVERY));
            scan.gate.enter(rows.len(), scan.cancel);
            send(rows);
        }
    };
    walk::walk(
        scan.root,
        scan.threads,
        scan.skip_hidden,
        scan.cancel,
        scan.counts,
        || Worker {
            reader: db::open_reader(scan.db_dir).ok(),
            buf: Buffers::default(),
            rows: Vec::with_capacity(SEND_EVERY),
        },
        |w, f| {
            // (held: say so, then wait here, between files; nothing polls)
            if scan.hold.held() {
                progress();
            }
            if scan.hold.wait(scan.cancel) {
                progress();
            }
            let found = scan.tally.found.fetch_add(1, Ordering::Relaxed) + 1;
            if let Some(row) = check(scan, w, f) {
                w.rows.push(row);
                if w.rows.len() >= SEND_EVERY {
                    flush(w);
                }
            }
            let done = scan.tally.done.fetch_add(1, Ordering::Relaxed) + 1;
            if done.is_multiple_of(512) || found.is_multiple_of(2048) {
                progress();
            }
        },
        |mut w| flush(&mut w),
    );
    progress();
}

/// What `scan` saw, for [`crate::db::Writer::sweep`] to trust it (the one place that says so).
pub fn end(scan: &Scan<'_>) -> identity::missing::ScanEnd {
    identity::missing::ScanEnd {
        found: scan.tally.found.load(Ordering::Relaxed),
        volume: identity::filekey::volume(scan.root),
        unreadable: scan.counts.partial_under(scan.root),
        notes: scan.counts.notes_under(scan.root),
    }
}

/// The decision for one found file: unchanged (seen), known under another name or place or back
/// again (rejoin: nothing read), new or changed (put), or skipped (none).
fn check(scan: &Scan<'_>, w: &mut Worker, f: Found) -> Option<Row> {
    let rel_bytes = pathbytes::to_bytes(&f.rel);
    let (size, root) = (f.size as i64, scan.root_id);
    let seen = |f: Found| Row::Seen { root, rel: f.rel };
    let known: Option<(i64, i64)> = w.reader.as_ref().and_then(|c| {
        // (a path marked `rekey` by a migration is never "unchanged": its id is made again)
        c.prepare_cached(
            "SELECT size, mtime FROM asset_paths \
             WHERE root_id = ?1 AND rel_path = ?2 AND rekey = 0",
        )
        .ok()?
        .query_row(params![root, rel_bytes], |r| Ok((r.get(0)?, r.get(1)?)))
        .optional()
        .ok()
        .flatten()
    });
    if known == Some((size, f.mtime)) {
        return Some(seen(f));
    }
    // new or changed: the OS's key of the file (one stat), and whether the catalog knows this
    // very file already (a gone path that is back, or a rename or move: same key, size and time)
    let key = identity::filekey::of(&f.path);
    let same = w.reader.as_ref().is_some_and(|c| {
        rejoins(c, root, &rel_bytes, key.as_deref(), size, f.mtime).unwrap_or(false)
    });
    if same {
        return Some(Row::Rejoin {
            root,
            rel: f.rel,
            mtime: f.mtime,
            size: f.size,
            key,
        });
    }
    match probe::facts(&f, &mut w.buf) {
        Ok(facts) => {
            scan.tally.changed.fetch_add(1, Ordering::Relaxed);
            if scan.xmp
                && facts.kind == crate::kind::Kind::Image
                && let Some(asset_id) =
                    crate::xmp::read::asset_id_from_file(&crate::xmp::sidecar_path(&f.path))
                && asset_id != crate::ident::hex(&facts.id)
            {
                return Some(Row::Claim {
                    root,
                    rel: f.rel,
                    mtime: f.mtime,
                    facts: Box::new(facts),
                    key,
                    asset_id,
                });
            }
            Some(Row::Put {
                root,
                rel: f.rel,
                mtime: f.mtime,
                facts: Box::new(facts),
                key,
            })
        }
        Err(e) => {
            scan.tally.skipped.fetch_add(1, Ordering::Relaxed);
            if matches!(e, probe::Skip::Io(_)) {
                scan.tally.unreadable.fetch_add(1, Ordering::Relaxed);
                let mut keep = scan
                    .tally
                    .unreadable_sample
                    .lock()
                    .unwrap_or_else(|e| e.into_inner());
                if keep.len() < UNREADABLE_SAMPLE {
                    keep.push(f.path.clone());
                }
            }
            // a file the catalog holds that cannot be read this time keeps its row: it is not
            // gone (a file held open, a disk hiccup). An unknown one is not added.
            let holds = w.reader.as_ref().is_some_and(|c| {
                c.prepare_cached("SELECT 1 FROM asset_paths WHERE root_id = ?1 AND rel_path = ?2")
                    .and_then(|mut s| s.exists(params![root, rel_bytes]))
                    .unwrap_or(false)
            });
            holds.then(|| seen(f))
        }
    }
}

/// The catalog has a gone path at this place, or a path or gone path with this OS key, whose size
/// and time are these.
fn rejoins(
    c: &Connection,
    root: i64,
    rel: &[u8],
    key: Option<&[u8]>,
    size: i64,
    mtime: i64,
) -> rusqlite::Result<bool> {
    let by_path = c
        .prepare_cached(
            "SELECT 1 FROM gone_paths WHERE root_id = ?1 AND rel_path = ?2 AND size = ?3 AND mtime = ?4",
        )?
        .exists(params![root, rel, size, mtime])?;
    let Some(key) = key.filter(|_| !by_path) else {
        return Ok(by_path);
    };
    c.prepare_cached(
        "SELECT 1 FROM asset_paths WHERE file_key = ?1 AND size = ?2 AND mtime = ?3 AND rekey = 0 \
         UNION ALL SELECT 1 FROM gone_paths WHERE file_key = ?1 AND size = ?2 AND mtime = ?3 LIMIT 1",
    )?
    .exists(params![key, size, mtime])
}
