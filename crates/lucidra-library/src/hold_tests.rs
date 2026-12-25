// SPDX-License-Identifier: GPL-3.0-or-later
//! AC-SAVER-5 at the scan: the hold stops the walk between files and lifting it finishes the scan.
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant};

use crate::gate::{Gate, SAVER};
use crate::index::{self, Scan, Tally};
use crate::walk::Counts;

const FILES: usize = 2000;
const THREADS: usize = 4;

fn media(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("lucidra-hold-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    for i in 0..FILES {
        let sub = dir.join(format!("{}", i % 9));
        std::fs::create_dir_all(&sub).unwrap();
        let mut bytes = lucidra_media::image::testing::solid_jpeg(8, 6, [1, 2, 3]);
        bytes.extend_from_slice(&(i as u32).to_le_bytes());
        std::fs::write(sub.join(format!("IMG_{i:05}.jpg")), bytes).unwrap();
    }
    dir
}

fn wait_for(what: &str, mut ok: impl FnMut() -> bool) {
    let end = Instant::now() + Duration::from_secs(30);
    while !ok() {
        assert!(Instant::now() < end, "timed out waiting for {what}");
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// Lets a scan end whatever a test does: a failed assertion must not leave the walk blocked at the
/// gate (a scoped thread is joined when the test unwinds, and a held walk never returns by itself).
struct Release<'a>(&'a Gate, &'a AtomicBool);

impl Drop for Release<'_> {
    fn drop(&mut self) {
        self.1.store(true, Ordering::Relaxed);
        self.0.set(0);
        self.0.wake();
    }
}

/// A scan of 2,000 files with the hold set once 100 are done (from inside the scan, so the moment
/// is exact): at most `threads` more files are done (the ones in hand), nothing moves while held,
/// and lifting the hold completes all 2,000.
#[test]
fn ac_saver_5_a_hold_stops_the_walk_between_files_and_lifting_it_completes_the_scan() {
    let dir = media("midscan");
    let (cancel, rows_gate, hold) = (AtomicBool::new(false), index::Gate::default(), Gate::new(0));
    let (tally, counts) = (Tally::default(), Counts::default());
    let missing = dir.join("no-catalog");
    let scan = Scan {
        root_id: 1,
        root: &dir,
        db_dir: &missing,
        stamp: 0,
        threads: THREADS,
        skip_hidden: true,
        xmp: false,
        cancel: &cancel,
        gate: &rows_gate,
        hold: &hold,
        tally: &tally,
        counts: &counts,
    };
    let (fired, at_hold) = (AtomicBool::new(false), AtomicU64::new(u64::MAX));
    let send = |rows: Vec<crate::db::Row>| {
        rows_gate.leave(rows.len());
        if tally.done.load(Ordering::Relaxed) >= 100 && !fired.swap(true, Ordering::SeqCst) {
            hold.set(SAVER);
            // (read after the hold is set: only the files already in hand can come after this)
            at_hold.store(tally.done.load(Ordering::Relaxed), Ordering::SeqCst);
        }
    };
    std::thread::scope(|s| {
        let _release = Release(&hold, &cancel);
        let run = s.spawn(|| index::run(&scan, &send, &|| {}));
        wait_for("the hold", || at_hold.load(Ordering::SeqCst) != u64::MAX);
        let at_hold = at_hold.load(Ordering::SeqCst);
        std::thread::sleep(Duration::from_millis(400));
        let held = tally.done.load(Ordering::Relaxed);
        assert!(held < FILES as u64, "the scan stopped before the end");
        assert!(
            held <= at_hold + THREADS as u64,
            "only the files in hand finish: {at_hold} -> {held}"
        );
        std::thread::sleep(Duration::from_millis(300));
        assert_eq!(
            tally.done.load(Ordering::Relaxed),
            held,
            "nothing moves while held"
        );
        hold.set(0);
        run.join().unwrap();
    });
    assert_eq!(
        tally.done.load(Ordering::Relaxed),
        FILES as u64,
        "it resumed and finished"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// A scan that starts while held starts and waits at the gate: no file is done.
#[test]
fn ac_saver_5_a_scan_started_while_held_waits_at_the_gate() {
    let dir = media("started-held");
    let (cancel, rows_gate, hold) = (
        AtomicBool::new(false),
        index::Gate::default(),
        Gate::new(SAVER),
    );
    let (tally, counts) = (Tally::default(), Counts::default());
    let missing = dir.join("no-catalog");
    let scan = Scan {
        root_id: 1,
        root: &dir,
        db_dir: &missing,
        stamp: 0,
        threads: THREADS,
        skip_hidden: true,
        xmp: false,
        cancel: &cancel,
        gate: &rows_gate,
        hold: &hold,
        tally: &tally,
        counts: &counts,
    };
    std::thread::scope(|s| {
        let _release = Release(&hold, &cancel);
        let run = s.spawn(|| index::run(&scan, &|rows| rows_gate.leave(rows.len()), &|| {}));
        std::thread::sleep(Duration::from_millis(400));
        assert_eq!(
            tally.done.load(Ordering::Relaxed),
            0,
            "held from the first file"
        );
        hold.set(0);
        run.join().unwrap();
    });
    assert_eq!(tally.done.load(Ordering::Relaxed), FILES as u64);
    let _ = std::fs::remove_dir_all(&dir);
}
