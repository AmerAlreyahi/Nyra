// SPDX-License-Identifier: GPL-3.0-or-later
//! AC-LIB-14 measurements (docs/perf.md "Library — first slice"): generates `N` tiny distinct
//! JPEGs in folders of 100 under `<dir>/media`, then times a first index (add root → idle, catalog
//! of N), an unchanged rescan, a catalog load, the database's size and the process's memory.
//!
//! `cargo run --release -p lucidra-library --example index_bench -- 10000 <scratch dir>`
//! (the files are deleted at the end; pass `--keep` to keep the media and the catalog).
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use lucidra_library::{Cmd, Event, Library, Options, catalog, db};

fn rss() -> (u64, u64) {
    let s = std::fs::read_to_string("/proc/self/status").unwrap_or_default();
    let kb = |key: &str| {
        s.lines()
            .find(|l| l.starts_with(key))
            .and_then(|l| l.split_whitespace().nth(1))
            .and_then(|v| v.parse::<u64>().ok())
            .unwrap_or(0)
    };
    (kb("VmRSS:") / 1024, kb("VmHWM:") / 1024)
}

fn generate(dir: &Path, n: usize) {
    let jpeg = lucidra_media::image::testing::solid_jpeg(8, 6, [30, 60, 90]);
    for i in 0..n {
        let sub = dir.join(format!("{:04}", i / 100));
        if i % 100 == 0 {
            std::fs::create_dir_all(&sub).unwrap();
        }
        let mut b = jpeg.clone();
        b.extend_from_slice(&(i as u64).to_le_bytes());
        // LUCIDRA_BENCH_BYTES: pad each file to a camera photo's size (the quick id reads 192 KiB of it)
        if let Some(n) = std::env::var("LUCIDRA_BENCH_BYTES")
            .ok()
            .and_then(|v| v.parse::<usize>().ok())
        {
            b.resize(n, (i % 251) as u8);
        }
        std::fs::write(sub.join(format!("IMG_{i:06}.jpg")), b).unwrap();
    }
}

fn wait(rx: &mpsc::Receiver<Event>, n: usize) -> usize {
    let mut items = 0;
    let mut idle = false;
    let end = Instant::now() + Duration::from_secs(1200);
    while !(idle && items == n) {
        match rx.recv_timeout(end.saturating_duration_since(Instant::now())) {
            Ok(Event::Catalog(c)) => items = c.items.len(),
            Ok(Event::Idle) => idle = true,
            Ok(Event::Progress(_)) => idle = false,
            Ok(_) => {}
            Err(_) => panic!("timed out at {items} items"),
        }
    }
    items
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let n: usize = args.get(1).and_then(|a| a.parse().ok()).unwrap_or(10_000);
    let base = PathBuf::from(
        args.get(2)
            .cloned()
            .unwrap_or_else(|| "/tmp/lucidra-bench".into()),
    );
    let keep = args.iter().any(|a| a == "--keep");
    let media = base.join("media");
    let data = base.join("data");
    let _ = std::fs::remove_dir_all(&data);
    if !media.exists() {
        let t = Instant::now();
        generate(&media, n);
        println!("generated {n} files in {:.1} s", t.elapsed().as_secs_f64());
    }
    let (tx, rx) = mpsc::channel();
    let lib = Library::start(data.clone(), Options::default(), move |e| {
        let _ = tx.send(e);
    });
    // the first (empty) catalog
    while !matches!(rx.recv().unwrap(), Event::Catalog(_)) {}
    let t = Instant::now();
    lib.send(Cmd::AddRoot(media.clone()));
    wait(&rx, n);
    let first = t.elapsed().as_secs_f64();
    println!(
        "PERF index_first n={n} s={first:.2} files_per_s={:.0}",
        n as f64 / first
    );
    let t = Instant::now();
    lib.send(Cmd::Rescan(None));
    // (a rescan that changes nothing ends with Idle; the catalog is loaded again)
    let mut idle = false;
    while !idle {
        if let Ok(Event::Idle) = rx.recv() {
            idle = true;
        }
    }
    let again = t.elapsed().as_secs_f64();
    println!(
        "PERF rescan_unchanged n={n} s={again:.2} files_per_s={:.0}",
        n as f64 / again
    );
    let reader = db::open_reader(&data).unwrap();
    let mut loads = Vec::new();
    for _ in 0..5 {
        let t = Instant::now();
        let c = catalog::load(&reader).unwrap();
        loads.push(t.elapsed().as_secs_f64() * 1e3);
        assert_eq!(c.items.len(), n);
    }
    loads.sort_by(f64::total_cmp);
    println!(
        "PERF catalog_load n={n} ms_min={:.1} ms_median={:.1}",
        loads[0], loads[2]
    );
    let (now, peak) = rss();
    println!("PERF memory n={n} rss_mb={now} peak_mb={peak}");
    drop(lib);
    std::thread::sleep(Duration::from_millis(300));
    // (after the library let go of the catalog: one writer at a time, `library.lock`)
    let t = Instant::now();
    let (w, _) = db::open(&base.join("data"), db::BUSY).unwrap();
    println!(
        "PERF open_with_quick_check n={n} ms={:.1}",
        t.elapsed().as_secs_f64() * 1e3
    );
    drop(w);
    let wal: u64 = std::fs::metadata(data.join("library.db-wal")).map_or(0, |m| m.len());
    {
        let (w, _) = db::open(&data, db::BUSY).unwrap();
        w.conn()
            .query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |_| Ok(()))
            .unwrap();
    }
    println!("PERF wal_bytes_before_checkpoint n={n} bytes={wal}");
    let size: u64 = ["library.db", "library.db-wal"]
        .iter()
        .filter_map(|f| std::fs::metadata(data.join(f)).ok())
        .map(|m| m.len())
        .sum();
    println!(
        "PERF db_bytes n={n} bytes={size} per_item={:.0}",
        size as f64 / n as f64
    );
    if !keep {
        let _ = std::fs::remove_dir_all(&base);
    }
}
