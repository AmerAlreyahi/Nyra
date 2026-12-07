// SPDX-License-Identifier: GPL-3.0-or-later
//! The catalog database (PLAN.md §6.2, ADR 0013 §1): SQLite through rusqlite (bundled), WAL,
//! `foreign_keys`, numbered migrations in `user_version`, a quick integrity check on every open,
//! and a `change_log` row for every mutation (PLAN.md §6.1: nothing reads it yet; Phase 7 sync
//! replays it). One connection writes (the `lucidra-db` thread, [`Writer`]); readers open their
//! own read-only connections ([`open_reader`]).
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use rusqlite::{Connection, OpenFlags, OptionalExtension, params};

use crate::ident::{self, Id};
use crate::kind::Kind;
use crate::pathbytes;

/// The catalog's file name in the data dir.
pub const FILE: &str = "library.db";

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
];

/// Why the catalog did not open.
#[derive(Debug)]
pub enum Error {
    /// SQLite's own error.
    Sql(rusqlite::Error),
    /// The file was made by a newer Lucidra (its `user_version` is past [`MIGRATIONS`]).
    Newer(u32),
    /// The data folder could not be made.
    Io(std::io::Error),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::Sql(e) => write!(f, "database error: {e}"),
            Error::Newer(v) => write!(f, "made by a newer Lucidra (schema {v})"),
            Error::Io(e) => write!(f, "{e}"),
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

fn configure(conn: &Connection) -> rusqlite::Result<()> {
    // WAL + NORMAL: a crash or a kill never corrupts (the last commit may be lost on power cut,
    // which a rescan restores); readers never block the writer.
    conn.pragma_update(None, "journal_mode", "WAL")?;
    conn.pragma_update(None, "synchronous", "NORMAL")?;
    conn.pragma_update(None, "foreign_keys", "ON")?;
    // checkpoints fsync: one per 32 MB of log instead of SQLite's 4 MB (measured: a 100k index
    // spent most of its time in checkpoints); the writer checkpoints after every scan anyway
    conn.pragma_update(None, "wal_autocheckpoint", WAL_PAGES)?;
    conn.busy_timeout(std::time::Duration::from_secs(5))?;
    Ok(())
}

/// Pages of write-ahead log before SQLite checkpoints by itself (4 KiB pages: 32 MB).
pub const WAL_PAGES: u32 = 8192;

/// The writer's connection to `dir/library.db`: made if missing, checked (`quick_check`), moved
/// aside and remade when it fails, migrated to the newest schema. Blocking: the `lucidra-db`
/// thread calls it, never the UI thread.
pub fn open(dir: &Path) -> Result<(Writer, Opened), Error> {
    std::fs::create_dir_all(dir).map_err(Error::Io)?;
    let path = dir.join(FILE);
    let mut opened = Opened::Fine;
    let conn = match open_checked(&path) {
        Ok(c) => c,
        Err(Error::Newer(v)) => return Err(Error::Newer(v)),
        Err(_) if path.exists() => {
            let aside = dir.join(format!("{FILE}.corrupt-{}", now_ms()));
            std::fs::rename(&path, &aside).map_err(Error::Io)?;
            for ext in ["-wal", "-shm"] {
                let _ = std::fs::remove_file(dir.join(format!("{FILE}{ext}")));
            }
            opened = Opened::Replaced(aside);
            open_checked(&path)?
        }
        Err(e) => return Err(e),
    };
    let device = device_id(&conn)?;
    // what the running scans saw: a temporary table (memory / temp file, never the log), so an
    // unchanged rescan writes nothing to the catalog (100k paths: no 34 MB of log per start)
    conn.execute_batch(
        "CREATE TEMP TABLE IF NOT EXISTS seen(root INT, rel BLOB, PRIMARY KEY(root, rel)) WITHOUT ROWID",
    )?;
    Ok((Writer { conn, device }, opened))
}

fn open_checked(path: &Path) -> Result<Connection, Error> {
    let conn = Connection::open(path)?;
    configure(&conn)?;
    let ok: String = conn.query_row("PRAGMA quick_check", [], |r| r.get(0))?;
    if ok != "ok" {
        return Err(Error::Sql(rusqlite::Error::SqliteFailure(
            rusqlite::ffi::Error::new(rusqlite::ffi::SQLITE_CORRUPT),
            Some(ok),
        )));
    }
    migrate(&conn)?;
    Ok(conn)
}

/// Runs the migrations past `user_version`, each in its own transaction.
pub fn migrate(conn: &Connection) -> Result<(), Error> {
    let at: u32 = conn.query_row("PRAGMA user_version", [], |r| r.get(0))?;
    if at as usize > MIGRATIONS.len() {
        return Err(Error::Newer(at));
    }
    for (i, sql) in MIGRATIONS.iter().enumerate().skip(at as usize) {
        let tx = conn.unchecked_transaction()?;
        tx.execute_batch(sql)?;
        tx.pragma_update(None, "user_version", (i + 1) as u32)?;
        tx.commit()?;
    }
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
    conn.busy_timeout(std::time::Duration::from_secs(5))?;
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
    pub modified_at: i64,
    pub camera: Option<String>,
    pub title: Option<String>,
    pub artist: Option<String>,
    pub album: Option<String>,
    pub track_no: Option<u32>,
    pub year: Option<u32>,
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
    /// An unchanged file: only marked as seen by this scan.
    Seen { root: i64, rel: PathBuf },
}

/// The writer: the one connection that changes the catalog, every change logged.
pub struct Writer {
    conn: Connection,
    device: String,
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
        tx.execute("DELETE FROM asset_paths WHERE root_id = ?1", params![id])?;
        tx.execute("DELETE FROM roots WHERE id = ?1", params![id])?;
        self.log("root", &id.to_string(), "delete", None)?;
        self.drop_orphans()?;
        tx.commit()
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
                 orientation, duration_ms, taken_at, modified_at, camera_model, title, artist, \
                 album, track_no, year, audio_codec, updated_at) \
                 VALUES(?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, \
                 ?17, ?18, ?19)",
            )?;
            let mut path = tx.prepare_cached(
                "INSERT INTO asset_paths(asset_id, root_id, rel_path, mtime, size) \
                 VALUES(?1, ?2, ?3, ?4, ?5) \
                 ON CONFLICT(root_id, rel_path) DO UPDATE SET asset_id = excluded.asset_id, \
                 mtime = excluded.mtime, size = excluded.size",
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
                        let id = ident::hex(&f.id);
                        let aspect = match (f.width, f.height) {
                            (Some(w), Some(h)) if h > 0 => Some(f64::from(w) / f64::from(h)),
                            _ => None,
                        };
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
                            f.modified_at,
                            f.camera,
                            f.title,
                            f.artist,
                            f.album,
                            f.track_no,
                            f.year,
                            f.audio_codec,
                            now,
                        ])?;
                        if new > 0 {
                            let payload =
                                format!("{{\"kind\":\"{}\",\"size\":{}}}", f.kind.as_str(), f.size);
                            log.execute(params!["asset", id, "insert", payload, now, device])?;
                        }
                        let rel_bytes = pathbytes::to_bytes(rel);
                        path.execute(params![id, root, rel_bytes, mtime, f.size as i64])?;
                        seen.execute(params![root, rel_bytes])?;
                        let payload = format!(
                            "{{\"root\":{root},\"path\":{}}}",
                            js(&rel.to_string_lossy())
                        );
                        log.execute(params!["asset_path", id, "upsert", payload, now, device])?;
                    }
                }
            }
        }
        tx.commit()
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
        let gone = tx.execute(
            &format!("DELETE FROM asset_paths WHERE {unseen}"),
            params![id],
        )?;
        tx.execute("DELETE FROM temp.seen WHERE root = ?1", params![id])?;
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
mod tests {
    use super::*;

    fn temp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("lucidra-db-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        d
    }

    fn facts(id: u8) -> Box<Facts> {
        Box::new(Facts {
            id: [id; 32],
            kind: Kind::Image,
            ext: "jpg".into(),
            size: 10,
            width: Some(4),
            height: Some(3),
            orientation: Some(1),
            duration_ms: None,
            taken_at: Some(100),
            modified_at: 5,
            camera: None,
            title: None,
            artist: None,
            album: None,
            track_no: None,
            year: None,
            audio_codec: None,
        })
    }

    #[test]
    fn ac_lib_2_new_catalog_is_migrated_wal_with_foreign_keys() {
        let dir = temp("new");
        let (w, opened) = open(&dir).unwrap();
        assert_eq!(opened, Opened::Fine);
        let v: u32 = w
            .conn()
            .query_row("PRAGMA user_version", [], |r| r.get(0))
            .unwrap();
        assert_eq!(v as usize, MIGRATIONS.len());
        let mode: String = w
            .conn()
            .query_row("PRAGMA journal_mode", [], |r| r.get(0))
            .unwrap();
        assert_eq!(mode, "wal");
        let fk: i64 = w
            .conn()
            .query_row("PRAGMA foreign_keys", [], |r| r.get(0))
            .unwrap();
        assert_eq!(fk, 1);
        let device = w.device().to_string();
        drop(w);
        // reopening keeps the device id and runs no migration twice
        let (w, _) = open(&dir).unwrap();
        assert_eq!(w.device(), device);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn ac_lib_2_every_mutation_is_logged() {
        let dir = temp("log");
        let (mut w, _) = open(&dir).unwrap();
        let root = w.add_root(Path::new("/media/pics")).unwrap().unwrap();
        assert!(
            w.add_root(Path::new("/media/pics")).unwrap().is_none(),
            "no duplicate"
        );
        let rows = vec![
            Row::Put {
                root: root.id,
                rel: "a.jpg".into(),
                mtime: 1,
                facts: facts(1),
            },
            Row::Put {
                root: root.id,
                rel: "b/c.jpg".into(),
                mtime: 1,
                facts: facts(2),
            },
        ];
        w.apply(&rows).unwrap();
        fn count(w: &Writer, sql: &str) -> i64 {
            w.conn().query_row(sql, [], |r| r.get(0)).unwrap()
        }
        assert_eq!(count(&w, "SELECT count(*) FROM assets"), 2);
        assert_eq!(
            count(
                &w,
                "SELECT count(*) FROM change_log WHERE entity = 'asset' AND op = 'insert'"
            ),
            2
        );
        assert_eq!(
            count(
                &w,
                "SELECT count(*) FROM change_log WHERE entity = 'asset_path'"
            ),
            2
        );
        // the first scan saw both: nothing goes
        assert_eq!(w.sweep(root.id).unwrap(), 0);
        // a second scan sees only a.jpg: b/c.jpg is swept, its asset dropped, both logged
        w.apply(&[Row::Seen {
            root: root.id,
            rel: "a.jpg".into(),
        }])
        .unwrap();
        assert_eq!(w.sweep(root.id).unwrap(), 1);
        assert_eq!(count(&w, "SELECT count(*) FROM assets"), 1);
        assert_eq!(
            count(&w, "SELECT count(*) FROM change_log WHERE op = 'delete'"),
            2
        );
        assert!(count(&w, "SELECT last_scan_at FROM roots") > 0);
        // removing the root removes its paths and assets, logged
        w.remove_root(root.id).unwrap();
        assert_eq!(count(&w, "SELECT count(*) FROM assets"), 0);
        assert_eq!(count(&w, "SELECT count(*) FROM asset_paths"), 0);
        assert_eq!(
            count(
                &w,
                "SELECT count(*) FROM change_log WHERE entity = 'root' AND op = 'delete'"
            ),
            1
        );
        assert!(integrity_ok(w.conn()).unwrap());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn ac_lib_2_a_corrupt_catalog_is_moved_aside_and_remade() {
        let dir = temp("corrupt");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join(FILE),
            b"this is not a database, it is junk of some length",
        )
        .unwrap();
        let (w, opened) = open(&dir).unwrap();
        let Opened::Replaced(aside) = opened else {
            panic!("not replaced")
        };
        assert!(aside.exists());
        assert!(w.roots().unwrap().is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn ac_lib_2_a_newer_schema_is_refused_not_touched() {
        let dir = temp("newer");
        std::fs::create_dir_all(&dir).unwrap();
        {
            let c = Connection::open(dir.join(FILE)).unwrap();
            c.pragma_update(None, "user_version", 99).unwrap();
        }
        assert!(matches!(open(&dir), Err(Error::Newer(99))));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn js_escapes() {
        assert_eq!(js("a\"b\\c\n"), "\"a\\\"b\\\\c\\u000a\"");
    }
}
