// SPDX-License-Identifier: GPL-3.0-or-later
//! The 10k-photo run (docs/specs/tagging.md "Budgets"): real library, real thumbnails, the real
//! `nyra-tag` and the real model. `#[ignore]`: it takes ~25 minutes. Run with
//! `NYRA_MODELS=<folder> NYRA_TAG_10K_N=10000 cargo test --release -p lucidra-tag-helper --test tag_10k --
//! --ignored --nocapture` and read the `PERF` lines.
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::time::{Duration, Instant};

use lucidra_library::gate::Gate;
use lucidra_library::tagging::driver::{Event, HelperEngine, Switches, Tagger};
use lucidra_library::tagging::hold::Holds;
use lucidra_library::{Cmd, Library, Options};
use lucidra_media::image::{Rgba, thumb};
use lucidra_tag::models;

/// The 320 px thumbnail of a photo (the grid's own pipeline), where the cache keeps it.
fn make_thumb(cache: PathBuf) -> Arc<lucidra_library::tagging::driver::MakeThumb> {
    Arc::new(move |item, ticket| {
        let id = lucidra_library::ident::parse(&item.content_id)?;
        let made = lucidra_library::thumbs::load_or_make(
            &cache,
            &id,
            &item.path,
            lucidra_library::Kind::Image,
            ticket,
            |_| {},
            &lucidra_library::frames::none,
        );
        let file = lucidra_library::thumbs::file(&cache, &id);
        (matches!(made, lucidra_library::thumbs::Made::Picture(_)) && file.is_file())
            .then_some(file)
    })
}

fn rss_kb(pid: &str, key: &str) -> u64 {
    std::fs::read_to_string(format!("/proc/{pid}/status"))
        .ok()
        .and_then(|s| {
            s.lines().find_map(|l| {
                l.strip_prefix(key)?
                    .trim()
                    .trim_end_matches("kB")
                    .trim()
                    .parse()
                    .ok()
            })
        })
        .unwrap_or(0)
}

/// A 640 × 480 picture, different for every `n`.
fn picture(n: u32) -> Rgba {
    let (w, h) = (640u32, 480u32);
    let (a, b, c) = (
        f32::from((n % 97) as u8 + 20),
        f32::from((n % 53) as u8 + 11),
        (n % 7) as f32,
    );
    let mut pixels = Vec::with_capacity((w * h * 4) as usize);
    for y in 0..h {
        for x in 0..w {
            let v = 120.0
                + 70.0 * (x as f32 / a + y as f32 / b + c).sin()
                + 40.0 * (x as f32 / 31.0).cos();
            let v = v.clamp(0.0, 255.0) as u8;
            pixels.extend_from_slice(&[v, (v as u32 * (n % 5 + 1) / 5) as u8, 255 - v, 255]);
        }
    }
    Rgba {
        width: w,
        height: h,
        pixels,
    }
}

#[test]
#[ignore = "needs the model files (NYRA_MODELS) and ~25 minutes"]
fn tag_10k_photos_with_the_real_model() {
    let models_dir = PathBuf::from(std::env::var_os("NYRA_MODELS").expect("NYRA_MODELS"));
    assert!(models::categories_present(&models_dir));
    let n: u32 = std::env::var("NYRA_TAG_10K_N")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(10_000);
    let base = std::env::temp_dir().join(format!("nyra-tag10k-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let (photos, data, cache) = (base.join("photos"), base.join("data"), base.join("cache"));
    std::fs::create_dir_all(&photos).unwrap();
    for i in 0..n {
        let dir = photos.join(format!("d{}", i % 40));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join(format!("IMG_{i:05}.jpg")),
            thumb::encode(&picture(i)).unwrap(),
        )
        .unwrap();
    }
    let (tx, rx) = mpsc::channel();
    let lib = Library::start(
        data.clone(),
        Options {
            scan_on_start: false,
            ..Options::default()
        },
        move |e| {
            let _ = tx.send(e);
        },
    );
    let idle = |rx: &mpsc::Receiver<lucidra_library::Event>| loop {
        if matches!(
            rx.recv_timeout(Duration::from_secs(900)).expect("idle"),
            lucidra_library::Event::Idle
        ) {
            return;
        }
    };
    let t = Instant::now();
    lib.send(Cmd::AddRoot(photos.clone()));
    idle(&rx);
    let index_ms = t.elapsed().as_secs_f64() * 1e3;
    println!("PERF index_{n}_ms={index_ms:.0}");
    // an unchanged rescan with nothing else running
    let t = Instant::now();
    lib.send(Cmd::Rescan(None));
    idle(&rx);
    let rescan_idle_ms = t.elapsed().as_secs_f64() * 1e3;

    lucidra_tag::client::set_executable(PathBuf::from(env!("CARGO_BIN_EXE_nyra-tag")), vec![]);
    lucidra_tag::client::configure(cache.clone(), models_dir);
    let (events, done) = mpsc::channel();
    let events = Mutex::new(events);
    let holds = Arc::new(Holds::new(Arc::new(Gate::new(0))));
    let tagger = Tagger::new(
        data.clone(),
        models::CATEGORIES_ID,
        models::FACES_ID,
        Arc::new(HelperEngine),
        make_thumb(cache),
        Arc::new(lib.tag_sink()),
        holds,
        Arc::new(Switches {
            categories: AtomicBool::new(true),
            faces: AtomicBool::new(false),
            photos: AtomicBool::new(true),
            videos: AtomicBool::new(true),
        }),
        move |e| {
            let _ = events.lock().unwrap().send(e);
        },
    );
    let me_before = rss_kb("self", "VmRSS:");
    let peak = Arc::new(AtomicU64::new(0));
    let stop = Arc::new(AtomicBool::new(false));
    let sampler = {
        let (peak, stop) = (peak.clone(), stop.clone());
        std::thread::spawn(move || {
            while !stop.load(Ordering::Relaxed) {
                if let Some(pid) = lucidra_tag::client::pid() {
                    peak.fetch_max(rss_kb(&pid.to_string(), "VmHWM:"), Ordering::Relaxed);
                }
                std::thread::sleep(Duration::from_secs(2));
            }
        })
    };
    let t = Instant::now();
    assert!(tagger.start());
    // while it runs: an unchanged rescan of the library (the indexing impact)
    std::thread::sleep(Duration::from_secs(20));
    let s = Instant::now();
    lib.send(Cmd::Rescan(None));
    idle(&rx);
    let rescan_busy_ms = s.elapsed().as_secs_f64() * 1e3;
    let mut app_peak = rss_kb("self", "VmRSS:");
    let end = loop {
        match done
            .recv_timeout(Duration::from_secs(3600))
            .expect("the run ends")
        {
            Event::Progress { .. } => app_peak = app_peak.max(rss_kb("self", "VmRSS:")),
            Event::Starting => {}
            e => break e,
        }
    };
    let wall = t.elapsed().as_secs_f64();
    stop.store(true, Ordering::Relaxed);
    sampler.join().unwrap();
    println!("PERF end={end:?}");
    println!(
        "PERF tag_wall_s={wall:.1} ms_per_photo={:.1}",
        wall * 1e3 / f64::from(n)
    );
    println!(
        "PERF helper_peak_rss_mib={:.1}",
        peak.load(Ordering::Relaxed) as f64 / 1024.0
    );
    println!(
        "PERF app_rss_growth_mib={:.1}",
        app_peak.saturating_sub(me_before) as f64 / 1024.0
    );
    println!(
        "PERF rescan_ms idle={rescan_idle_ms:.0} during_tagging={rescan_busy_ms:.0} ratio={:.2}",
        rescan_busy_ms / rescan_idle_ms
    );
    let c = lucidra_library::db::open_reader(&data).unwrap();
    let q = |sql: &str| c.query_row(sql, [], |r| r.get::<_, i64>(0)).unwrap();
    println!(
        "PERF done_rows={} tags={}",
        q("SELECT count(*) FROM ml_done"),
        q("SELECT count(*) FROM tags")
    );
    let gone = Instant::now();
    while lucidra_tag::client::pid().is_some() && gone.elapsed() < Duration::from_secs(1) {
        std::thread::sleep(Duration::from_millis(20));
    }
    println!(
        "PERF helper_gone_after_end={}",
        lucidra_tag::client::pid().is_none()
    );
    assert!(matches!(end, Event::Finished { .. }));
    assert_eq!(q("SELECT count(*) FROM ml_done"), i64::from(n));
}
