// SPDX-License-Identifier: GPL-3.0-or-later
//! The numbers behind docs/perf.md "Video thumbnails" (AC-VT-5). `one` runs anywhere; `pool`'s
//! RSS and CPU columns read /proc (Linux).
//!
//! `grab_bench one <film>...`: per film, the first grab (a new handle), then the median of 7 more
//! on the kept handle, for the first frame and for all three positions.
//! `grab_bench pool <film> <threads> <secs> <idle secs>`: `threads` threads grab the film in a
//! loop for `secs`, with RSS and CPU sampled while they run, right after, and again after
//! `idle secs` (the handles are freed after 30 s idle; the CPU used while idle is counted).
//!
//! `cargo run --release -p lucidra-player --example grab_bench -- one tests/fixtures/media/video/h264-1080p.mp4`
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use lucidra_player::mpv::grab;

fn main() {
    // (as the app's main does, before any thread)
    lucidra_player::limit_heap_arenas();
    let args: Vec<String> = std::env::args().skip(1).collect();
    // LUCIDRA_BENCH_HWDEC=0: software decoding (the Settings switch off)
    grab::set_hwdec(std::env::var("LUCIDRA_BENCH_HWDEC").map_or(true, |v| v != "0"));
    let scratch = std::env::temp_dir().join(format!("lucidra-grab-bench-{}", std::process::id()));
    match args.first().map(String::as_str) {
        Some("one") => args[1..].iter().for_each(|f| one(Path::new(f), &scratch)),
        Some("pool") if args.len() == 5 => pool(
            PathBuf::from(&args[1]),
            args[2].parse().unwrap(),
            args[3].parse().unwrap(),
            args[4].parse().unwrap(),
            &scratch,
        ),
        _ => {
            eprintln!("usage: grab_bench one <film>... | pool <film> <threads> <secs> <idle secs>")
        }
    }
    let _ = std::fs::remove_dir_all(&scratch);
}

fn grab_ms(film: &Path, scratch: &Path, all: bool) -> f64 {
    let t = Instant::now();
    let got = grab::frames(film, scratch, &|| false, &mut |_| !all);
    assert!(got.is_ok(), "{}: {got:?}", film.display());
    t.elapsed().as_secs_f64() * 1e3
}

fn median(mut v: Vec<f64>) -> f64 {
    v.sort_by(f64::total_cmp);
    v[v.len() / 2]
}

fn one(film: &Path, scratch: &Path) {
    let first = grab_ms(film, scratch, false);
    let warm = median((0..7).map(|_| grab_ms(film, scratch, false)).collect());
    let three = median((0..7).map(|_| grab_ms(film, scratch, true)).collect());
    println!(
        "PERF grab film={} first_handle_ms={first:.0} warm_first_frame_ms={warm:.0} warm_three_frames_ms={three:.0}",
        film.file_name().unwrap().to_string_lossy()
    );
}

/// (RSS in MB, process CPU in ms) from /proc.
fn usage() -> (f64, f64) {
    if !cfg!(target_os = "linux") {
        return (0.0, 0.0); // (the grab times are portable; RSS and CPU are read from /proc)
    }
    let rss = std::fs::read_to_string("/proc/self/status")
        .unwrap()
        .lines()
        .find_map(|l| l.strip_prefix("VmRSS:"))
        .and_then(|v| v.trim().trim_end_matches("kB").trim().parse::<f64>().ok())
        .unwrap_or(0.0)
        / 1024.0;
    let stat = std::fs::read_to_string("/proc/self/stat").unwrap();
    let f: Vec<&str> = stat
        .rsplit_once(')')
        .unwrap()
        .1
        .split_whitespace()
        .collect();
    let ticks: f64 = f[11].parse::<f64>().unwrap() + f[12].parse::<f64>().unwrap();
    (rss, ticks * 10.0) // (100 ticks a second)
}

fn pool(film: PathBuf, threads: usize, secs: u64, idle: u64, scratch: &Path) {
    let (rss0, _) = usage();
    let stop = Instant::now() + Duration::from_secs(secs);
    let peak = std::sync::atomic::AtomicU64::new(0);
    let done = std::sync::atomic::AtomicU64::new(0);
    let t0 = Instant::now();
    let (_, cpu0) = usage();
    std::thread::scope(|s| {
        for _ in 0..threads {
            s.spawn(|| {
                while Instant::now() < stop {
                    grab_ms(&film, scratch, false);
                    done.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                }
            });
        }
        while Instant::now() < stop {
            std::thread::sleep(Duration::from_millis(100));
            peak.fetch_max(
                (usage().0 * 10.0) as u64,
                std::sync::atomic::Ordering::Relaxed,
            );
        }
    });
    let wall = t0.elapsed().as_secs_f64();
    let (rss1, cpu1) = usage();
    let n = done.load(std::sync::atomic::Ordering::Relaxed);
    println!(
        "PERF pool threads={threads} grabs={n} per_sec={:.1} cpu_percent_of_one_core={:.0} rss_before_mb={rss0:.0} rss_peak_mb={:.0} rss_after_mb={rss1:.0} idle_handles={}",
        n as f64 / wall,
        (cpu1 - cpu0) / (wall * 10.0),
        peak.load(std::sync::atomic::Ordering::Relaxed) as f64 / 10.0,
        grab::idle_handles()
    );
    // the idle window: handles freed after 30 s, CPU while idle
    std::thread::sleep(Duration::from_secs(idle));
    let (rss2, cpu2) = usage();
    std::thread::sleep(Duration::from_secs(5));
    let (rss3, cpu3) = usage();
    println!(
        "PERF idle after={idle}s idle_handles={} rss_mb={rss2:.0} cpu_ms_in_next_5s={:.0} rss_5s_later_mb={rss3:.0} (cpu_before_idle_window={:.0} ms)",
        grab::idle_handles(),
        cpu3 - cpu2,
        cpu2 - cpu1
    );
}
