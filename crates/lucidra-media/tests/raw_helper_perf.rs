// SPDX-License-Identifier: GPL-3.0-or-later
//! Timings of the RAW helper against the in-process path on one 24 MP DNG (docs/perf.md, round 3):
//! `cargo test --release -p lucidra-media --test raw_helper_perf -- --ignored --nocapture`.
mod common;

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use common::*;
use lucidra_media::image::raw_helper;
use lucidra_media::image::testing::{ExifEntry as E, dng, solid_jpeg};
use lucidra_media::image::{self as media, Step, Ticket, thumb};

fn stats(label: &str, mut v: Vec<f64>) {
    v.sort_by(|a, b| a.total_cmp(b));
    eprintln!(
        "{label}: median {:.1} ms (min {:.1}, max {:.1}, n={})",
        v[v.len() / 2],
        v[0],
        v[v.len() - 1],
        v.len()
    );
}

fn time(n: usize, mut f: impl FnMut()) -> Vec<f64> {
    f(); // warm-up
    (0..n)
        .map(|_| {
            let t = Instant::now();
            f();
            t.elapsed().as_secs_f64() * 1e3
        })
        .collect()
}

/// Writes the 24 MP benchmark DNG (a 1920x1280 preview inside) into `dir`.
fn make_24mp(dir: &std::path::Path) -> PathBuf {
    let path = dir.join("bench_24mp.dng");
    let prev = solid_jpeg(1920, 1280, [48, 112, 176]);
    std::fs::write(
        &path,
        dng(
            6000,
            4000,
            |x, y| {
                let v = ((x.wrapping_mul(17) ^ y.wrapping_mul(31)) & 0x3FFF) as u16;
                [v, v.wrapping_add(8192), v.wrapping_add(4096)]
            },
            Some((1920, 1280, &prev)),
            Some(1),
            &[E::Ascii(0x010F, "Nikon"), E::Ascii(0x0110, "Nikon Z8")],
            &[],
            &[],
        ),
    )
    .unwrap();
    path
}

#[test]
#[ignore]
fn bench_24mp_helper_vs_in_process() {
    let _g = setup_helper();
    let dir = temp_dir("perf");
    let path = make_24mp(&dir);

    let full = || {
        let mut ok = false;
        media::full(&path, &Ticket::new(), |s| {
            ok = matches!(s, Ok(Step::Full(_)))
        });
        assert!(ok);
    };
    let open = || {
        let mut ok = false;
        media::open(&path, (2560, 1440), &Ticket::new(), |s| {
            ok |= matches!(s, Ok(Step::Screen(_)))
        });
        assert!(ok);
    };

    unsafe { std::env::set_var("LUCIDRA_RAW_IN_PROCESS", "1") };
    stats("in-process warm full develop", time(7, full));
    stats("in-process warm preview open", time(15, open));
    unsafe { std::env::remove_var("LUCIDRA_RAW_IN_PROCESS") };

    raw_helper::shutdown();
    stats("helper warm full develop (temp file)", time(7, full));
    stats("helper warm preview open", time(15, open));
    let mut cold = Vec::new();
    for _ in 0..7 {
        raw_helper::shutdown();
        let t = Instant::now();
        open();
        cold.push(t.elapsed().as_secs_f64() * 1e3);
    }
    stats("helper cold spawn + preview open", cold);
    stats(
        "helper warm 320 px thumbnail",
        time(15, || {
            thumb::make(&path, &Ticket::new(), |_| {}).unwrap();
        }),
    );
    // many small RAWs one after another: the cost per call of the temp file we create each time
    stats(
        "helper warm thumbnail, 50 calls",
        time(1, || {
            for _ in 0..50 {
                thumb::make(&path, &Ticket::new(), |_| {}).unwrap();
            }
        }),
    );
    raw_helper::shutdown();
    let _ = std::fs::remove_dir_all(&dir);
}

/// 50 RAWs browsed quickly: every `press` ms the user moves on. The current image (develop
/// allowed) and the next two neighbours (previews only) are opened, the previous ones cancelled.
/// Returns (latencies in ms of the current images that arrived, the last image's latency, the
/// number of different helper processes seen).
fn browse(files: &[PathBuf], press: Duration, thumb_load: &[PathBuf]) -> (Vec<f64>, f64, usize) {
    let stop = Arc::new(AtomicBool::new(false));
    let loaders: Vec<_> = (0..3)
        .map(|k| {
            let (stop, files) = (Arc::clone(&stop), thumb_load.to_vec());
            std::thread::spawn(move || {
                let mut i = k;
                while !stop.load(Ordering::Relaxed) && !files.is_empty() {
                    let _ = thumb::make(&files[i % files.len()], &Ticket::new(), |_| {});
                    i += 3;
                }
            })
        })
        .collect();
    let lat = Arc::new(Mutex::new(Vec::new()));
    let mut pids = std::collections::BTreeSet::new();
    let mut live: Vec<Ticket> = Vec::new();
    let mut handles = Vec::new();
    for (i, f) in files.iter().enumerate() {
        for t in live.drain(..) {
            t.cancel();
        }
        let start = Instant::now();
        let ticket = Ticket::new();
        live.push(ticket.clone());
        let (f2, lat2) = (f.clone(), Arc::clone(&lat));
        handles.push(std::thread::spawn(move || {
            let mut got = false;
            media::open(&f2, (2560, 1440), &ticket, |s| {
                got |= matches!(s, Ok(Step::Screen(_)))
            });
            if got {
                lat2.lock()
                    .unwrap()
                    .push((i, start.elapsed().as_secs_f64() * 1e3));
            }
        }));
        for n in files.iter().skip(i + 1).take(2) {
            let ticket = Ticket::new();
            live.push(ticket.clone());
            let n = n.clone();
            handles.push(std::thread::spawn(move || {
                media::open_with(&n, (2560, 1440), false, &ticket, |_| {});
            }));
        }
        if let Some(p) = raw_helper::helper_pid() {
            pids.insert(p);
        }
        if i + 1 < files.len() {
            std::thread::sleep(press);
        }
    }
    for h in handles {
        h.join().unwrap();
    }
    stop.store(true, Ordering::Relaxed);
    for l in loaders {
        l.join().unwrap();
    }
    let all = lat.lock().unwrap().clone();
    let last = all
        .iter()
        .find(|(i, _)| *i == files.len() - 1)
        .map_or(f64::NAN, |x| x.1);
    (all.iter().map(|x| x.1).collect(), last, pids.len())
}

#[test]
#[ignore]
fn bench_rapid_navigation_over_50_raws() {
    let _g = setup_helper();
    let dir = temp_dir("perf-nav");
    let prev = solid_jpeg(1920, 1280, [48, 112, 176]);
    let master = dir.join("master.dng");
    std::fs::write(
        &master,
        dng(
            6000,
            4000,
            |x, y| [(x ^ y) as u16 & 0x3FFF, 9000, 5000],
            Some((1920, 1280, &prev)),
            Some(1),
            &[E::Ascii(0x010F, "Nikon"), E::Ascii(0x0110, "Nikon Z8")],
            &[],
            &[],
        ),
    )
    .unwrap();
    let files: Vec<PathBuf> = (0..50)
        .map(|i| {
            let p = dir.join(format!("DSC_{i:04}.dng"));
            std::fs::hard_link(&master, &p).unwrap();
            p
        })
        .collect();
    for (label, press, load) in [
        ("browse 50 RAWs, key every 40 ms", 40, false),
        (
            "browse 50 RAWs, key every 40 ms, 3 threads thumbnailing",
            40,
            true,
        ),
        (
            "browse 50 RAWs, key every 150 ms, 3 threads thumbnailing",
            150,
            true,
        ),
    ] {
        raw_helper::shutdown();
        let (lat, last, helpers) = browse(
            &files,
            Duration::from_millis(press),
            if load { &files } else { &[] },
        );
        let mut v = lat.clone();
        v.sort_by(|a, b| a.total_cmp(b));
        let p = |q: f64| {
            v.get(((v.len() as f64 * q) as usize).min(v.len().saturating_sub(1)))
                .copied()
                .unwrap_or(f64::NAN)
        };
        eprintln!(
            "{label}: {} of 50 current images arrived, latency median {:.1} / p95 {:.1} ms, last image {:.1} ms, {} helper process(es)",
            v.len(),
            p(0.5),
            p(0.95),
            last,
            helpers
        );
    }
    raw_helper::shutdown();
    let _ = std::fs::remove_dir_all(&dir);
}

/// Re-review 3: the time from cancelling a running develop until the next image is on screen.
#[test]
#[ignore]
fn bench_next_image_after_cancelling_a_develop() {
    let _g = setup_helper();
    let dir = temp_dir("perf-cancel");
    let a = make_24mp(&dir);
    let b = dir.join("next.dng");
    std::fs::hard_link(&a, &b).unwrap();
    let open = |p: &std::path::Path| {
        let mut ok = false;
        media::open(p, (2560, 1440), &Ticket::new(), |s| {
            ok |= matches!(s, Ok(Step::Screen(_)))
        });
        assert!(ok);
    };
    open(&a); // warm
    let mut v = Vec::new();
    for _ in 0..9 {
        let t = Ticket::new();
        let (c, p) = (t.clone(), a.clone());
        let job = std::thread::spawn(move || media::full(&p, &t, |_| {}));
        std::thread::sleep(Duration::from_millis(150));
        let t0 = Instant::now();
        c.cancel();
        open(&b);
        v.push(t0.elapsed().as_secs_f64() * 1e3);
        job.join().unwrap();
    }
    stats("next image after cancelling a develop at 150 ms", v);
}

/// Re-review 4: the helpers' memory at rest, the default 30 s idle exit, and what the next RAW
/// pays for the respawn.
#[cfg(target_os = "linux")]
#[test]
#[ignore]
fn bench_idle_rss_and_respawn() {
    let _g = setup_helper();
    let dir = temp_dir("perf-idle");
    let a = make_24mp(&dir);
    let rss = |pid: u32| {
        std::fs::read_to_string(format!("/proc/{pid}/status"))
            .ok()
            .and_then(|s| {
                s.lines()
                    .find(|l| l.starts_with("VmRSS:"))?
                    .split_whitespace()
                    .nth(1)?
                    .parse::<u64>()
                    .ok()
            })
    };
    let open = |p: &std::path::Path| {
        let t = Instant::now();
        let mut ok = false;
        media::open(p, (2560, 1440), &Ticket::new(), |s| {
            ok |= matches!(s, Ok(Step::Screen(_)))
        });
        assert!(ok);
        t.elapsed().as_secs_f64() * 1e3
    };
    let warm = (0..5).map(|_| open(&a)).fold(f64::MAX, f64::min);
    media::full(&a, &Ticket::new(), |_| {});
    thumb::make(&a, &Ticket::new(), |_| {}).unwrap();
    let (v, t) = (
        raw_helper::helper_pid().unwrap(),
        raw_helper::thumb_helper_pid().unwrap(),
    );
    eprintln!(
        "RSS after a develop / a thumbnail: viewer helper {} MB, thumbnail helper {} MB",
        rss(v).unwrap() / 1024,
        rss(t).unwrap() / 1024
    );
    std::thread::sleep(Duration::from_secs(32));
    let gone = |pid: u32| {
        std::fs::read_to_string(format!("/proc/{pid}/stat"))
            .map_or(true, |s| s[s.rfind(')').unwrap() + 2..].starts_with('Z'))
    };
    eprintln!(
        "after 32 s idle: viewer helper gone {}, thumbnail helper gone {}",
        gone(v),
        gone(t)
    );
    let respawn = open(&a);
    eprintln!("first open after the idle exit {respawn:.1} ms (warm {warm:.1} ms)");
}

/// Re-review 6: what the removed sniff cost per photo (an open and a 32-byte read of every file
/// before its real read), on 2000 JPEGs in the page cache.
#[test]
#[ignore]
fn bench_the_saved_sniff_read() {
    use std::io::Read;
    let dir = temp_dir("perf-sniff");
    let jpg = solid_jpeg(64, 48, [1, 2, 3]);
    let files: Vec<PathBuf> = (0..2000)
        .map(|i| {
            let p = dir.join(format!("p{i}.jpg"));
            std::fs::write(&p, &jpg).unwrap();
            p
        })
        .collect();
    let sniff_all = || {
        let mut buf = [0u8; 32];
        for p in &files {
            let mut f = std::fs::File::open(p).unwrap();
            let _ = f.read(&mut buf).unwrap();
        }
    };
    let ms = time(9, sniff_all);
    stats(
        "sniff (open + 32-byte read) of 2000 cached files",
        ms.clone(),
    );
    let mut m = ms;
    m.sort_by(|a, b| a.total_cmp(b));
    eprintln!("= {:.1} us per file", m[m.len() / 2] * 1e3 / 2000.0);
}
