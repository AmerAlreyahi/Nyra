// SPDX-License-Identifier: GPL-3.0-or-later
//! The library end to end (docs/specs/library-1.md): roots added and refused, a scan into the
//! catalog, the incremental rescan, an offline root, cancelling, and a forced kill during
//! indexing that leaves a consistent database (AC-LIB-2).
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver};
use std::time::{Duration, Instant};

use lucidra_library::{Catalog, Cmd, Event, Library, Options, Refusal, RootState, db};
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
}

impl Harness {
    fn start(data: &Path, scan_on_start: bool) -> Harness {
        let (tx, rx) = mpsc::channel();
        let lib = Library::start(
            data.to_path_buf(),
            Options {
                scan_on_start,
                ..Options::default()
            },
            move |e| {
                let _ = tx.send(e);
            },
        );
        Harness {
            lib,
            rx,
            catalog: None,
            states: Vec::new(),
            refused: Vec::new(),
            idle: false,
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
                Ok(Event::Progress(_)) => self.idle = false,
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
            .starts_with(std::fs::canonicalize(&pics).unwrap())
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
    media(&pics, 400);
    let mut h = Harness::start(&base.join("data"), true);
    h.until("first catalog", |h| h.catalog.is_some());
    h.lib.send(Cmd::AddRoot(pics));
    h.lib.send(Cmd::Cancel);
    h.until("idle", |h| h.idle);
    drop(h);
    let _ = std::fs::remove_dir_all(&base);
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
    const N: usize = 5000;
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
    assert!(kills_mid_scan > 0, "no kill landed while indexing");
    // the next start finishes the job
    let mut h = Harness::start(&base.join("data"), true);
    h.settle(N);
    drop(h);
    let _ = std::fs::remove_dir_all(&base);
}
