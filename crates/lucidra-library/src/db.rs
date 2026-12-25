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
use crate::identity::{self, missing};
use crate::kind::Kind;
use crate::pathbytes;
use crate::search;
use crate::trash;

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
    // 5: stable item identity (ADR 0024): the content id beside the permanent item id, missing
    // items, the OS file key, the root's volume, gone paths. No file is read.
    identity::MIGRATION,
    // 6: TAG-RULES schema (docs/specs/tagging.md, ADR 0022).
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
    // 7: XMP sidecar tracking (docs/specs/tagging.md AC-TAG-13..17).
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
    // 8: PEOPLE schema (docs/specs/people.md): people, faces (keyed on the permanent assets.id),
    // face_rejects.
    crate::people::MIGRATION,
    // 9: Nyra's own 30-day Trash (docs/specs/trash.md): one row per file moved to the OS trash.
    trash::MIGRATION,
    // 10: a stored sort date (search perf): `catalog::DATE_SQL` was an expression with a subquery, so
    // every search sorted the whole table before LIMIT (100k: 50 ms). Kept by triggers, read by an index.
    r#"
    ALTER TABLE assets ADD COLUMN sort_date INT;
    UPDATE assets SET sort_date = coalesce(assets.taken_at, m.mt / 1000, assets.modified_at / 1000)
        FROM (SELECT asset_id, min(mtime) AS mt FROM asset_paths GROUP BY asset_id) AS m
        WHERE m.asset_id = assets.id;
    UPDATE assets SET sort_date = coalesce(taken_at, modified_at / 1000) WHERE sort_date IS NULL;
    CREATE INDEX assets_sort ON assets(sort_date DESC, id) WHERE missing_since IS NULL;
    CREATE INDEX assets_kind_sort ON assets(kind, sort_date DESC, id) WHERE missing_since IS NULL;
    CREATE TRIGGER assets_sort_ins AFTER INSERT ON assets BEGIN
        UPDATE assets SET sort_date = coalesce(NEW.taken_at, (SELECT min(p.mtime) FROM asset_paths p
            WHERE p.asset_id = NEW.id) / 1000, NEW.modified_at / 1000) WHERE id = NEW.id; END;
    CREATE TRIGGER assets_sort_upd AFTER UPDATE OF taken_at, modified_at ON assets BEGIN
        UPDATE assets SET sort_date = coalesce(NEW.taken_at, (SELECT min(p.mtime) FROM asset_paths p
            WHERE p.asset_id = NEW.id) / 1000, NEW.modified_at / 1000) WHERE id = NEW.id; END;
    CREATE TRIGGER paths_sort_ins AFTER INSERT ON asset_paths BEGIN
        UPDATE assets SET sort_date = coalesce(taken_at, (SELECT min(p.mtime) FROM asset_paths p
            WHERE p.asset_id = assets.id) / 1000, modified_at / 1000) WHERE id = NEW.asset_id; END;
    CREATE TRIGGER paths_sort_upd AFTER UPDATE OF mtime, asset_id ON asset_paths BEGIN
        UPDATE assets SET sort_date = coalesce(taken_at, (SELECT min(p.mtime) FROM asset_paths p
            WHERE p.asset_id = assets.id) / 1000, modified_at / 1000) WHERE id IN (NEW.asset_id, OLD.asset_id); END;
    CREATE TRIGGER paths_sort_del AFTER DELETE ON asset_paths BEGIN
        UPDATE assets SET sort_date = coalesce(taken_at, (SELECT min(p.mtime) FROM asset_paths p
            WHERE p.asset_id = assets.id) / 1000, modified_at / 1000) WHERE id = OLD.asset_id; END;
    "#,
    // 11: the rejected tags alone. "Not rejected" is asked by every rule category; without it each
    // question read the whole tags table (300k rows: 50 ms of the Categories page's numbers).
    "CREATE INDEX tags_rejected ON tags(tag, asset_id) WHERE rejected = 1;",
    // 12: the screenshot rule no longer guesses by size (wallpapers): what it marked is read again
    // by the next scan.
    "UPDATE asset_paths SET rekey = 1
        WHERE asset_id IN (SELECT id FROM assets WHERE is_screenshot = 1);",
    // 13: a music server's playlists (docs/specs/music-servers.md). `songs`: the assets' ids (32 bytes each) in
    // the playlist's order, whether or not the catalog has them (yet). They go with their root.
    "CREATE TABLE playlists(
        root_id INT NOT NULL REFERENCES roots(id) ON DELETE CASCADE,
        id TEXT NOT NULL,
        name TEXT NOT NULL,
        stamp TEXT,
        songs BLOB NOT NULL,
        PRIMARY KEY(root_id, id)) WITHOUT ROWID;",
    // 14: the videos whose length was not known are read again (Matroska and AVI are read now). Films
    // (docs/specs/films.md): the user's word on an item (NULL: none) and whether it was watched to its end,
    // the folders marked as films (absolute paths), and the paths, without extension, that have a film's `.nfo`.
    "UPDATE asset_paths SET rekey = 1
        WHERE asset_id IN (SELECT id FROM assets WHERE kind = 'video' AND duration_ms IS NULL);
    CREATE TABLE film_words(
        asset_id TEXT PRIMARY KEY REFERENCES assets(id) ON DELETE CASCADE,
        film INT,
        seen INT NOT NULL DEFAULT 0) WITHOUT ROWID;
    CREATE TABLE film_folders(path BLOB PRIMARY KEY) WITHOUT ROWID;
    CREATE TABLE film_notes(
        root_id INT NOT NULL REFERENCES roots(id) ON DELETE CASCADE,
        stem BLOB NOT NULL,
        PRIMARY KEY(root_id, stem)) WITHOUT ROWID;",
];

/// SQL that takes a catalog back to schema 4 (tests make the catalogs of older versions with it,
/// then set `user_version`; the next open migrates them forward). Newer migrations are undone
/// first (14: the films' tables; 13: playlists; 10: sort_date; 9: trash; 8: people; 7: sidecars; 6: tags, ml_done, the facts columns), then 5.
#[doc(hidden)]
pub const UNDO_MIGRATION_5: &str = "
    DROP TABLE film_notes;
    DROP TABLE film_folders;
    DROP TABLE film_words;
    DROP TABLE playlists;
    DROP TRIGGER paths_sort_del;
    DROP TRIGGER paths_sort_upd;
    DROP TRIGGER paths_sort_ins;
    DROP TRIGGER assets_sort_upd;
    DROP TRIGGER assets_sort_ins;
    DROP INDEX assets_kind_sort;
    DROP INDEX assets_sort;
    ALTER TABLE assets DROP COLUMN sort_date;
    DROP TABLE trash;
    DROP TABLE face_rejects;
    DROP TABLE faces;
    DROP TABLE people;
    DROP TABLE sidecars;
    DROP TABLE ml_done;
    DROP TABLE tags;
    DROP INDEX assets_burst;
    DROP INDEX assets_camera_taken;
    ALTER TABLE assets DROP COLUMN is_selfie;
    ALTER TABLE assets DROP COLUMN taken_sub_ms;
    ALTER TABLE roots DROP COLUMN smart;
    DROP TABLE gone_paths;
    DROP INDEX assets_content;
    DROP INDEX assets_missing;
    DROP INDEX asset_paths_file;
    ALTER TABLE assets DROP COLUMN content_id;
    ALTER TABLE assets DROP COLUMN missing_since;
    ALTER TABLE roots DROP COLUMN volume;
    ALTER TABLE asset_paths DROP COLUMN file_key;";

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
    conn.set_prepared_statement_cache_capacity(64);
    conn.execute_batch(
        "CREATE TEMP TABLE IF NOT EXISTS seen(root INT, rel BLOB, PRIMARY KEY(root, rel)) WITHOUT ROWID",
    )?;
    Ok((
        Writer {
            conn,
            device,
            _lock: lock,
            held: Vec::new(),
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
    /// A new or changed file: its facts, and the item they belong to ([`identity`] decides).
    Put {
        root: i64,
        rel: PathBuf,
        mtime: i64,
        facts: Box<Facts>,
        /// The OS's key of the file ([`identity::filekey`]), when it gives one.
        key: Option<Vec<u8>>,
    },
    /// A path the catalog already knows the file of (it came back, or was renamed or moved: same
    /// size and time, same OS key): it joins its item and nothing was read.
    Rejoin {
        root: i64,
        rel: PathBuf,
        mtime: i64,
        size: u64,
        key: Option<Vec<u8>>,
    },
    /// A new path whose sidecar carries `nyra:AssetId` of an item (AC-TAG-16 rule 3b): when that
    /// item is missing, the path is its file again (the user's data comes back); else it is a
    /// [`Row::Put`].
    Claim {
        root: i64,
        rel: PathBuf,
        mtime: i64,
        facts: Box<Facts>,
        key: Option<Vec<u8>>,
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
    /// Changed files [`identity::put`] held back until the scan has seen every path (settled by
    /// [`Writer::sweep`]; dropped by [`Writer::forget`], the next scan reads them again).
    held: Vec<Row>,
}

/// Makes the pass re-read and rewrite the sidecar of `asset_id` (size and mtime no longer match what
/// the pass stored; `written_hash` stays, so a foreign edit is still told from our own write).
pub(crate) fn stale_sidecars_of(conn: &Connection, asset_id: &str) -> rusqlite::Result<()> {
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
pub(crate) fn js(s: &str) -> String {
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

/// One `change_log` row (every mutation writes one; Phase 7 sync replays them).
pub(crate) fn log_change(
    conn: &Connection,
    device: &str,
    entity: &str,
    id: &str,
    op: &str,
    payload: Option<&str>,
) -> rusqlite::Result<()> {
    conn.prepare_cached(
        "INSERT INTO change_log(entity, entity_id, op, payload, ts, device_id) \
         VALUES(?1, ?2, ?3, ?4, ?5, ?6)",
    )?
    .execute(params![entity, id, op, payload, now_ms(), device])?;
    Ok(())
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
        log_change(&self.conn, &self.device, entity, id, op, payload)
    }

    /// Moves the write-ahead log into the database and empties it (after a scan: the log does not
    /// linger on disk while the app idles).
    pub fn checkpoint(&self) -> rusqlite::Result<()> {
        self.conn
            .query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |_| Ok(()))
    }

    /// Forgets what a scan of root `id` saw (it was cancelled: nothing is swept).
    pub fn forget(&mut self, id: i64) -> rusqlite::Result<()> {
        self.held
            .retain(|r| !matches!(r, Row::Put { root, .. } if *root == id));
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

    /// Removes root `id` and its paths. The items no other path keeps are not deleted: they go
    /// missing (hidden, their data kept) and come back when the folder is added again within the
    /// grace period ([`missing::GRACE_MS`]). The files themselves are never touched.
    pub fn remove_root(&mut self, id: i64) -> rusqlite::Result<()> {
        let tx = self.conn.unchecked_transaction()?;
        missing::retire(&tx, &self.device, "root_id = ?1", id, now_ms())?;
        tx.execute("DELETE FROM roots WHERE id = ?1", params![id])?;
        self.log("root", &id.to_string(), "delete", None)?;
        tx.commit()
    }

    /// Deletes every missing item now ("Forget"): the one way to lose them before the grace period
    /// ends, and only the user asks for it. Returns how many.
    pub fn forget_missing(&mut self) -> rusqlite::Result<usize> {
        let tx = self.conn.unchecked_transaction()?;
        let n = missing::forget_missing(&tx, &self.device)?;
        tx.commit()?;
        Ok(n)
    }

    /// Writes one tagging result (all of it or nothing, ADR 0022 §6).
    pub fn tag(&mut self, w: &crate::tagging::store::Write) -> rusqlite::Result<()> {
        let tx = self.conn.unchecked_transaction()?;
        crate::tagging::store::apply(&tx, w, now_ms())?;
        tx.commit()
    }

    /// Writes one faces result (one transaction per item, `people::store`).
    pub fn tag_faces(&mut self, w: &crate::tagging::store::FaceWrite) -> rusqlite::Result<()> {
        use crate::tagging::store::FaceOutcome;
        match &w.outcome {
            FaceOutcome::Found(f) => {
                crate::people::store::record_asset_faces(self, &w.item, &w.model, &w.content_id, f)
                    .map(|_| ())
            }
            FaceOutcome::Unreadable => crate::people::store::record_asset_faces(
                self,
                &w.item,
                &w.model,
                &w.content_id,
                &[],
            )
            .map(|_| ()),
            FaceOutcome::Unchanged => {
                crate::people::store::faces_unchanged(self, &w.item, &w.model, &w.content_id)
            }
        }
    }

    /// Whether root `id`'s files are tagged (Settings › Library › Smart categories › Folders).
    /// Its existing tags stay either way (AC-TAG-6f).
    pub fn set_smart_root(&self, id: i64, on: bool) -> rusqlite::Result<()> {
        self.conn.execute(
            "UPDATE roots SET smart = ?2, updated_at = ?3 WHERE id = ?1 AND smart != ?2",
            params![id, i64::from(on), now_ms()],
        )?;
        Ok(())
    }

    /// Marks item `id` as a favourite (or not), logged. Keyed by the item's permanent id, so a
    /// rename, a move or an edit keeps it (AC-FAV-1, AC-ID-1). Returns whether an asset changed.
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

    /// The user's word: item `id` is a film, or is not one.
    pub fn set_film(&self, id: &Id, on: bool) -> rusqlite::Result<()> {
        self.conn.execute(
            "INSERT INTO film_words(asset_id, film) SELECT id, ?2 FROM assets WHERE id = ?1 \
             ON CONFLICT(asset_id) DO UPDATE SET film = excluded.film",
            params![ident::hex(id), on],
        )?;
        Ok(())
    }

    /// Item `id` was watched to its end, or not.
    pub fn set_seen(&self, id: &Id, on: bool) -> rusqlite::Result<()> {
        self.conn.execute(
            "INSERT INTO film_words(asset_id, seen) SELECT id, ?2 FROM assets WHERE id = ?1 \
             ON CONFLICT(asset_id) DO UPDATE SET seen = excluded.seen",
            params![ident::hex(id), on],
        )?;
        Ok(())
    }

    /// What is in the folder `path` is films, or is what it is.
    pub fn set_film_folder(&self, path: &Path, on: bool) -> rusqlite::Result<()> {
        let path = pathbytes::to_bytes(path);
        let sql = match on {
            true => "INSERT OR IGNORE INTO film_folders(path) VALUES(?1)",
            false => "DELETE FROM film_folders WHERE path = ?1",
        };
        self.conn.execute(sql, [path])?;
        Ok(())
    }

    /// The films' notes a whole scan of `root` met; whether they are others than before. What it could not look at
    /// keeps its own.
    pub fn set_film_notes(
        &self,
        root: i64,
        end: &identity::missing::ScanEnd,
    ) -> rusqlite::Result<bool> {
        let tx = self.conn.unchecked_transaction()?;
        let known: std::collections::HashSet<Vec<u8>> = tx
            .prepare("SELECT stem FROM film_notes WHERE root_id = ?1")?
            .query_map([root], |r| r.get(0))?
            .collect::<rusqlite::Result<_>>()?;
        let now: std::collections::HashSet<Vec<u8>> =
            end.notes.iter().map(|p| pathbytes::to_bytes(p)).collect();
        let unseen = |b: &Vec<u8>| {
            let path = pathbytes::from_bytes(b);
            end.unreadable.iter().any(|u| path.starts_with(u))
        };
        let gone: Vec<&Vec<u8>> = known.difference(&now).filter(|b| !unseen(b)).collect();
        let new: Vec<&Vec<u8>> = now.difference(&known).collect();
        for b in &gone {
            tx.execute(
                "DELETE FROM film_notes WHERE root_id = ?1 AND stem = ?2",
                params![root, b],
            )?;
        }
        for b in &new {
            tx.execute(
                "INSERT INTO film_notes(root_id, stem) VALUES(?1, ?2)",
                params![root, b],
            )?;
        }
        tx.commit()?;
        Ok(!gone.is_empty() || !new.is_empty())
    }

    /// Writes `rows` of a scan in one transaction (every row's path is noted as seen).
    pub fn apply(&mut self, rows: &[Row]) -> rusqlite::Result<()> {
        let tx = self.conn.unchecked_transaction()?;
        let cx = identity::Cx {
            conn: &tx,
            device: &self.device,
            now: now_ms(),
            gone: identity::has_gone(&tx)?,
        };
        let mut seen =
            tx.prepare_cached("INSERT OR IGNORE INTO temp.seen(root, rel) VALUES(?1, ?2)")?;
        // (a written file may have new tags to put in its XMP sidecar: the next pass looks again)
        let mut stale_sidecar = tx.prepare_cached(
            "UPDATE sidecars SET size = -1, mtime = -1 \
             WHERE root_id = ?1 AND rel_path = ?2 AND name = 0",
        )?;
        let mut held = Vec::new();
        for row in rows {
            match row {
                Row::Seen { root, rel } => {
                    seen.execute(params![root, pathbytes::to_bytes(rel)])?;
                }
                Row::Put {
                    root,
                    rel,
                    mtime,
                    facts,
                    key,
                } => {
                    let new = identity::NewPath {
                        root: *root,
                        rel,
                        mtime: *mtime,
                        facts,
                        key: key.as_deref(),
                    };
                    if !identity::put(&cx, &new, false)? {
                        held.push(row.clone());
                    }
                    seen.execute(params![root, pathbytes::to_bytes(rel)])?;
                    stale_sidecar.execute(params![root, pathbytes::to_bytes(rel)])?;
                }
                Row::Claim {
                    root,
                    rel,
                    mtime,
                    facts,
                    key,
                    asset_id,
                } => {
                    let new = identity::NewPath {
                        root: *root,
                        rel,
                        mtime: *mtime,
                        facts,
                        key: key.as_deref(),
                    };
                    if !identity::claim(&cx, &new, asset_id)? && !identity::put(&cx, &new, false)? {
                        held.push(row.clone());
                    }
                    seen.execute(params![root, pathbytes::to_bytes(rel)])?;
                    stale_sidecar.execute(params![root, pathbytes::to_bytes(rel)])?;
                }
                Row::Rejoin {
                    root,
                    rel,
                    mtime,
                    size,
                    key,
                } => {
                    if identity::rejoin(&cx, *root, rel, *mtime, *size as i64, key.as_deref())? {
                        seen.execute(params![root, pathbytes::to_bytes(rel)])?;
                    }
                }
            }
        }
        drop(seen);
        drop(stale_sidecar);
        let burst_changed = crate::categories::bursts::update(&tx, rows)?;
        search::fts::reindex_all(&tx, &burst_changed)?;
        // (a new burst changes the keywords a file's sidecar should carry)
        for id in &burst_changed {
            stale_sidecars_of(&tx, id)?;
        }
        tx.commit()?;
        self.held.extend(held);
        Ok(())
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

            for (asset_id, cats) in &batch.rejections {
                for &cat in cats {
                    crate::tagging::store::reject_tag(&tx, asset_id, cat)?;
                }
                touched.push(asset_id.clone());
            }
            for (asset_id, kws) in &batch.keyword_updates {
                crate::tagging::store::replace_keywords(&tx, asset_id, kws)?;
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

    /// After a complete scan of root `id` (`end`: what it saw): the paths it did not see are gone
    /// (kept as gone paths), the items nothing keeps are missing, and what has been missing past
    /// the grace period is deleted. What the scan could not look at is never swept. Never called
    /// for a scan that was cancelled or whose root was offline ([`Writer::forget`] then).
    pub fn sweep(&mut self, id: i64, end: &missing::ScanEnd) -> rusqlite::Result<missing::Swept> {
        let tx = self.conn.unchecked_transaction()?;
        let now = now_ms();
        let cx = identity::Cx {
            conn: &tx,
            device: &self.device,
            now,
            gone: identity::has_gone(&tx)?,
        };
        let (mine, rest) = std::mem::take(&mut self.held)
            .into_iter()
            .partition(|r| matches!(r, Row::Put { root, .. } if *root == id));
        self.held = rest;
        for row in mine {
            if let Row::Put {
                root,
                rel,
                mtime,
                facts,
                key,
            } = &row
            {
                let new = identity::NewPath {
                    root: *root,
                    rel,
                    mtime: *mtime,
                    facts,
                    key: key.as_deref(),
                };
                identity::put(&cx, &new, true)?;
            }
        }
        let out = missing::sweep(&tx, &self.device, id, end, now)?;
        // (a sidecar record whose file has no path any more goes with it)
        tx.execute(
            "DELETE FROM sidecars WHERE root_id = ?1 \
             AND NOT EXISTS (SELECT 1 FROM asset_paths p \
             WHERE p.root_id = sidecars.root_id AND p.rel_path = sidecars.rel_path)",
            params![id],
        )?;
        if matches!(out, missing::Swept::Gone(_)) {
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
        }
        tx.commit()?;
        Ok(out)
    }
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
pub(crate) mod tests;
