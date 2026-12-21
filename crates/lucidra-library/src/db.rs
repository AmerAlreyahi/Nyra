// SPDX-License-Identifier: GPL-3.0-or-later
//! The catalog database (PLAN.md §6.2, ADR 0013 §1): SQLite through rusqlite (bundled), WAL,
//! `foreign_keys`, numbered migrations in `user_version`, a quick integrity check on every open,
//! and a `change_log` row for every mutation (PLAN.md §6.1: nothing reads it yet; Phase 7 sync
//! replays it). One connection writes (the `lucidra-db` thread, [`Writer`]); readers open their
//! own read-only connections ([`open_reader`]).
use std::fs::File;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use rusqlite::{Connection, OpenFlags, OptionalExtension, params};

use crate::ident::{self, Id};
use crate::kind::Kind;
use crate::pathbytes;
use crate::search;

/// SQLite's connection type (tests and tools that open the catalog as another program would).
pub type RawConnection = Connection;

/// The catalog's file name in the data dir.
pub const FILE: &str = "library.db";
/// The single-instance guard's file next to it (locked while a writer is open; the OS drops the
/// lock when the process ends, a kill included).
pub const LOCK: &str = "library.lock";
/// How long a statement waits for another connection's lock (the app's default).
pub const BUSY: Duration = Duration::from_secs(5);

/// The migrations, in order: `user_version` = how many have run. Never edit one that shipped;
/// add the next.
pub const MIGRATIONS: &[&str] = &[
    // 1: roots, assets (every PLAN §6.2 column, so later slices add no column), paths, the log.
    r#"
    CREATE TABLE meta(key TEXT PRIMARY KEY, value TEXT NOT NULL) WITHOUT ROWID;
    CREATE TABLE roots(
        id INTEGER PRIMARY KEY,
        path BLOB NOT NULL UNIQUE,
        kind TEXT NOT NULL DEFAULT 'local',
        enabled INT NOT NULL DEFAULT 1,
        added_at INT NOT NULL,
        last_scan_at INT,
        updated_at INT NOT NULL);
    CREATE TABLE assets(
        id TEXT PRIMARY KEY,
        full_hash TEXT,
        kind TEXT NOT NULL,
        mime TEXT, ext TEXT, size INT NOT NULL,
        width INT, height INT, aspect REAL, orientation INT,
        duration_ms INT, fps REAL, video_codec TEXT, audio_codec TEXT, bitrate INT,
        taken_at INT, tz_offset INT, created_at INT, modified_at INT,
        camera_make TEXT, camera_model TEXT, lens TEXT,
        iso INT, f_number REAL, exposure TEXT, focal_mm REAL,
        gps_lat REAL, gps_lon REAL, gps_alt REAL,
        dominant_rgb INT, phash BLOB,
        is_screenshot INT, is_panorama INT, is_live_pair INT, burst_id TEXT,
        artist TEXT, album TEXT, title TEXT, track_no INT, disc_no INT, genre TEXT, year INT,
        rating INT, favorite INT NOT NULL DEFAULT 0, hidden INT NOT NULL DEFAULT 0,
        trashed_at INT,
        updated_at INT NOT NULL);
    CREATE TABLE asset_paths(
        asset_id TEXT NOT NULL REFERENCES assets(id),
        root_id INT NOT NULL REFERENCES roots(id) ON DELETE CASCADE,
        rel_path BLOB NOT NULL,
        mtime INT NOT NULL,
        size INT NOT NULL,
        PRIMARY KEY(root_id, rel_path)) WITHOUT ROWID;
    CREATE INDEX asset_paths_asset ON asset_paths(asset_id);
    CREATE INDEX assets_kind_taken ON assets(kind, taken_at);
    CREATE TABLE change_log(
        seq INTEGER PRIMARY KEY,
        entity TEXT NOT NULL,
        entity_id TEXT NOT NULL,
        op TEXT NOT NULL,
        payload TEXT,
        ts INT NOT NULL,
        device_id TEXT NOT NULL);
    "#,
    // 2: root ids are never reused (AUTOINCREMENT). Without it SQLite hands a new root the id of
    // the root just removed: rows of the old root's scan still in flight were taken for the new
    // one's, and the change log saw one id for two roots. The sequence starts past every root id
    // the log has seen. (Run with foreign keys off, as SQLite's table rebuild asks: `migrate`.)
    r#"
    CREATE TABLE roots_v2(
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        path BLOB NOT NULL UNIQUE,
        kind TEXT NOT NULL DEFAULT 'local',
        enabled INT NOT NULL DEFAULT 1,
        added_at INT NOT NULL,
        last_scan_at INT,
        updated_at INT NOT NULL);
    INSERT INTO roots_v2(id, path, kind, enabled, added_at, last_scan_at, updated_at)
        SELECT id, path, kind, enabled, added_at, last_scan_at, updated_at FROM roots;
    DROP TABLE roots;
    ALTER TABLE roots_v2 RENAME TO roots;
    DELETE FROM sqlite_sequence WHERE name = 'roots';
    INSERT INTO sqlite_sequence(name, seq) VALUES('roots', max(
        coalesce((SELECT max(id) FROM roots), 0),
        coalesce((SELECT max(CAST(entity_id AS INTEGER)) FROM change_log WHERE entity = 'root'), 0)));
    "#,
    // 3: quick ids of 64 KiB chunks (owner 2026-12-12; were 1 MiB): every asset's id changes.
    // An id needs the file's bytes, so SQL cannot re-key: every path is marked `rekey` instead,
    // and the next scan of its root probes and hashes each such file again even when its size
    // and time are unchanged: its path is kept (same root and name, upserted onto the new id,
    // `rekey` cleared), the new asset is inserted and the old one dropped once no path keeps it,
    // each change logged as any scan's. A root that is offline keeps its old ids (and their
    // thumbnails) until it is back. The migration itself is logged once (nothing to log on a
    // new, empty catalog).
    // ponytail: re-keyed items make their thumbnails again when shown (the old files are left to
    // the cache's LRU trim); rename them old id → new id in the scan if big libraries need it.
    r#"
    ALTER TABLE asset_paths ADD COLUMN rekey INT NOT NULL DEFAULT 0;
    UPDATE asset_paths SET rekey = 1;
    INSERT INTO change_log(entity, entity_id, op, payload, ts, device_id)
        SELECT 'catalog', 'quick_id', 'rekey', '{"chunk":65536}',
            CAST(strftime('%s', 'now') AS INT) * 1000,
            coalesce((SELECT value FROM meta WHERE key = 'device_id'), '')
        WHERE EXISTS (SELECT 1 FROM asset_paths);
    "#,
    // 4: the search index (AC-SR-5); `search::fts::backfill` fills it for the assets already there.
    search::fts::MIGRATION,
    // 5 (becomes 6 after PR #72): TAG-RULES schema (docs/specs/tagging.md, ADR 0022).
    r#"
    ALTER TABLE roots ADD COLUMN smart INT NOT NULL DEFAULT 1;
    ALTER TABLE assets ADD COLUMN is_selfie INT;
    ALTER TABLE assets ADD COLUMN taken_sub_ms INT;
    CREATE TABLE tags(
        asset_id TEXT NOT NULL REFERENCES assets(id) ON DELETE CASCADE,
        tag TEXT NOT NULL,
        source INT NOT NULL,
        score REAL,
        model TEXT,
        rejected INT NOT NULL DEFAULT 0,
        PRIMARY KEY(asset_id, tag, source),
        CHECK(source <> 1 OR model IS NOT NULL)) WITHOUT ROWID;
    CREATE INDEX tags_tag ON tags(tag, asset_id) WHERE rejected = 0;
    CREATE INDEX assets_camera_taken ON assets(camera_model, taken_at)
        WHERE kind = 'image' AND camera_model IS NOT NULL AND taken_at IS NOT NULL;
    CREATE INDEX assets_burst ON assets(burst_id) WHERE burst_id IS NOT NULL;
    CREATE TABLE ml_done(
        asset_id TEXT NOT NULL REFERENCES assets(id) ON DELETE CASCADE,
        job INT NOT NULL,
        model TEXT NOT NULL,
        content_id TEXT NOT NULL,
        at INT NOT NULL,
        PRIMARY KEY(asset_id, job)) WITHOUT ROWID;
    UPDATE asset_paths SET rekey = 1
        WHERE asset_id IN (SELECT id FROM assets WHERE kind = 'image');
    "#,
    // 6: XMP sidecar tracking (docs/specs/tagging.md AC-TAG-13..17).
    r#"
    CREATE TABLE sidecars(
        root_id INT NOT NULL REFERENCES roots(id) ON DELETE CASCADE,
        rel_path BLOB NOT NULL,
        name INT NOT NULL,
        size INT NOT NULL,
        mtime INT NOT NULL,
        written_hash BLOB,
        PRIMARY KEY(root_id, rel_path, name)) WITHOUT ROWID;
    "#,
];

/// The catalog key used by tags, bursts, and ML state for an asset.
// ponytail: PR #72 is not merged yet; key on today's assets.id until identity::resolve supplies
// the permanent item id, then swap here.
pub fn item_key(id: &Id) -> String {
    ident::hex(id)
}

/// Why the catalog did not open.
#[derive(Debug)]
pub enum Error {
    /// SQLite's own error.
    Sql(rusqlite::Error),
    /// The file was made by a newer Lucidra (its `user_version` is past [`MIGRATIONS`]).
    Newer(u32),
    /// The data folder could not be made, or the damaged file could not be moved aside.
    Io(std::io::Error),
    /// The file failed `quick_check` (its words), or SQLite says it is not a database.
    Damaged(String),
    /// Another Lucidra has this catalog open (the single-instance guard: `library.lock`).
    InUse,
}

impl Error {
    /// The file itself is damaged: only then is it moved aside (never on a lock, a full disk, a
    /// read-only folder or an I/O error: those are shown, and the catalog is left as it is).
    pub fn is_damage(&self) -> bool {
        match self {
            Error::Damaged(_) => true,
            Error::Sql(rusqlite::Error::SqliteFailure(e, _)) => matches!(
                e.code,
                rusqlite::ErrorCode::DatabaseCorrupt | rusqlite::ErrorCode::NotADatabase
            ),
            _ => false,
        }
    }
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::Sql(e) => write!(f, "database error: {e}"),
            Error::Newer(v) => write!(f, "made by a newer Lucidra (schema {v})"),
            Error::Io(e) => write!(f, "{e}"),
            Error::Damaged(why) => write!(f, "damaged: {why}"),
            Error::InUse => write!(f, "another Lucidra has the library open"),
        }
    }
}

impl std::error::Error for Error {}

impl From<rusqlite::Error> for Error {
    fn from(e: rusqlite::Error) -> Error {
        Error::Sql(e)
    }
}

/// What opening found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Opened {
    /// The catalog was there and checks out (or is new).
    Fine,
    /// The file failed the integrity check: it was moved aside (to the path given) and a new
    /// catalog made. The user's media were never touched; a rescan fills it again.
    Replaced(PathBuf),
}

/// Now, UTC milliseconds.
pub fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as i64)
}

fn configure(conn: &Connection, busy: Duration) -> rusqlite::Result<()> {
    // first: every statement after it (the journal mode change too) waits for a lock instead of
    // failing at once
    conn.busy_timeout(busy)?;
    // WAL + NORMAL: a crash or a kill never corrupts (the last commit may be lost on power cut,
    // which a rescan restores); readers never block the writer.
    conn.pragma_update(None, "journal_mode", "WAL")?;
    conn.pragma_update(None, "synchronous", "NORMAL")?;
    conn.pragma_update(None, "foreign_keys", "ON")?;
    // checkpoints fsync: one per 32 MB of log instead of SQLite's 4 MB (measured: a 100k index
    // spent most of its time in checkpoints); the writer checkpoints after every scan anyway
    conn.pragma_update(None, "wal_autocheckpoint", WAL_PAGES)?;
    Ok(())
}

/// Pages of write-ahead log before SQLite checkpoints by itself (4 KiB pages: 32 MB).
pub const WAL_PAGES: u32 = 8192;

/// The writer's connection to `dir/library.db`: made if missing, checked (`quick_check`), moved
/// aside and remade when the file is damaged, migrated to the newest schema. Any other failure
/// (another program holds a lock, a full disk, a read-only folder) is returned and the file left
/// alone. `busy`: how long to wait for another connection's lock. Blocking: the `lucidra-db`
/// thread calls it, never the UI thread.
pub fn open(dir: &Path, busy: Duration) -> Result<(Writer, Opened), Error> {
    std::fs::create_dir_all(dir).map_err(Error::Io)?;
    let lock = single_instance(dir, busy)?;
    let path = dir.join(FILE);
    let mut opened = Opened::Fine;
    let conn = match open_checked(&path, busy) {
        Ok(c) => c,
        Err(e) if e.is_damage() && path.exists() => {
            // the damaged file and its log move together (the log may hold committed
            // transactions: kept for recovery, never deleted)
            let aside = dir.join(format!("{FILE}.corrupt-{}", now_ms()));
            std::fs::rename(&path, &aside).map_err(Error::Io)?;
            for ext in ["-wal", "-shm"] {
                let from = dir.join(format!("{FILE}{ext}"));
                if from.exists() {
                    let mut to = aside.clone().into_os_string();
                    to.push(ext);
                    std::fs::rename(&from, to).map_err(Error::Io)?;
                }
            }
            opened = Opened::Replaced(aside);
            open_checked(&path, busy)?
        }
        Err(e) => return Err(e),
    };
    let device = device_id(&conn)?;
    // what the running scans saw: a temporary table (memory / temp file, never the log), so an
    // unchanged rescan writes nothing to the catalog (100k paths: no 34 MB of log per start)
    conn.execute_batch(
        "CREATE TEMP TABLE IF NOT EXISTS seen(root INT, rel BLOB, PRIMARY KEY(root, rel)) WITHOUT ROWID",
    )?;
    Ok((
        Writer {
            conn,
            device,
            _lock: lock,
        },
        opened,
    ))
}

/// Locks `dir/library.lock` (waits up to `busy` for it: a library just dropped in this process
/// lets go a moment later). A second Lucidra on the same catalog gets [`Error::InUse`] instead of
/// fighting the first for the write lock.
fn single_instance(dir: &Path, busy: Duration) -> Result<File, Error> {
    let file = std::fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(dir.join(LOCK))
        .map_err(Error::Io)?;
    let end = Instant::now() + busy;
    loop {
        match file.try_lock() {
            Ok(()) => return Ok(file),
            Err(std::fs::TryLockError::WouldBlock) if Instant::now() < end => {
                std::thread::sleep(Duration::from_millis(20));
            }
            Err(std::fs::TryLockError::WouldBlock) => return Err(Error::InUse),
            Err(std::fs::TryLockError::Error(e)) => return Err(Error::Io(e)),
        }
    }
}

fn open_checked(path: &Path, busy: Duration) -> Result<Connection, Error> {
    let conn = Connection::open(path)?;
    configure(&conn, busy)?;
    let ok: String = conn.query_row("PRAGMA quick_check", [], |r| r.get(0))?;
    if ok != "ok" {
        return Err(Error::Damaged(ok));
    }
    migrate(&conn)?;
    Ok(conn)
}

/// Runs the migrations past `user_version`, each in its own transaction, with foreign keys off
/// meanwhile (a table rebuild drops the old table: with them on, the drop would cascade to the
/// paths), checked before each commit.
pub fn migrate(conn: &Connection) -> Result<(), Error> {
    let at: u32 = conn.query_row("PRAGMA user_version", [], |r| r.get(0))?;
    if at as usize > MIGRATIONS.len() {
        return Err(Error::Newer(at));
    }
    if at as usize == MIGRATIONS.len() {
        return backfill_later(conn);
    }
    conn.pragma_update(None, "foreign_keys", "OFF")?;
    let ran = (|| -> Result<(), Error> {
        for (i, sql) in MIGRATIONS.iter().enumerate().skip(at as usize) {
            let tx = conn.unchecked_transaction()?;
            tx.execute_batch(sql)?;
            let broken = tx
                .prepare("PRAGMA foreign_key_check")?
                .query([])?
                .next()?
                .is_some();
            if broken {
                return Err(Error::Damaged(format!(
                    "migration {} broke a reference",
                    i + 1
                )));
            }
            tx.pragma_update(None, "user_version", (i + 1) as u32)?;
            tx.commit()?;
        }
        Ok(())
    })();
    conn.pragma_update(None, "foreign_keys", "ON")?;
    ran?;
    backfill_later(conn)
}

/// Builds the search index if it is not built yet. A failure does not stop the catalog from
/// opening: the flag stays, searches answer "not ready" and the next open tries again.
// ponytail: retried at the next open only; retry after a scan too if opens are rare.
#[allow(clippy::unnecessary_wraps)]
fn backfill_later(conn: &Connection) -> Result<(), Error> {
    let _ = search::fts::backfill(conn);
    Ok(())
}

/// This install's id in the change log (made once, kept in `meta`).
fn device_id(conn: &Connection) -> rusqlite::Result<String> {
    if let Some(id) = conn
        .query_row("SELECT value FROM meta WHERE key = 'device_id'", [], |r| {
            r.get(0)
        })
        .optional()?
    {
        return Ok(id);
    }
    // (no RNG crate: the clock, the process and an address hashed; unique enough per install)
    let seed = format!(
        "{:?}{}{:p}",
        SystemTime::now(),
        std::process::id(),
        &conn as *const _
    );
    let id = ident::hex(blake3::hash(seed.as_bytes()).as_bytes())[..32].to_string();
    conn.execute(
        "INSERT INTO meta(key, value) VALUES('device_id', ?1)",
        params![id],
    )?;
    Ok(id)
}

/// A read-only connection (catalog loads, the indexer's lookups). WAL lets it read while the
/// writer writes.
pub fn open_reader(dir: &Path) -> rusqlite::Result<Connection> {
    let conn = Connection::open_with_flags(
        dir.join(FILE),
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )?;
    conn.busy_timeout(BUSY)?;
    Ok(conn)
}

/// A library folder as the database has it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Root {
    pub id: i64,
    pub path: PathBuf,
    pub added_at: i64,
    pub last_scan_at: Option<i64>,
}

/// What the indexer found for one file.
#[derive(Debug, Clone, PartialEq)]
pub struct Facts {
    pub id: Id,
    pub kind: Kind,
    pub ext: String,
    pub size: u64,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub orientation: Option<u8>,
    pub duration_ms: Option<u64>,
    /// When it was taken (wall clock seconds, EXIF), else `None`.
    pub taken_at: Option<i64>,
    /// EXIF `SubSecTimeOriginal`, 0..=999.
    pub taken_sub_ms: Option<u16>,
    pub modified_at: i64,
    pub camera: Option<String>,
    pub lens: Option<String>,
    pub is_screenshot: bool,
    pub is_selfie: bool,
    pub title: Option<String>,
    pub artist: Option<String>,
    pub album: Option<String>,
    pub track_no: Option<u32>,
    pub disc_no: Option<u32>,
    pub year: Option<u32>,
    pub genre: Option<String>,
    pub audio_codec: Option<&'static str>,
}

/// One row from a scan.
#[derive(Debug, Clone, PartialEq)]
pub enum Row {
    /// A new or changed file: its asset and its path.
    Put {
        root: i64,
        rel: PathBuf,
        mtime: i64,
        facts: Box<Facts>,
    },
    /// A new path whose sidecar carries `nyra:AssetId` of a missing item (AC-TAG-16 rule 3b).
    Rejoin {
        root: i64,
        rel: PathBuf,
        mtime: i64,
        facts: Box<Facts>,
        asset_id: String,
    },
    /// An unchanged file: only marked as seen by this scan.
    Seen { root: i64, rel: PathBuf },
}

/// The writer: the one connection that changes the catalog, every change logged.
pub struct Writer {
    conn: Connection,
    device: String,
    /// The single-instance guard (unlocked when the writer is dropped).
    _lock: File,
}

/// Makes the pass re-read and rewrite the sidecar of `asset_id` (size and mtime no longer match what
/// the pass stored; `written_hash` stays, so a foreign edit is still told from our own write).
fn stale_sidecars_of(conn: &Connection, asset_id: &str) -> rusqlite::Result<()> {
    conn.prepare_cached(
        "UPDATE sidecars SET size = -1, mtime = -1 \
         WHERE name = 0 AND EXISTS (\
             SELECT 1 FROM asset_paths p \
             WHERE p.root_id = sidecars.root_id AND p.rel_path = sidecars.rel_path \
             AND p.asset_id = ?1)",
    )?
    .execute(params![asset_id])?;
    Ok(())
}

/// A JSON string literal of `s` (the change log's payloads; no serde_json in the binary).
fn js(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

impl Writer {
    /// The connection (tests, integrity checks).
    pub fn conn(&self) -> &Connection {
        &self.conn
    }

    pub fn device(&self) -> &str {
        &self.device
    }

    fn log(&self, entity: &str, id: &str, op: &str, payload: Option<&str>) -> rusqlite::Result<()> {
        self.conn
            .prepare_cached(
                "INSERT INTO change_log(entity, entity_id, op, payload, ts, device_id) \
                 VALUES(?1, ?2, ?3, ?4, ?5, ?6)",
            )?
            .execute(params![entity, id, op, payload, now_ms(), self.device])?;
        Ok(())
    }

    /// Moves the write-ahead log into the database and empties it (after a scan: the log does not
    /// linger on disk while the app idles).
    pub fn checkpoint(&self) -> rusqlite::Result<()> {
        self.conn
            .query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |_| Ok(()))
    }

    /// Forgets what a scan of root `id` saw (it was cancelled: nothing is swept).
    pub fn forget(&mut self, id: i64) -> rusqlite::Result<()> {
        self.conn
            .execute("DELETE FROM temp.seen WHERE root = ?1", params![id])
            .map(|_| ())
    }

    /// The roots, oldest first.
    pub fn roots(&self) -> rusqlite::Result<Vec<Root>> {
        roots(&self.conn)
    }

    /// Adds `path` (already absolute) as a root. `Ok(None)`: it is there already.
    pub fn add_root(&mut self, path: &Path) -> rusqlite::Result<Option<Root>> {
        let bytes = pathbytes::to_bytes(path);
        let now = now_ms();
        let tx = self.conn.unchecked_transaction()?;
        let n = tx.execute(
            "INSERT OR IGNORE INTO roots(path, added_at, updated_at) VALUES(?1, ?2, ?2)",
            params![bytes, now],
        )?;
        if n == 0 {
            return Ok(None);
        }
        let id = tx.last_insert_rowid();
        self.log(
            "root",
            &id.to_string(),
            "insert",
            Some(&format!("{{\"path\":{}}}", js(&path.to_string_lossy()))),
        )?;
        tx.commit()?;
        Ok(Some(Root {
            id,
            path: path.to_path_buf(),
            added_at: now,
            last_scan_at: None,
        }))
    }

    /// Removes root `id`, its paths and the assets no other path keeps (the files themselves are
    /// never touched).
    pub fn remove_root(&mut self, id: i64) -> rusqlite::Result<()> {
        let tx = self.conn.unchecked_transaction()?;
        let now = now_ms();
        tx.execute(
            "INSERT INTO change_log(entity, entity_id, op, payload, ts, device_id) \
             SELECT 'asset_path', asset_id, 'delete', NULL, ?2, ?3 FROM asset_paths WHERE root_id = ?1",
            params![id, now, self.device],
        )?;
        let touched = asset_ids(&tx, "root_id = ?1", id)?;
        tx.execute("DELETE FROM asset_paths WHERE root_id = ?1", params![id])?;
        search::fts::reindex_all(&tx, &touched)?;
        tx.execute("DELETE FROM roots WHERE id = ?1", params![id])?;
        self.log("root", &id.to_string(), "delete", None)?;
        self.drop_orphans()?;
        tx.commit()
    }

    /// Marks asset `id` as a favourite (or not), logged. Keyed by the asset's content id, so a
    /// rename or a move keeps it (AC-FAV-1). Returns whether an asset changed.
    pub fn set_favorite(&self, id: &Id, on: bool) -> rusqlite::Result<bool> {
        let id = ident::hex(id);
        let n = self.conn.execute(
            "UPDATE assets SET favorite = ?2, updated_at = ?3 WHERE id = ?1 AND favorite != ?2",
            params![id, i64::from(on), now_ms()],
        )?;
        if n > 0 {
            self.log(
                "asset",
                &id,
                "update",
                Some(&format!("{{\"favorite\":{on}}}")),
            )?;
        }
        Ok(n > 0)
    }

    /// Deletes (and logs) the assets no path refers to any more.
    fn drop_orphans(&self) -> rusqlite::Result<usize> {
        let now = now_ms();
        self.conn.execute(
            "INSERT INTO change_log(entity, entity_id, op, payload, ts, device_id) \
             SELECT 'asset', id, 'delete', NULL, ?1, ?2 FROM assets \
             WHERE NOT EXISTS (SELECT 1 FROM asset_paths p WHERE p.asset_id = assets.id)",
            params![now, self.device],
        )?;
        self.conn.execute(
            "DELETE FROM assets WHERE NOT EXISTS \
             (SELECT 1 FROM asset_paths p WHERE p.asset_id = assets.id)",
            [],
        )
    }

    /// Writes `rows` of a scan in one transaction (every row's path is noted as seen).
    pub fn apply(&mut self, rows: &[Row]) -> rusqlite::Result<()> {
        let tx = self.conn.unchecked_transaction()?;
        let now = now_ms();
        {
            let mut seen =
                tx.prepare_cached("INSERT OR IGNORE INTO temp.seen(root, rel) VALUES(?1, ?2)")?;
            let mut asset = tx.prepare_cached(
                "INSERT OR IGNORE INTO assets(id, kind, ext, size, width, height, aspect, \
                 orientation, duration_ms, taken_at, taken_sub_ms, modified_at, camera_model, \
                 lens, is_screenshot, is_selfie, title, artist, album, track_no, disc_no, year, \
                 genre, audio_codec, updated_at) \
                 VALUES(?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, \
                 ?17, ?18, ?19, ?20, ?21, ?22, ?23, ?24, ?25)",
            )?;
            let mut update_facts = tx.prepare_cached(
                "UPDATE assets SET width = ?2, height = ?3, aspect = ?4, orientation = ?5, \
                 duration_ms = ?6, taken_at = ?7, taken_sub_ms = ?8, modified_at = ?9, \
                 camera_model = ?10, lens = ?11, is_screenshot = ?12, is_selfie = ?13, \
                 title = ?14, artist = ?15, album = ?16, track_no = ?17, disc_no = ?18, \
                 year = ?19, genre = ?20, audio_codec = ?21, updated_at = ?22 WHERE id = ?1",
            )?;
            let mut path = tx.prepare_cached(
                "INSERT INTO asset_paths(asset_id, root_id, rel_path, mtime, size) \
                 VALUES(?1, ?2, ?3, ?4, ?5) \
                 ON CONFLICT(root_id, rel_path) DO UPDATE SET asset_id = excluded.asset_id, \
                 mtime = excluded.mtime, size = excluded.size, rekey = 0",
            )?;
            let mut stale_sidecar = tx.prepare_cached(
                "UPDATE sidecars SET size = -1, mtime = -1 \
                 WHERE root_id = ?1 AND rel_path = ?2 AND name = 0",
            )?;
            let mut find_missing = tx.prepare_cached(
                "SELECT id FROM assets WHERE id = ?1 \
                 AND NOT EXISTS (SELECT 1 FROM asset_paths WHERE asset_id = ?1)",
            )?;
            let mut log = tx.prepare_cached(
                "INSERT INTO change_log(entity, entity_id, op, payload, ts, device_id) \
                 VALUES(?1, ?2, ?3, ?4, ?5, ?6)",
            )?;
            let device = self.device.as_str();
            for row in rows {
                match row {
                    Row::Seen { root, rel } => {
                        seen.execute(params![root, pathbytes::to_bytes(rel)])?;
                    }
                    Row::Put {
                        root,
                        rel,
                        mtime,
                        facts: f,
                    } => {
                        let id = item_key(&f.id);
                        apply_put(
                            &tx,
                            &mut asset,
                            &mut update_facts,
                            &mut path,
                            &mut stale_sidecar,
                            &mut seen,
                            &mut log,
                            device,
                            now,
                            *root,
                            rel,
                            *mtime,
                            f,
                            &id,
                        )?;
                    }
                    Row::Rejoin {
                        root,
                        rel,
                        mtime,
                        facts: f,
                        asset_id,
                    } => {
                        let missing: Option<String> = find_missing
                            .query_row(params![asset_id], |r| r.get(0))
                            .optional()?;
                        let id = missing.unwrap_or_else(|| item_key(&f.id));
                        apply_put(
                            &tx,
                            &mut asset,
                            &mut update_facts,
                            &mut path,
                            &mut stale_sidecar,
                            &mut seen,
                            &mut log,
                            device,
                            now,
                            *root,
                            rel,
                            *mtime,
                            f,
                            &id,
                        )?;
                    }
                }
            }
            let burst_changed = crate::categories::bursts::update(&tx, rows)?;
            search::fts::reindex_all(&tx, &burst_changed)?;
            for id in &burst_changed {
                stale_sidecars_of(&tx, id)?;
            }
        }
        tx.commit()
    }

    /// The tags of these items changed (model, user, burst, rule): their sidecars are rewritten by
    /// the next XMP pass. The one place every tag writer calls (docs/research/2026-12-18-breaker-review.md:
    /// an edit after the first write never reached the `.xmp`).
    pub fn mark_tags_changed(&mut self, asset_ids: &[String]) -> rusqlite::Result<()> {
        let tx = self.conn.unchecked_transaction()?;
        for id in asset_ids {
            stale_sidecars_of(&tx, id)?;
        }
        tx.commit()
    }

    /// Marks previously written sidecars (`name = 0`) for recheck against current tags without
    /// discarding `written_hash`.
    pub fn mark_sidecars_recheck(&mut self) -> rusqlite::Result<()> {
        self.conn
            .execute(
                "UPDATE sidecars SET size = -1, mtime = -1 WHERE name = 0",
                [],
            )
            .map(|_| ())
    }

    /// Persists a batch of XMP sidecar reads/writes (keywords, rejections, `sidecars` metadata) in
    /// one transaction, reindexing FTS for any asset whose tags changed. Returns `true` if any
    /// keywords or rejections changed.
    pub fn apply_xmp(&mut self, batch: &crate::xmp::pass::DbBatch) -> rusqlite::Result<bool> {
        let tx = self.conn.unchecked_transaction()?;
        let mut touched = Vec::new();
        {
            let mut upsert = tx.prepare_cached(
                "INSERT INTO sidecars(root_id, rel_path, name, size, mtime, written_hash) \
                 VALUES(?1, ?2, ?3, ?4, ?5, ?6) \
                 ON CONFLICT(root_id, rel_path, name) DO UPDATE SET \
                 size = excluded.size, mtime = excluded.mtime, \
                 written_hash = coalesce(excluded.written_hash, sidecars.written_hash)",
            )?;
            for s in &batch.sidecar_upserts {
                let hash = s.written_hash.as_ref().map(|h| &h[..]);
                upsert.execute(params![
                    s.root_id, s.rel_path, s.name, s.size, s.mtime, hash
                ])?;
            }

            let mut rej_upd =
                tx.prepare_cached("UPDATE tags SET rejected = 1 WHERE asset_id = ?1 AND tag = ?2")?;
            let mut rej_ins = tx.prepare_cached(
                "INSERT OR IGNORE INTO tags(asset_id, tag, source, rejected) \
                 VALUES(?1, ?2, 3, 1)",
            )?;
            for (asset_id, cats) in &batch.rejections {
                for &cat in cats {
                    rej_upd.execute(params![asset_id, cat])?;
                    rej_ins.execute(params![asset_id, cat])?;
                }
                touched.push(asset_id.clone());
            }

            let mut del_kw = tx.prepare_cached(
                "DELETE FROM tags WHERE asset_id = ?1 AND source = 3 AND tag LIKE 'kw:%'",
            )?;
            let mut ins_kw = tx.prepare_cached(
                "INSERT OR IGNORE INTO tags(asset_id, tag, source, rejected) \
                 VALUES(?1, ?2, 3, 0)",
            )?;
            for (asset_id, kws) in &batch.keyword_updates {
                del_kw.execute(params![asset_id])?;
                for kw in kws {
                    ins_kw.execute(params![asset_id, format!("kw:{kw}")])?;
                }
                touched.push(asset_id.clone());
            }
        }
        touched.sort();
        touched.dedup();
        if !touched.is_empty() {
            search::fts::reindex_all(&tx, &touched)?;
        }
        tx.commit()?;
        Ok(!touched.is_empty())
    }

    /// After a complete scan of root `id`: the paths it did not see are gone (deleted, logged),
    /// then the assets nothing keeps. Never called for a scan that was cancelled or whose root
    /// was offline ([`Writer::forget`] then).
    pub fn sweep(&mut self, id: i64) -> rusqlite::Result<usize> {
        let tx = self.conn.unchecked_transaction()?;
        let now = now_ms();
        let unseen = "root_id = ?1 AND NOT EXISTS (SELECT 1 FROM temp.seen s \
                      WHERE s.root = asset_paths.root_id AND s.rel = asset_paths.rel_path)";
        tx.execute(
            &format!(
                "INSERT INTO change_log(entity, entity_id, op, payload, ts, device_id) \
                 SELECT 'asset_path', asset_id, 'delete', NULL, ?2, ?3 FROM asset_paths \
                 WHERE {unseen}"
            ),
            params![id, now, self.device],
        )?;
        let touched = asset_ids(&tx, unseen, id)?;
        let gone = tx.execute(
            &format!("DELETE FROM asset_paths WHERE {unseen}"),
            params![id],
        )?;
        tx.execute(
            "DELETE FROM sidecars WHERE root_id = ?1 \
             AND NOT EXISTS (SELECT 1 FROM asset_paths p \
             WHERE p.root_id = sidecars.root_id AND p.rel_path = sidecars.rel_path)",
            params![id],
        )?;
        tx.execute("DELETE FROM temp.seen WHERE root = ?1", params![id])?;
        search::fts::reindex_all(&tx, &touched)?;
        self.drop_orphans()?;
        tx.execute(
            "UPDATE roots SET last_scan_at = ?2, updated_at = ?2 WHERE id = ?1",
            params![id, now],
        )?;
        self.log(
            "root",
            &id.to_string(),
            "update",
            Some("{\"scanned\":true}"),
        )?;
        tx.commit()?;
        Ok(gone)
    }
}

/// The assets with a path where `cond` (one `?1`: the root) holds.
#[allow(clippy::too_many_arguments)]
fn apply_put(
    tx: &Connection,
    asset: &mut rusqlite::CachedStatement<'_>,
    update_facts: &mut rusqlite::CachedStatement<'_>,
    path: &mut rusqlite::CachedStatement<'_>,
    stale_sidecar: &mut rusqlite::CachedStatement<'_>,
    seen: &mut rusqlite::CachedStatement<'_>,
    log: &mut rusqlite::CachedStatement<'_>,
    device: &str,
    now: i64,
    root: i64,
    rel: &Path,
    mtime: i64,
    f: &Facts,
    id: &str,
) -> rusqlite::Result<()> {
    let aspect = match (f.width, f.height) {
        (Some(w), Some(h)) if h > 0 => Some(f64::from(w) / f64::from(h)),
        _ => None,
    };
    let is_screenshot = (f.kind == Kind::Image).then_some(i64::from(f.is_screenshot));
    let is_selfie = (f.kind == Kind::Image).then_some(i64::from(f.is_selfie));
    let new = asset.execute(params![
        id,
        f.kind.as_str(),
        f.ext,
        f.size as i64,
        f.width,
        f.height,
        aspect,
        f.orientation,
        f.duration_ms.map(|d| d as i64),
        f.taken_at,
        f.taken_sub_ms,
        f.modified_at,
        f.camera,
        f.lens,
        is_screenshot,
        is_selfie,
        f.title,
        f.artist,
        f.album,
        f.track_no,
        f.disc_no,
        f.year,
        f.genre,
        f.audio_codec,
        now,
    ])?;
    if new > 0 {
        let payload = format!("{{\"kind\":\"{}\",\"size\":{}}}", f.kind.as_str(), f.size);
        log.execute(params!["asset", id, "insert", payload, now, device])?;
    } else {
        // ponytail: PR #72 replaces this with identity::resolve rule 4a.
        update_facts.execute(params![
            id,
            f.width,
            f.height,
            aspect,
            f.orientation,
            f.duration_ms.map(|d| d as i64),
            f.taken_at,
            f.taken_sub_ms,
            f.modified_at,
            f.camera,
            f.lens,
            is_screenshot,
            is_selfie,
            f.title,
            f.artist,
            f.album,
            f.track_no,
            f.disc_no,
            f.year,
            f.genre,
            f.audio_codec,
            now,
        ])?;
    }
    let rel_bytes = pathbytes::to_bytes(rel);
    path.execute(params![id, root, rel_bytes, mtime, f.size as i64])?;
    stale_sidecar.execute(params![root, rel_bytes])?;
    // the search index row, from every path the asset has (this transaction)
    search::fts::reindex(tx, id)?;
    seen.execute(params![root, rel_bytes])?;
    let payload = format!(
        "{{\"root\":{root},\"path\":{}}}",
        js(&rel.to_string_lossy())
    );
    log.execute(params!["asset_path", id, "upsert", payload, now, device])?;
    Ok(())
}

fn asset_ids(conn: &Connection, cond: &str, root: i64) -> rusqlite::Result<Vec<String>> {
    conn.prepare(&format!(
        "SELECT DISTINCT asset_id FROM asset_paths WHERE {cond}"
    ))?
    .query_map(params![root], |r| r.get(0))?
    .collect()
}

/// The roots in `conn`, oldest first.
pub fn roots(conn: &Connection) -> rusqlite::Result<Vec<Root>> {
    let mut st = conn.prepare("SELECT id, path, added_at, last_scan_at FROM roots ORDER BY id")?;
    let rows = st.query_map([], |r| {
        Ok(Root {
            id: r.get(0)?,
            path: pathbytes::from_bytes(&r.get::<_, Vec<u8>>(1)?),
            added_at: r.get(2)?,
            last_scan_at: r.get(3)?,
        })
    })?;
    rows.collect()
}

/// `PRAGMA integrity_check` (the full check: tests and the forced-kill test).
pub fn integrity_ok(conn: &Connection) -> rusqlite::Result<bool> {
    let s: String = conn.query_row("PRAGMA integrity_check", [], |r| r.get(0))?;
    Ok(s == "ok")
}

#[cfg(test)]
#[path = "db_tests.rs"]
mod tests;
