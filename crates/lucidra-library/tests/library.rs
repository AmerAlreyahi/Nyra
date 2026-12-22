// SPDX-License-Identifier: GPL-3.0-or-later
//! The library end to end (docs/specs/library-1.md): roots added and refused, a scan into the
//! catalog, the incremental rescan, an offline root, cancelling, and a forced kill during
//! indexing that leaves a consistent database (AC-LIB-2).
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver};
use std::time::{Duration, Instant};

use lucidra_library::{Catalog, Cmd, Event, Library, Options, Progress, Refusal, RootState, db};
use lucidra_media::image::testing::solid_jpeg;

fn temp(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("lucidra-lib-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

/// A folder of `n` tiny JPEGs in a few subfolders (+ files that are not media).
fn media(dir: &Path, n: usize) {
    let jpeg = solid_jpeg(8, 6, [10, 20, 30]);
    for i in 0..n {
        let sub = dir.join(format!("{}", i % 7));
        std::fs::create_dir_all(&sub).unwrap();
        let mut bytes = jpeg.clone();
        bytes.extend_from_slice(&(i as u32).to_le_bytes()); // distinct content, distinct ids
        std::fs::write(sub.join(format!("IMG_{i:05}.jpg")), bytes).unwrap();
    }
    std::fs::write(dir.join("notes.txt"), b"not media").unwrap();
}

struct Harness {
    lib: Library,
    rx: Receiver<Event>,
    catalog: Option<Arc<Catalog>>,
    states: Vec<(i64, RootState)>,
    refused: Vec<Refusal>,
    idle: bool,
    progress: Option<Progress>,
    write_failed: Vec<String>,
    found: Vec<lucidra_library::search::worker::Found>,
    unreadable: Vec<(i64, u64, Vec<PathBuf>)>,
}

impl Harness {
    fn start(data: &Path, scan_on_start: bool) -> Harness {
        Harness::with(
            data,
            Options {
                scan_on_start,
                ..Options::default()
            },
        )
    }

    fn with(data: &Path, options: Options) -> Harness {
        let (tx, rx) = mpsc::channel();
        let lib = Library::start(data.to_path_buf(), options, move |e| {
            let _ = tx.send(e);
        });
        Harness {
            lib,
            rx,
            catalog: None,
            states: Vec::new(),
            refused: Vec::new(),
            idle: false,
            progress: None,
            write_failed: Vec::new(),
            found: Vec::new(),
            unreadable: Vec::new(),
        }
    }

    /// Takes events until `done` holds (panics after 30 s).
    fn until(&mut self, what: &str, done: impl Fn(&Harness) -> bool) {
        let end = Instant::now() + Duration::from_secs(30);
        while !done(self) {
            let left = end.saturating_duration_since(Instant::now());
            match self.rx.recv_timeout(left) {
                Ok(Event::Catalog(c)) => self.catalog = Some(c),
                Ok(Event::Roots(s)) => self.states = s,
                Ok(Event::Refused(r)) => self.refused.push(r),
                Ok(Event::Idle) => self.idle = true,
                Ok(Event::Progress(p)) => {
                    self.idle = false;
                    self.progress = Some(p);
                }
                Ok(Event::WriteFailed(e)) => self.write_failed.push(e),
                Ok(Event::Unreadable {
                    root,
                    count,
                    sample,
                }) => self.unreadable.push((root, count, sample)),
                Ok(Event::Found(f)) => self.found.push(f),
                Ok(
                    Event::Category { .. }
                    | Event::SidecarProgress { .. }
                    | Event::SidecarIdle
                    | Event::SidecarFailed { .. }
                    | Event::TaggedPhotos(_)
                    | Event::Trash(_)
                    | Event::TrashRows(..)
                    | Event::SmartRoots(_)
                    | Event::People(_)
                    | Event::PeopleDone(_),
                ) => {}
                Ok(Event::InUse) => panic!("the catalog is in use"),
                Ok(Event::Opened(r)) => assert!(r.is_ok(), "opened: {r:?}"),
                Err(_) => panic!("timed out waiting for {what}"),
            }
        }
    }

    fn items(&self) -> usize {
        self.catalog.as_ref().map_or(0, |c| c.items.len())
    }

    /// Waits for the scans to end and the catalog to show `n` items.
    fn settle(&mut self, n: usize) {
        self.until(&format!("{n} items"), |h| h.idle && h.items() == n);
    }
}

#[test]
fn ac_lib_1_a_folder_added_is_scanned_into_the_catalog_and_bad_ones_are_refused() {
    let base = temp("add");
    let pics = base.join("Pictures");
    media(&pics, 40);
    let mut h = Harness::start(&base.join("data"), true);
    h.until("first catalog", |h| h.catalog.is_some());
    assert_eq!(h.items(), 0, "a new library is empty");
    h.lib.send(Cmd::AddRoot(pics.clone()));
    h.settle(40);
    let cat = h.catalog.clone().unwrap();
    assert_eq!(cat.roots.len(), 1);
    assert_eq!(cat.timeline.len(), 40);
    assert!(
        cat.path(cat.timeline[0])
            .unwrap()
            // (the stored form: canonical, on Windows without `\\?\`)
            .starts_with(lucidra_library::root_path(&pics).unwrap())
    );
    // refused: the same folder, one inside it, one around it, a file, nothing
    h.lib.send(Cmd::AddRoot(pics.clone()));
    h.lib.send(Cmd::AddRoot(pics.join("3")));
    h.lib.send(Cmd::AddRoot(base.clone()));
    h.lib.send(Cmd::AddRoot(pics.join("notes.txt")));
    h.lib.send(Cmd::AddRoot(base.join("nope")));
    h.until("5 refusals", |h| h.refused.len() == 5);
    assert!(matches!(h.refused[0], Refusal::Duplicate(_)));
    assert!(matches!(h.refused[1], Refusal::Nested { .. }));
    assert!(matches!(h.refused[2], Refusal::Nested { .. }));
    assert!(matches!(h.refused[3], Refusal::NotAFolder(_)));
    assert!(matches!(h.refused[4], Refusal::NotAFolder(_)));
    // removed: its entries leave, its files stay
    let id = cat.roots[0].id;
    h.lib.send(Cmd::RemoveRoot(id));
    h.until("empty catalog", |h| {
        h.items() == 0 && h.catalog.as_ref().unwrap().roots.is_empty()
    });
    assert!(
        pics.join("0").join("IMG_00000.jpg").exists(),
        "files are never touched"
    );
    drop(h);
    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn ac_lib_5_rescan_is_incremental_changes_and_deletions_show() {
    let base = temp("rescan");
    let pics = base.join("p");
    media(&pics, 30);
    let data = base.join("data");
    let mut h = Harness::start(&data, true);
    h.lib.send(Cmd::AddRoot(pics.clone()));
    h.settle(30);
    let log = || -> i64 {
        let c = db::open_reader(&data).unwrap();
        c.query_row("SELECT count(*) FROM change_log", [], |r| r.get(0))
            .unwrap()
    };
    let before = log();
    // nothing changed: the rescan writes no asset and logs nothing
    h.idle = false;
    h.lib.send(Cmd::Rescan(None));
    h.until("idle", |h| h.idle);
    assert_eq!(
        log(),
        before + 1,
        "an unchanged rescan logs only the root's scan time"
    );
    // one deleted, one added, one changed
    std::fs::remove_file(pics.join("0").join("IMG_00000.jpg")).unwrap();
    std::fs::write(pics.join("new.jpeg"), solid_jpeg(3, 3, [200, 0, 0])).unwrap();
    let changed = pics.join("1").join("IMG_00001.jpg");
    std::fs::write(&changed, solid_jpeg(16, 4, [1, 1, 1])).unwrap();
    h.idle = false;
    h.lib.send(Cmd::Rescan(None));
    h.until("rescan", |h| {
        h.idle
            && h.items() == 30
            && h.catalog
                .as_ref()
                .unwrap()
                .items
                .iter()
                .any(|i| i.width == 16)
    });
    let cat = h.catalog.clone().unwrap();
    assert!(cat.items.iter().all(|i| &*i.name != "IMG_00000.jpg"));
    assert!(cat.items.iter().any(|i| &*i.name == "new.jpeg"));
    drop(h);
    let _ = std::fs::remove_dir_all(&base);
}

/// Owner 2026-12-12: quick ids moved to 64 KiB chunks. A catalog made with 1 MiB chunks
/// (schema 2) is re-keyed by its next scan: the path is kept, the asset gets the new id, the old
/// asset is dropped, and each change is in the log.
#[test]
fn owner_2026_12_12_an_old_catalog_is_re_keyed_to_64_kib_ids_by_the_next_scan() {
    let base = temp("rekey");
    let pics = base.join("p");
    std::fs::create_dir_all(&pics).unwrap();
    // 300 KB: past three 64 KiB chunks (the ids differ), under 3 MiB (the old id hashed it whole)
    let mut bytes = solid_jpeg(8, 6, [1, 2, 3]);
    bytes.resize(300_000, 7);
    std::fs::write(pics.join("IMG_1.jpg"), &bytes).unwrap();
    let data = base.join("data");
    let mut h = Harness::start(&data, true);
    h.lib.send(Cmd::AddRoot(pics.clone()));
    h.settle(1);
    let new_id = h.catalog.as_ref().unwrap().items[0].id;
    drop(h);
    let old_id = {
        let mut k = blake3::Hasher::new();
        k.update(&(bytes.len() as u64).to_le_bytes());
        k.update(&bytes);
        *k.finalize().as_bytes()
    };
    assert_ne!(old_id, new_id);
    let hex = lucidra_library::ident::hex;
    // the catalog as the first slice left it: schema 2, the 1 MiB id, no `rekey` column, no search index
    {
        let c = rusqlite_conn(&data);
        c.execute_batch(db::UNDO_MIGRATION_5).unwrap();
        c.execute_batch(&format!(
            "PRAGMA foreign_keys = OFF;
             UPDATE assets SET id = '{old}';
             UPDATE asset_paths SET asset_id = '{old}';
             ALTER TABLE asset_paths DROP COLUMN rekey;
             DELETE FROM change_log;
             DROP TRIGGER search_fts_delete;
             DROP TABLE search_fts;
             DELETE FROM meta WHERE key = 'fts_built';
             PRAGMA user_version = 2;",
            old = hex(&old_id)
        ))
        .unwrap();
    }
    let (root_before, mtime_before): (i64, i64) = rusqlite_conn(&data)
        .query_row("SELECT root_id, mtime FROM asset_paths", [], |r| {
            Ok((r.get(0)?, r.get(1)?))
        })
        .unwrap();
    // the next start (its rescan) re-keys
    let mut h = Harness::start(&data, true);
    h.until("re-keyed", |h| {
        h.idle
            && h.catalog
                .as_ref()
                .is_some_and(|c| c.items.len() == 1 && c.items[0].id == new_id)
    });
    drop(h);
    let c = rusqlite_conn(&data);
    let v: u32 = c
        .query_row("PRAGMA user_version", [], |r| r.get(0))
        .unwrap();
    assert_eq!(v as usize, db::MIGRATIONS.len());
    let assets: Vec<String> = c
        .prepare("SELECT id FROM assets")
        .unwrap()
        .query_map([], |r| r.get(0))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap();
    assert_eq!(
        assets,
        vec![hex(&old_id)],
        "the item keeps its permanent id (ADR 0024): no new asset, no lost favourite"
    );
    let content: String = c
        .query_row("SELECT content_id FROM assets", [], |r| r.get(0))
        .unwrap();
    assert_eq!(content, hex(&new_id), "its content id is the new quick id");
    let path: (String, i64, i64, i64) = c
        .query_row(
            "SELECT asset_id, root_id, mtime, rekey FROM asset_paths",
            [],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        )
        .unwrap();
    assert_eq!(
        path,
        (hex(&old_id), root_before, mtime_before, 0),
        "the path is kept"
    );
    let log: Vec<(String, String, String)> = c
        .prepare("SELECT entity, entity_id, op FROM change_log ORDER BY seq")
        .unwrap()
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap();
    let has = |e: &str, id: &str, op: &str| {
        log.iter()
            .any(|l| (l.0.as_str(), l.1.as_str(), l.2.as_str()) == (e, id, op))
    };
    assert!(has("catalog", "quick_id", "rekey"), "{log:?}");
    assert!(has("asset", &hex(&old_id), "update"), "{log:?}");
    assert!(has("asset_path", &hex(&old_id), "upsert"), "{log:?}");
    assert!(!has("asset", &hex(&old_id), "delete"), "{log:?}");
    assert!(db::integrity_ok(&c).unwrap());
    // and the next rescan finds it unchanged again (no re-key twice)
    let before = log.len();
    drop(c);
    let mut h = Harness::start(&data, true);
    h.until("rescan", |h| h.idle && h.items() == 1);
    drop(h);
    let after: i64 = rusqlite_conn(&data)
        .query_row("SELECT count(*) FROM change_log", [], |r| r.get(0))
        .unwrap();
    assert_eq!(after as usize, before + 1, "only the root's scan time");
    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn ac_lib_8_an_offline_root_keeps_its_entries() {
    let base = temp("offline");
    let drive = base.join("drive");
    media(&drive, 12);
    let data = base.join("data");
    {
        let mut h = Harness::start(&data, true);
        h.lib.send(Cmd::AddRoot(drive.clone()));
        h.settle(12);
    }
    // the drive is unplugged
    let away = base.join("unplugged");
    std::fs::rename(&drive, &away).unwrap();
    let mut h = Harness::start(&data, true);
    h.until("offline", |h| {
        h.idle && h.items() == 12 && h.states.iter().any(|s| s.1 == RootState::Offline)
    });
    // a rescan while it is away changes nothing
    h.idle = false;
    h.lib.send(Cmd::Rescan(None));
    h.until("idle", |h| h.idle);
    assert_eq!(h.items(), 12);
    // plugged back in: online, same entries
    std::fs::rename(&away, &drive).unwrap();
    h.idle = false;
    h.lib.send(Cmd::Rescan(None));
    h.until("online", |h| {
        h.idle && h.states.iter().all(|s| s.1 == RootState::Online)
    });
    assert_eq!(h.items(), 12);
    drop(h);
    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn ac_lib_7_a_scan_can_be_cancelled() {
    let base = temp("cancel");
    let pics = base.join("p");
    const N: usize = 8000;
    media(&pics, N);
    let data = base.join("data");
    let mut h = Harness::start(&data, true);
    h.until("first catalog", |h| h.catalog.is_some());
    h.lib.send(Cmd::AddRoot(pics));
    // cancelled while it runs (after its first progress), not before it starts
    h.until("indexing", |h| {
        h.progress.as_ref().is_some_and(|p| p.done > 0)
    });
    h.lib.send(Cmd::Cancel);
    h.until("idle", |h| h.idle);
    let c = db::open_reader(&data).unwrap();
    let n: i64 = c
        .query_row("SELECT count(*) FROM asset_paths", [], |r| r.get(0))
        .unwrap();
    assert!(
        (n as usize) < N,
        "Cancel did not stop the scan ({n} of {N} written)"
    );
    // what was written stays; a rescan finishes the job
    h.idle = false;
    h.lib.send(Cmd::Rescan(None));
    h.settle(N);
    drop(h);
    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn review_a_folder_added_after_one_was_removed_shows_its_items_at_once() {
    let base = temp("readd");
    let (a, b) = (base.join("a"), base.join("b"));
    media(&a, 5);
    media(&b, 7);
    let mut h = Harness::start(&base.join("data"), true);
    h.lib.send(Cmd::AddRoot(a));
    h.settle(5);
    let id = h.catalog.as_ref().unwrap().roots[0].id;
    h.lib.send(Cmd::RemoveRoot(id));
    h.until("empty", |h| h.items() == 0);
    h.idle = false;
    h.lib.send(Cmd::AddRoot(b));
    h.settle(7);
    assert_ne!(h.catalog.as_ref().unwrap().roots[0].id, id);
    drop(h);
    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn review_a_folder_removed_while_it_is_scanned_leaves_nothing_and_the_next_one_works() {
    let base = temp("removemid");
    let (a, b) = (base.join("a"), base.join("b"));
    media(&a, 6000);
    media(&b, 9);
    let data = base.join("data");
    let mut h = Harness::start(&data, true);
    h.until("first catalog", |h| h.catalog.is_some());
    h.lib.send(Cmd::AddRoot(a.clone()));
    h.until("indexing", |h| {
        h.progress.as_ref().is_some_and(|p| p.done > 0)
    });
    let id = h.progress.as_ref().unwrap().root;
    h.lib.send(Cmd::RemoveRoot(id));
    h.until("idle", |h| h.idle);
    h.idle = false;
    h.lib.send(Cmd::AddRoot(b));
    h.settle(9);
    let c = db::open_reader(&data).unwrap();
    let left: i64 = c
        .query_row(
            "SELECT count(*) FROM asset_paths WHERE root_id = ?1",
            [id],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(
        left, 0,
        "rows of the removed folder's scan were written after it went"
    );
    assert!(
        a.join("0").join("IMG_00000.jpg").exists(),
        "files are never touched"
    );
    drop(h);
    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn review_a_scan_whose_writes_failed_removes_nothing() {
    let base = temp("busysweep");
    let pics = base.join("p");
    const N: usize = 300;
    media(&pics, N);
    let data = base.join("data");
    let mut h = Harness::with(
        &data,
        Options {
            busy: Duration::from_millis(100),
            ..Options::default()
        },
    );
    h.lib.send(Cmd::AddRoot(pics.clone()));
    h.settle(N);
    // every file changed (new rows must be written, not only marked seen) ...
    let later = std::time::SystemTime::now() + Duration::from_secs(5);
    for e in walk_files(&pics) {
        std::fs::File::options()
            .write(true)
            .open(e)
            .unwrap()
            .set_modified(later)
            .unwrap();
    }
    // ... while another program holds the catalog's write lock
    let other = rusqlite_conn(&data);
    other
        .execute_batch("BEGIN IMMEDIATE; INSERT INTO meta(key, value) VALUES('held', '1');")
        .unwrap();
    h.idle = false;
    h.lib.send(Cmd::Rescan(None));
    h.until("a failed write", |h| !h.write_failed.is_empty());
    // the lock goes before the scan ends: a sweep would now succeed and delete what it missed
    other.execute_batch("ROLLBACK").unwrap();
    h.until("idle", |h| h.idle);
    let c = db::open_reader(&data).unwrap();
    let n: i64 = c
        .query_row("SELECT count(*) FROM asset_paths", [], |r| r.get(0))
        .unwrap();
    assert_eq!(
        n as usize, N,
        "files that exist were swept after a failed write"
    );
    drop(h);
    let _ = std::fs::remove_dir_all(&base);
}

fn walk_files(dir: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    for e in std::fs::read_dir(dir).unwrap().flatten() {
        let p = e.path();
        if p.is_dir() {
            out.extend(walk_files(&p));
        } else if p.extension().is_some_and(|x| x == "jpg") {
            out.push(p);
        }
    }
    out
}

/// A plain read-write connection (another program on the catalog).
fn rusqlite_conn(data: &Path) -> db::RawConnection {
    let c = db::RawConnection::open(data.join(db::FILE)).unwrap();
    c.busy_timeout(Duration::from_secs(5)).unwrap();
    c
}

/// The child half of the forced-kill test: indexes `LUCIDRA_KILL_CHILD` until killed.
#[test]
fn kill_child() {
    let Some(dir) = std::env::var_os("LUCIDRA_KILL_CHILD") else {
        return;
    };
    let dir = PathBuf::from(dir);
    let mut h = Harness::start(&dir.join("data"), true);
    h.lib.send(Cmd::AddRoot(dir.join("media")));
    // (killed by the parent long before this ends)
    h.until("never", |_| false);
}

#[test]
fn ac_lib_2_a_forced_kill_during_indexing_leaves_a_consistent_catalog() {
    let base = temp("kill");
    const N: usize = 8000;
    media(&base.join("media"), N);
    let exe = std::env::current_exe().unwrap();
    let count = |sql: &str| -> Option<i64> {
        let c = db::open_reader(&base.join("data")).ok()?;
        c.query_row(sql, [], |r| r.get(0)).ok()
    };
    let mut kills_mid_scan = 0;
    for round in 0..3 {
        let mut child = std::process::Command::new(&exe)
            .args(["--exact", "kill_child", "--nocapture", "--test-threads=1"])
            .env("LUCIDRA_KILL_CHILD", &base)
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .unwrap();
        // kill it once it has written something more than the last round left
        let before = count("SELECT count(*) FROM asset_paths").unwrap_or(0);
        let end = Instant::now() + Duration::from_secs(20);
        while Instant::now() < end
            && count("SELECT count(*) FROM asset_paths").unwrap_or(0) <= before
        {
            std::thread::sleep(Duration::from_millis(2));
        }
        child.kill().unwrap(); // SIGKILL / TerminateProcess: no cleanup runs
        let _ = child.wait();
        let c = db::open_reader(&base.join("data")).unwrap();
        assert!(
            db::integrity_ok(&c).unwrap(),
            "integrity after kill {round}"
        );
        let n: i64 = c
            .query_row("SELECT count(*) FROM asset_paths", [], |r| r.get(0))
            .unwrap();
        let orphans: i64 = c
            .query_row(
                "SELECT count(*) FROM asset_paths p WHERE NOT EXISTS \
                 (SELECT 1 FROM assets a WHERE a.id = p.asset_id)",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(orphans, 0, "every path has its asset");
        if n > before && (n as usize) < N {
            kills_mid_scan += 1;
        }
    }
    assert_eq!(kills_mid_scan, 3, "every kill must land while indexing");
    // the next start finishes the job
    let mut h = Harness::start(&base.join("data"), true);
    h.settle(N);
    drop(h);
    let _ = std::fs::remove_dir_all(&base);
}

/// AC-SR-7: a search through the library thread finds what the indexer wrote, follows a rescan
/// (a file renamed, deleted and added) and answers a stale request with nothing newer than the
/// last one.
#[test]
fn ac_sr_7_search_follows_the_indexer_through_rescans_and_deletions() {
    let base = temp("search");
    let pics = base.join("p");
    media(&pics, 30);
    let data = base.join("data");
    let mut h = Harness::start(&data, true);
    h.lib.send(Cmd::AddRoot(pics.clone()));
    h.settle(30);
    let ask = |h: &mut Harness, generation: u64, text: &str| -> Vec<u32> {
        let cat = h.catalog.clone().unwrap();
        h.found.clear();
        h.lib.search(generation, text.into(), cat);
        h.until("an answer", |h| {
            h.found
                .iter()
                .any(|f| f.generation == generation && f.complete)
        });
        h.found
            .iter()
            .rev()
            .find(|f| f.generation == generation)
            .unwrap()
            .items
            .clone()
    };
    let name_of = |h: &Harness, i: u32| {
        h.catalog.as_ref().unwrap().items[i as usize]
            .name
            .to_string_lossy()
            .into_owned()
    };
    // a word of the file name, by prefix; a folder's name
    let hits = ask(&mut h, 1, "img_0000");
    assert_eq!(hits.len(), 10);
    assert_eq!(ask(&mut h, 2, "IMG_00012").len(), 1);
    // renamed, deleted and added files are found (and not found) after the rescan
    std::fs::rename(
        pics.join("0").join("IMG_00000.jpg"),
        pics.join("0").join("sunset.jpg"),
    )
    .unwrap();
    std::fs::remove_file(pics.join("1").join("IMG_00001.jpg")).unwrap();
    std::fs::write(pics.join("new.jpeg"), solid_jpeg(3, 3, [200, 0, 0])).unwrap();
    h.idle = false;
    h.lib.send(Cmd::Rescan(None));
    h.until("rescan", |h| {
        h.idle
            && h.items() == 30
            && h.catalog
                .as_ref()
                .unwrap()
                .items
                .iter()
                .any(|i| &*i.name == "sunset.jpg")
    });
    let sun = ask(&mut h, 4, "sunset");
    assert_eq!(sun.len(), 1);
    assert_eq!(name_of(&h, sun[0]), "sunset.jpg");
    assert_eq!(ask(&mut h, 5, "IMG_00000").len(), 0);
    assert_eq!(ask(&mut h, 6, "IMG_00001").len(), 0);
    assert_eq!(ask(&mut h, 7, "new").len(), 1);
    // typing fast: only the last request is answered
    let cat = h.catalog.clone().unwrap();
    h.found.clear();
    for (g, t) in [(10, "s"), (11, "su"), (12, "sun")] {
        h.lib.search(g, t.into(), cat.clone());
    }
    h.until("the last", |h| h.found.iter().any(|f| f.generation == 12));
    assert!(h.found.iter().all(|f| f.generation == 12), "{:?}", h.found);
    drop(h);
    let _ = std::fs::remove_dir_all(&base);
}

/// AC-FAV-1, AC-FAV-4: `Cmd::Favorite` is written on the db thread and the next catalog carries
/// it; a rename on disk (to an Arabic name) and a rescan keep it, and so does a restart.
#[test]
fn ac_fav_1_a_favourite_is_written_off_thread_and_survives_a_rename_and_a_restart() {
    let base = temp("fav");
    let pics = base.join("Pictures");
    media(&pics, 5);
    let data = base.join("data");
    let mut h = Harness::start(&data, true);
    h.until("first catalog", |h| h.catalog.is_some());
    h.lib.send(Cmd::AddRoot(pics.clone()));
    h.settle(5);
    let cat = h.catalog.clone().unwrap();
    let first = cat
        .items
        .iter()
        .find(|i| &*i.name == "IMG_00001.jpg")
        .unwrap();
    assert!(!first.favorite);
    h.lib.send(Cmd::Favorite(first.id, true));
    h.until("the marked catalog", |h| {
        h.catalog
            .as_ref()
            .is_some_and(|c| c.items.iter().filter(|i| i.favorite).count() == 1)
    });
    // renamed on disk, to an Arabic name, in another folder: the same content, a new path
    let from = pics.join("1").join("IMG_00001.jpg");
    let to = pics.join("2").join("صورة.jpg");
    std::fs::rename(&from, &to).unwrap();
    h.idle = false;
    h.lib.send(Cmd::Rescan(None));
    h.until("the renamed file", |h| {
        h.idle
            && h.catalog
                .as_ref()
                .is_some_and(|c| c.items.iter().any(|i| &*i.name == "صورة.jpg"))
    });
    let c = h.catalog.clone().unwrap();
    assert_eq!(c.items.len(), 5);
    let marked: Vec<_> = c.items.iter().filter(|i| i.favorite).collect();
    assert_eq!(marked.len(), 1);
    assert_eq!(
        &*marked[0].name, "صورة.jpg",
        "the favourite followed the rename"
    );
    drop(h);
    // a restart reads it from the database
    let mut h = Harness::start(&data, false);
    h.until("the catalog again", |h| {
        h.catalog
            .as_ref()
            .is_some_and(|c| c.items.iter().any(|i| i.favorite))
    });
    h.lib.send(Cmd::Favorite(first.id, false));
    h.until("unmarked", |h| {
        h.catalog
            .as_ref()
            .is_some_and(|c| c.items.iter().all(|i| !i.favorite))
    });
    let _ = std::fs::remove_dir_all(&base);
}

/// AC-ACT-6d: the catalog sums its bytes by kind and by root as it is built (no extra I/O).
#[test]
fn ac_act_6d_catalog_sizes_sum_by_kind_and_root() {
    let base = temp("sizes");
    let pics = base.join("Pictures");
    media(&pics, 40);
    let mut h = Harness::start(&base.join("data"), true);
    h.until("first catalog", |h| h.catalog.is_some());
    h.lib.send(Cmd::AddRoot(pics));
    h.settle(40);
    let cat = h.catalog.clone().unwrap();
    let bytes: u64 = cat.items.iter().map(|i| i.size).sum();
    assert!(bytes > 0);
    assert_eq!(cat.sizes.by_kind, [bytes, 0, 0], "photos only");
    assert_eq!(cat.sizes.by_root, vec![bytes]);
    assert_eq!(cat.sizes.total(), bytes);
}

/// AC-ACT-3c: Pause holds the scan before its next file; Resume lets it go on and finish.
#[test]
fn ac_act_3c_pause_holds_the_scan_and_resume_lets_it_go() {
    let base = temp("pause");
    let pics = base.join("Pictures");
    media(&pics, 40);
    let mut h = Harness::start(&base.join("data"), true);
    h.until("first catalog", |h| h.catalog.is_some());
    h.lib.send(Cmd::Pause);
    h.lib.send(Cmd::AddRoot(pics));
    std::thread::sleep(Duration::from_millis(600));
    while let Ok(e) = h.rx.try_recv() {
        if let Event::Progress(p) = e {
            h.progress = Some(p);
        }
    }
    assert_eq!(h.items(), 0, "nothing is written while paused");
    assert!(h.progress.as_ref().is_none_or(|p| p.done == 0));
    h.lib.send(Cmd::Resume);
    h.settle(40);
}

/// AC-ACT-3c: Stop while paused ends the run at once (the queue is cleared, the hold is let go).
#[test]
fn ac_act_3c_stop_while_paused_ends_the_run() {
    let base = temp("stop-paused");
    let pics = base.join("Pictures");
    media(&pics, 40);
    let mut h = Harness::start(&base.join("data"), true);
    h.until("first catalog", |h| h.catalog.is_some());
    h.lib.send(Cmd::Pause);
    h.lib.send(Cmd::AddRoot(pics));
    std::thread::sleep(Duration::from_millis(300));
    let t = Instant::now();
    h.lib.send(Cmd::Cancel);
    h.idle = false;
    h.until("idle after Stop", |h| h.idle);
    assert!(t.elapsed() < Duration::from_secs(2), "{:?}", t.elapsed());
}

/// AC-ACT-5b: a file that cannot be read is counted and sampled, once per finished scan; a
/// scan with none reports 0 (that clears the notice).
#[cfg(unix)]
#[test]
fn ac_act_5b_unreadable_files_are_reported_per_root() {
    use std::os::unix::fs::PermissionsExt;
    let base = temp("unreadable");
    let pics = base.join("Pictures");
    media(&pics, 5);
    let bad = pics.join("secret.jpg");
    std::fs::write(&bad, solid_jpeg(8, 6, [1, 2, 3])).unwrap();
    std::fs::set_permissions(&bad, std::fs::Permissions::from_mode(0o000)).unwrap();
    if std::fs::File::open(&bad).is_ok() {
        return; // running as root: nothing is unreadable
    }
    let mut h = Harness::start(&base.join("data"), true);
    h.until("first catalog", |h| h.catalog.is_some());
    h.lib.send(Cmd::AddRoot(pics));
    h.settle(5);
    h.until("unreadable event", |h| !h.unreadable.is_empty());
    let (_, count, sample) = h.unreadable.last().unwrap().clone();
    assert_eq!(count, 1);
    assert!(
        sample.len() == 1 && sample[0].ends_with("secret.jpg"),
        "{sample:?}"
    );
    std::fs::set_permissions(&bad, std::fs::Permissions::from_mode(0o644)).unwrap();
}

/// Owner, 2026-12-22 (v0.1.0 test build showed an empty Timeline with no word): a catalog the
/// reader cannot load says so (`Refused(Failed("reading the catalog: …"))`) instead of nothing.
#[test]
fn owner_2026_12_22_a_catalog_that_cannot_be_read_says_so() {
    let base = temp("unreadable-catalog");
    let pics = base.join("p");
    media(&pics, 3);
    let data = base.join("data");
    let mut h = Harness::start(&data, false);
    h.lib.send(Cmd::AddRoot(pics.clone()));
    h.settle(3);
    // the reader's query now fails (as a damaged or foreign-shaped catalog would)
    rusqlite_conn(&data)
        .execute_batch("ALTER TABLE asset_paths RENAME TO asset_paths_gone;")
        .unwrap();
    h.refused.clear();
    h.lib.send(Cmd::Rescan(None));
    h.until("the reader's word", |h| {
        h.refused.iter().any(|r| {
            matches!(r, lucidra_library::Refusal::Failed(w) if w.starts_with("reading the catalog"))
        })
    });
    drop(h);
    let _ = std::fs::remove_dir_all(&base);
}

/// Owner, 2026-12-22: the first start after an upgrade showed an empty Timeline. The preload read
/// the catalog before the writer migrated it, failed on the old schema, and no load followed.
/// A catalog from an older build must show its items on the first start.
#[test]
fn owner_2026_12_22_the_first_start_after_an_upgrade_shows_the_catalog() {
    let base = temp("upgrade-preload");
    let pics = base.join("p");
    const N: usize = 5;
    media(&pics, N);
    let data = base.join("data");
    {
        let mut h = Harness::start(&data, false);
        h.lib.send(Cmd::AddRoot(pics.clone()));
        h.settle(N);
    }
    // the catalog as the previous build left it (schema 4: before stable identity, owner's PC)
    {
        let c = rusqlite_conn(&data);
        c.execute_batch(db::UNDO_MIGRATION_5).unwrap();
        c.execute_batch("PRAGMA user_version = 4;").unwrap();
    }
    // another connection holds the write lock a moment, so the preload surely reads the old
    // schema before the writer can migrate it (a big catalog's migration gives it that time)
    let held = rusqlite_conn(&data);
    held.execute_batch("BEGIN IMMEDIATE;").unwrap();
    let release = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(500));
        held.execute_batch("ROLLBACK;").unwrap();
    });
    let mut h = Harness::start(&data, false);
    h.until("the upgraded catalog's items", |h| h.items() == N);
    release.join().unwrap();
    drop(h);
    let _ = std::fs::remove_dir_all(&base);
}
