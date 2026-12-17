// SPDX-License-Identifier: GPL-3.0-or-later
//! One root's scan (AC-LIB-3…5, AC-LIB-7): the parallel walk, an incremental check per file
//! (a reader connection looks up its size and mtime; unchanged files are only marked seen), the
//! facts and the quick id of new or changed files, rows sent to the writer in small batches. The
//! in-flight rows are bounded ([`Gate`]): a slow disk for the database slows the walk, it never
//! grows memory. Cancellable between files.
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Condvar, Mutex};

use rusqlite::{Connection, OptionalExtension, params};

use crate::db::{self, Row};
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
    /// The user paused indexing (Activity card): files wait for `pause(false)` or a cancel.
    paused: Mutex<bool>,
    resume: Condvar,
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

    /// Pauses (`true`) or resumes the scan: workers stop before their next file.
    pub fn pause(&self, on: bool) {
        *self.paused.lock().unwrap_or_else(|e| e.into_inner()) = on;
        self.resume.notify_all();
    }

    /// Waits while paused; returns at once when `cancel` is set. Wakes every 50 ms to look at
    /// `cancel`, so Stop and Resume both act well inside 100 ms (AC-ACT-3c).
    pub fn hold(&self, cancel: &AtomicBool) {
        let mut p = self.paused.lock().unwrap_or_else(|e| e.into_inner());
        while *p && !cancel.load(Ordering::Relaxed) {
            p = self
                .resume
                .wait_timeout(p, std::time::Duration::from_millis(50))
                .unwrap_or_else(|e| e.into_inner())
                .0;
        }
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
    pub cancel: &'a AtomicBool,
    pub gate: &'a Gate,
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
            scan.gate.hold(scan.cancel);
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

/// The decision for one found file: unchanged (seen), new or changed (put), or skipped (none).
fn check(scan: &Scan<'_>, w: &mut Worker, f: Found) -> Option<Row> {
    let rel_bytes = pathbytes::to_bytes(&f.rel);
    let known: Option<(i64, i64)> = w.reader.as_ref().and_then(|c| {
        // (a path marked `rekey` by a migration is never "unchanged": its id is made again)
        c.prepare_cached(
            "SELECT size, mtime FROM asset_paths \
             WHERE root_id = ?1 AND rel_path = ?2 AND rekey = 0",
        )
        .ok()?
        .query_row(params![scan.root_id, rel_bytes], |r| {
            Ok((r.get(0)?, r.get(1)?))
        })
        .optional()
        .ok()
        .flatten()
    });
    if known == Some((f.size as i64, f.mtime)) {
        return Some(Row::Seen {
            root: scan.root_id,
            rel: f.rel,
        });
    }
    match probe::facts(&f, &mut w.buf) {
        Ok(facts) => {
            scan.tally.changed.fetch_add(1, Ordering::Relaxed);
            Some(Row::Put {
                root: scan.root_id,
                rel: f.rel,
                mtime: f.mtime,
                facts: Box::new(facts),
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
            None
        }
    }
}
