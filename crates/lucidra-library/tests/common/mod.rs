// SPDX-License-Identifier: GPL-3.0-or-later
//! The real scan without the app: the walk, the probe, the writer and the sweep run on temp files,
//! one step at a time (what `Library` does on its threads, minus the channels). Shared by the
//! file-change scenario suite and the migration test.
#![allow(dead_code)] // (each test file uses some of it)
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, SystemTime};

use lucidra_library::db::{self, Row, Writer};
use lucidra_library::identity::missing::{ScanEnd, Swept};
use lucidra_library::index::{self, Gate, Scan, Tally};
use lucidra_library::walk::Counts;
use lucidra_media::image::testing::solid_jpeg;

pub fn temp(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("lucidra-id-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

/// A small valid JPEG: `w` × `h`, with `salt` in its tail (distinct content for distinct salts).
pub fn jpeg(w: u32, h: u32, salt: u32) -> Vec<u8> {
    let mut b = solid_jpeg(w, h, [10, 20, 30]);
    b.extend_from_slice(&salt.to_le_bytes());
    b
}

/// Writes `bytes` to `path` and sets its modified time to `secs` after 2020 (a file edited by
/// another app has a new time; the tests say which).
pub fn write(path: &Path, bytes: &[u8], secs: u64) {
    if let Some(p) = path.parent() {
        std::fs::create_dir_all(p).unwrap();
    }
    std::fs::write(path, bytes).unwrap();
    stamp(path, secs);
}

pub fn stamp(path: &Path, secs: u64) {
    let t = SystemTime::UNIX_EPOCH + Duration::from_secs(1_600_000_000 + secs);
    std::fs::File::options()
        .write(true)
        .open(path)
        .unwrap()
        .set_modified(t)
        .unwrap();
}

/// What one scan did.
#[derive(Debug)]
pub struct Scanned {
    /// Files probed and written (`Row::Put`).
    pub read: u64,
    /// Rows that joined a known file without a read (`Row::Rejoin`).
    pub rejoined: usize,
    pub skipped: u64,
    pub swept: Swept,
}

/// A catalog and the folders scanned into it.
pub struct Rig {
    pub data: PathBuf,
    pub base: PathBuf,
    pub w: Writer,
}

impl Rig {
    pub fn new(name: &str) -> Rig {
        let base = temp(name);
        let data = base.join("data");
        let (w, _) = db::open(&data, db::BUSY).unwrap();
        Rig { data, base, w }
    }

    /// A new folder under `base` as a root; its id.
    pub fn root(&mut self, name: &str) -> (i64, PathBuf) {
        let dir = self.base.join(name);
        std::fs::create_dir_all(&dir).unwrap();
        let dir = lucidra_library::root_path(&dir).unwrap();
        let root = self.w.add_root(&dir).unwrap().unwrap();
        (root.id, dir)
    }

    /// The app is closed and opened again (the catalog stays).
    pub fn restart(self) -> Rig {
        let Rig { data, base, w } = self;
        drop(w);
        let (w, _) = db::open(&data, db::BUSY).unwrap();
        Rig { data, base, w }
    }

    /// Scans root `id` at `dir` completely: walk, probe, write, sweep.
    pub fn scan(&mut self, id: i64, dir: &Path) -> Scanned {
        self.scan_with(id, dir, |_| {})
    }

    /// [`Rig::scan`], with `edit` changing what the scan saw before the sweep trusts it.
    pub fn scan_with(&mut self, id: i64, dir: &Path, edit: impl FnOnce(&mut ScanEnd)) -> Scanned {
        self.scan_ordered(id, dir, |_| {}, edit)
    }

    /// [`Rig::scan_with`], with `order` rearranging the rows the scan produced before the writer
    /// sees them (the real scan's order depends on its threads: a scenario must not).
    pub fn scan_ordered(
        &mut self,
        id: i64,
        dir: &Path,
        order: impl FnOnce(&mut Vec<Row>),
        edit: impl FnOnce(&mut ScanEnd),
    ) -> Scanned {
        let (cancel, gate, hold, tally, counts) = (
            AtomicBool::new(false),
            Gate::default(),
            lucidra_library::gate::Gate::new(0),
            Tally::default(),
            Counts::default(),
        );
        let scan = Scan {
            root_id: id,
            root: dir,
            db_dir: &self.data,
            stamp: 0,
            threads: 2,
            skip_hidden: true,
            xmp: false,
            cancel: &cancel,
            gate: &gate,
            hold: &hold,
            tally: &tally,
            counts: &counts,
        };
        let rows: Mutex<Vec<Row>> = Mutex::new(Vec::new());
        index::run(
            &scan,
            &|r| {
                gate.leave(r.len());
                rows.lock().unwrap().extend(r);
            },
            &|| {},
        );
        let mut rows = rows.into_inner().unwrap();
        order(&mut rows);
        let rejoined = rows
            .iter()
            .filter(|r| matches!(r, Row::Rejoin { .. }))
            .count();
        self.w.apply(&rows).unwrap();
        let mut end = index::end(&scan);
        edit(&mut end);
        let swept = self.w.sweep(id, &end).unwrap();
        assert!(!cancel.load(Ordering::Relaxed));
        Scanned {
            read: tally.changed.load(Ordering::Relaxed),
            rejoined,
            skipped: tally.skipped.load(Ordering::Relaxed),
            swept,
        }
    }

    /// Scans every root in `roots`, in that order.
    pub fn scan_all(&mut self, roots: &[(i64, PathBuf)]) -> Vec<Scanned> {
        roots.iter().map(|(id, d)| self.scan(*id, d)).collect()
    }

    pub fn sql<T: rusqlite::types::FromSql>(&self, q: &str) -> T {
        self.w.conn().query_row(q, [], |r| r.get(0)).unwrap()
    }

    pub fn exec(&self, q: &str) {
        self.w.conn().execute_batch(q).unwrap();
    }

    /// The item id of the live path `rel` (in root `root`), if any.
    pub fn item(&self, root: i64, rel: &str) -> Option<String> {
        use rusqlite::OptionalExtension;
        self.w
            .conn()
            .query_row(
                "SELECT asset_id FROM asset_paths WHERE root_id = ?1 AND rel_path = ?2",
                // stored as the OS's own bytes (UTF-16 on Windows), with the OS's separator; `rel` uses '/'
                rusqlite::params![
                    root,
                    lucidra_library::pathbytes::to_bytes(&rel.split('/').collect::<PathBuf>())
                ],
                |r| r.get(0),
            )
            .optional()
            .unwrap()
    }

    pub fn favorite(&mut self, item: &str, on: bool) {
        let id = lucidra_library::ident::parse(item).unwrap();
        self.w.set_favorite(&id, on).unwrap();
    }

    pub fn is_favorite(&self, item: &str) -> bool {
        self.w
            .conn()
            .query_row("SELECT favorite FROM assets WHERE id = ?1", [item], |r| {
                r.get::<_, i64>(0)
            })
            .is_ok_and(|f| f != 0)
    }

    pub fn items(&self) -> i64 {
        self.sql("SELECT count(*) FROM assets")
    }

    pub fn missing(&self) -> i64 {
        self.sql("SELECT count(*) FROM assets WHERE missing_since IS NOT NULL")
    }

    pub fn log_has(&self, entity: &str, op: &str) -> bool {
        self.sql::<i64>(&format!(
            "SELECT count(*) FROM change_log WHERE entity = '{entity}' AND op = '{op}'"
        )) > 0
    }

    /// The catalog the views would show.
    pub fn catalog(&self) -> lucidra_library::Catalog {
        lucidra_library::catalog::load(&db::open_reader(&self.data).unwrap()).unwrap()
    }
}

/// Whether this file system gives files a key (a creation time): rename scenarios that need no
/// read are asserted only where it does (elsewhere the content finds the file).
pub fn has_keys(dir: &Path) -> bool {
    let p = dir.join(".key-probe");
    std::fs::write(&p, b"x").unwrap();
    let k = lucidra_library::identity::filekey::of(&p).is_some();
    let _ = std::fs::remove_file(&p);
    k
}
