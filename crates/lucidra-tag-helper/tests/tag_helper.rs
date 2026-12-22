// SPDX-License-Identifier: GPL-3.0-or-later
//! The real `nyra-tag` process (docs/specs/tagging.md AC-TAG-5, 6d, guards 1 and 2, and
//! the model-bound AC-TAG-8). The model itself is not needed (the helper's test hook answers from
//! the picture's pixels); the tests that need the real files are `#[ignore]` and run with
//! `NYRA_MODELS=<folder>`.
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use lucidra_media::image::{Rgba, thumb};
use lucidra_tag::client::{self, Failed};
use lucidra_tag::wire::{Code, Reply};

/// One helper per process (the client's hub is global): the tests take turns.
static SERIAL: Mutex<()> = Mutex::new(());

struct Env {
    _turn: std::sync::MutexGuard<'static, ()>,
    cache: PathBuf,
    models: PathBuf,
    base: PathBuf,
}

impl Env {
    fn new(name: &str) -> Env {
        let turn = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        let base =
            std::env::temp_dir().join(format!("nyra-taghelper-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let (cache, models) = (base.join("cache"), base.join("models"));
        std::fs::create_dir_all(cache.join("thumbs/320-v2/aa")).unwrap();
        std::fs::create_dir_all(&models).unwrap();
        // SAFETY: the tests of this file take turns (SERIAL) and no other thread reads the
        // environment while one runs.
        unsafe {
            std::env::set_var("LUCIDRA_TAG_FAKE", "1");
            std::env::remove_var("LUCIDRA_TAG_CRASH_ON");
            std::env::remove_var("LUCIDRA_TAG_HANG_ON");
            std::env::remove_var("LUCIDRA_TAG_IDLE_MS");
        }
        client::set_executable(PathBuf::from(env!("CARGO_BIN_EXE_nyra-tag")), vec![]);
        client::configure(cache.clone(), models.clone());
        Env {
            _turn: turn,
            cache,
            models,
            base,
        }
    }

    fn thumb(&self, name: &str, rgba: &Rgba) -> PathBuf {
        let p = self.cache.join("thumbs/320-v2/aa").join(name);
        std::fs::write(&p, thumb::encode(rgba).unwrap()).unwrap();
        p
    }
}

impl Drop for Env {
    fn drop(&mut self) {
        client::shutdown();
        let _ = std::fs::remove_dir_all(&self.base);
    }
}

/// A 320 × 240 picture with enough structure for a perceptual hash: smooth waves and a bright
/// blob, looked at through a window (`crop` = the share of the scene shown, from its top left
/// third) and lifted by `lift` in one channel (what a re-encode changes, a little).
fn picture(crop: f32, lift: u8) -> Rgba {
    let (w, h) = (320u32, 240u32);
    let mut pixels = Vec::with_capacity((w * h * 4) as usize);
    for y in 0..h {
        for x in 0..w {
            let (sx, sy) = (
                x as f32 * crop + 40.0 * (1.0 - crop),
                y as f32 * crop + 20.0 * (1.0 - crop),
            );
            let blob = 90.0 * (-(((sx - 90.0).powi(2) + (sy - 70.0).powi(2)) / 1800.0)).exp();
            let v = 110.0
                + 60.0 * (sx / 53.0 + sy / 71.0).sin()
                + 40.0 * (sx / 29.0 - sy / 37.0).cos()
                + blob;
            let v = v.clamp(0.0, 255.0) as u8;
            pixels.extend_from_slice(&[v.saturating_add(lift), v / 2, 255 - v, 255]);
        }
    }
    Rgba {
        width: w,
        height: h,
        pixels,
    }
}

fn never() -> bool {
    false
}

/// AC-TAG-5b: the helper runs at the lowest priority (nice 19, idle I/O class on Linux), with one
/// thread besides its stdin reader and the watchdog.
#[cfg(unix)]
#[test]
fn ac_tag_5_b_the_helper_runs_at_the_lowest_priority_with_one_thread() {
    let _e = Env::new("prio");
    let i = client::info().expect("a helper starts and says hello");
    assert_eq!(i.nice, 19);
    #[cfg(target_os = "linux")]
    {
        assert_eq!(i.io_class, 3, "I/O class idle");
        assert!(i.threads <= 3, "{} threads", i.threads);
    }
}

/// AC-TAG-5c / guard 1: a path outside `--cache` (an original, a `..`, a symlink out) is refused,
/// whatever it points at, and the helper stays up.
#[test]
fn ac_tag_5_c_a_path_outside_the_cache_is_refused() {
    let e = Env::new("refuse");
    let original = e.base.join("original.jpg");
    std::fs::write(&original, thumb::encode(&picture(1.0, 0)).unwrap()).unwrap();
    let refused =
        |p: &Path| match client::tag(p, None, lucidra_tag::wire::WANT_CATEGORIES, None, &never) {
            Ok(Reply::Err {
                code: Code::Refused,
                ..
            }) => true,
            other => {
                eprintln!("{p:?}: {other:?}");
                false
            }
        };
    assert!(refused(&original), "a planted original");
    assert!(
        refused(&e.cache.join("thumbs/320-v2/aa/../../../../original.jpg")),
        "a .."
    );
    #[cfg(unix)]
    {
        let link = e.cache.join("thumbs/320-v2/aa/link");
        std::os::unix::fs::symlink(&original, &link).unwrap();
        assert!(refused(&link), "a symlink out of the cache");
        use std::os::unix::ffi::OsStrExt;
        let odd = e
            .cache
            .join(std::ffi::OsStr::from_bytes(b"thumbs/\xff\xfe"));
        assert!(refused(&odd), "a non-UTF-8 path");
    }
    // a thumbnail inside the cache is read
    let ok = e.thumb("ok", &picture(1.0, 0));
    assert!(matches!(
        client::tag(&ok, None, lucidra_tag::wire::WANT_CATEGORIES, None, &never),
        Ok(Reply::Tagged { .. })
    ));
}

/// AC-TAG-5d: a helper that dies on one picture is started again for the next; the item that
/// killed it reports `Died` (the driver's second try and the unreadable verdict are the library's).
#[test]
fn ac_tag_5_d_a_crash_is_one_request_and_the_next_one_gets_a_new_helper() {
    let e = Env::new("crash");
    let fine = e.thumb("fine", &picture(1.0, 0));
    let bomb = e.thumb("crashme", &picture(0.9, 0));
    assert!(matches!(
        client::tag(
            &fine,
            None,
            lucidra_tag::wire::WANT_CATEGORIES,
            None,
            &never
        ),
        Ok(Reply::Tagged { .. })
    ));
    let first = client::pid().expect("running");
    // SAFETY: serialised, see Env::new. The child gets the hook from its start.
    unsafe { std::env::set_var("LUCIDRA_TAG_CRASH_ON", "crashme") };
    client::shutdown();
    assert_eq!(
        client::tag(
            &bomb,
            None,
            lucidra_tag::wire::WANT_CATEGORIES,
            None,
            &never
        ),
        Err(Failed::Died)
    );
    unsafe { std::env::remove_var("LUCIDRA_TAG_CRASH_ON") };
    assert!(matches!(
        client::tag(
            &fine,
            None,
            lucidra_tag::wire::WANT_CATEGORIES,
            None,
            &never
        ),
        Ok(Reply::Tagged { .. })
    ));
    assert_ne!(client::pid(), Some(first));
}

/// AC-TAG-5e: the helper is gone within a second of the end of the queue (and of an idle exit).
#[cfg(unix)]
#[test]
fn ac_tag_5_e_no_helper_process_exists_a_second_after_shutdown() {
    let e = Env::new("gone");
    client::tag(
        &e.thumb("a", &picture(1.0, 0)),
        None,
        lucidra_tag::wire::WANT_CATEGORIES,
        None,
        &never,
    )
    .unwrap();
    let pid = client::pid().expect("running") as i32;
    client::shutdown();
    let until = Instant::now() + Duration::from_secs(1);
    // SAFETY: signal 0 only asks whether the process exists.
    while unsafe { libc::kill(pid, 0) } == 0 {
        assert!(Instant::now() < until, "helper {pid} still exists");
        std::thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(client::pid(), None);
}

/// AC-TAG-5e: an idle helper exits by itself (test: 300 ms) and the next request starts a new one.
#[test]
fn ac_tag_5_e_an_idle_helper_exits_and_the_next_request_starts_a_new_one() {
    let e = Env::new("idle");
    // SAFETY: serialised, see Env::new.
    unsafe { std::env::set_var("LUCIDRA_TAG_IDLE_MS", "300") };
    client::shutdown();
    let t = e.thumb("a", &picture(1.0, 0));
    client::tag(&t, None, lucidra_tag::wire::WANT_CATEGORIES, None, &never).unwrap();
    let first = client::pid().unwrap();
    std::thread::sleep(Duration::from_millis(900));
    client::tag(&t, None, lucidra_tag::wire::WANT_CATEGORIES, None, &never).unwrap();
    assert_ne!(
        client::pid(),
        Some(first),
        "a new helper after the idle exit"
    );
    unsafe { std::env::remove_var("LUCIDRA_TAG_IDLE_MS") };
}

/// AC-TAG-6d: the same picture re-saved with other bytes is `Unchanged` (the reply comes without
/// a model run); the same picture cropped by 20 % is tagged again.
#[test]
fn ac_tag_6_d_a_resaved_picture_is_unchanged_and_a_cropped_one_is_tagged_again() {
    let e = Env::new("phash");
    let a = e.thumb("a", &picture(1.0, 0));
    let Ok(Reply::Tagged { phash, .. }) =
        client::tag(&a, None, lucidra_tag::wire::WANT_CATEGORIES, None, &never)
    else {
        panic!("first tagging")
    };
    // re-saved: other bytes (a lifted channel stands for a re-encode), the same picture
    let b = e.thumb("b", &picture(1.0, 2));
    let t = Instant::now();
    assert!(
        matches!(
            client::tag(
                &b,
                Some(phash),
                lucidra_tag::wire::WANT_CATEGORIES,
                None,
                &never
            ),
            Ok(Reply::Unchanged { .. })
        ),
        "a re-saved photo keeps its tags"
    );
    assert!(t.elapsed() < Duration::from_millis(500));
    // cropped 20 %: its rings are centred elsewhere
    let c = e.thumb("c", &picture(0.8, 0));
    assert!(
        matches!(
            client::tag(
                &c,
                Some(phash),
                lucidra_tag::wire::WANT_CATEGORIES,
                None,
                &never
            ),
            Ok(Reply::Tagged { .. })
        ),
        "a cropped photo is tagged again"
    );
}

/// A model that is not there: the helper says so (the app asks for a download), it does not die.
#[test]
fn ac_tag_7_d_a_missing_or_short_model_is_an_error_not_a_crash() {
    let e = Env::new("nomodel");
    // (the test hook is off: the real path runs)
    unsafe { std::env::remove_var("LUCIDRA_TAG_FAKE") };
    client::shutdown();
    let t = e.thumb("a", &picture(1.0, 0));
    assert!(matches!(
        client::tag(&t, None, lucidra_tag::wire::WANT_CATEGORIES, None, &never),
        Ok(Reply::Err {
            code: Code::Model,
            ..
        })
    ));
    // a short file (a download that was cut) is refused by its size, before tract sees it
    std::fs::write(
        lucidra_tag::models::path(&e.models, &lucidra_tag::models::CATEGORIES),
        b"x",
    )
    .unwrap();
    assert!(matches!(
        client::tag(&t, None, lucidra_tag::wire::WANT_CATEGORIES, None, &never),
        Ok(Reply::Err {
            code: Code::Model,
            ..
        })
    ));
    // right size, not an ONNX file: tract's refusal comes back as the same error
    let junk = vec![7u8; lucidra_tag::models::CATEGORIES.bytes as usize];
    std::fs::write(
        lucidra_tag::models::path(&e.models, &lucidra_tag::models::CATEGORIES),
        junk,
    )
    .unwrap();
    assert!(matches!(
        client::tag(&t, None, lucidra_tag::wire::WANT_CATEGORIES, None, &never),
        Ok(Reply::Err {
            code: Code::Model,
            ..
        })
    ));
    assert!(client::info().is_ok(), "the helper is still up");
}

/// Guard `ac_tag_guard_thumbs_only`: nothing in the helper's code opens a file but its model
/// (`pe.rs`) and the cached thumbnails (`thumb.rs`).
#[test]
fn ac_tag_guard_thumbs_only_the_helper_opens_no_other_file() {
    fn walk(dir: &Path, out: &mut Vec<std::path::PathBuf>) {
        for e in std::fs::read_dir(dir).unwrap().flatten() {
            match e.path().is_dir() {
                // (the faces' parts are a folder: their models load through tract's own path
                // reader, no `File::open` of ours)
                true => walk(&e.path(), out),
                false => out.push(e.path()),
            }
        }
    }
    let mut files = Vec::new();
    walk(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("../lucidra-tag/src"),
        &mut files,
    );
    for path in files {
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        let text = std::fs::read_to_string(&path).unwrap();
        for open in [
            "File::open",
            "fs::read(",
            "Reader::open",
            "read_to_string(",
            "OpenOptions",
        ] {
            if text.contains(open)
                && !text
                    .lines()
                    .any(|l| l.trim_start().starts_with("//") && l.contains(open))
            {
                assert!(
                    matches!(name.as_str(), "thumb.rs" | "server.rs" | "client.rs"),
                    "{name} opens files with `{open}`"
                );
            }
        }
    }
    // (server.rs reads /proc/self/status for its own thread count; client.rs resolves its own
    // executable: neither opens a user's file. The picture and the model go through the two
    // files named in the spec.)
    let server = std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../lucidra-tag/src/server.rs"),
    )
    .unwrap();
    assert_eq!(
        server.matches("read_to_string(").count(),
        1,
        "only /proc/self/status"
    );
    assert!(!server.contains("File::open"));
}

/// Guard `ac_tag_guard_helper_offline`: `nyra-tag` (the helper crate) has no path to a network crate. Read from
/// `Cargo.lock` (every dependency edge of every target, build and dev ones too: a safe
/// over-approximation, and it needs no download, which `cargo metadata` does for other targets).
#[test]
fn ac_tag_guard_helper_offline_the_helper_crate_has_no_network_dependency() {
    let lock =
        std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../Cargo.lock"))
            .unwrap();
    // name -> dependency names
    let mut deps: std::collections::BTreeMap<String, Vec<String>> = Default::default();
    let (mut name, mut in_deps) = (String::new(), false);
    for line in lock.lines() {
        if let Some(n) = line.strip_prefix("name = \"") {
            name = n.trim_end_matches('"').to_string();
            deps.entry(name.clone()).or_default();
            in_deps = false;
        } else if line.starts_with("dependencies = [") {
            in_deps = true;
        } else if in_deps && line == "]" {
            in_deps = false;
        } else if in_deps {
            // ` "name",` or ` "name 1.2.3",`
            let d = line.trim().trim_matches(',').trim_matches('"');
            let d = d.split(' ').next().unwrap_or(d);
            deps.get_mut(&name).unwrap().push(d.to_string());
        }
    }
    let mut seen = std::collections::BTreeSet::new();
    let mut todo = vec!["lucidra-tag-helper".to_string()];
    while let Some(n) = todo.pop() {
        if seen.insert(n.clone()) {
            todo.extend(deps.get(&n).cloned().unwrap_or_default());
        }
    }
    assert!(
        seen.contains("tract-onnx") && seen.contains("lucidra-core"),
        "the walk found the crate"
    );
    for net in [
        "ureq",
        "rustls",
        "hyper",
        "reqwest",
        "native-tls",
        "openssl",
        "h2",
        "curl",
    ] {
        assert!(!seen.contains(net), "nyra-tag reaches `{net}`");
    }
}

fn models_dir() -> Option<PathBuf> {
    let d = PathBuf::from(std::env::var_os("NYRA_MODELS")?);
    lucidra_tag::models::categories_present(&d).then_some(d)
}

/// AC-TAG-8b/c with the real model: a thumbnail of the fixture photos gets the stored categories,
/// and the first one's embedding agrees with the ORT reference (`NYRA_PE_REF_DIR` holds
/// `ref_input_1x3x384x384.f32` and `ref_ort_output_1x512.f32`, from the export). Run with
/// `NYRA_MODELS=<folder with pe-core-t16-384-v1.onnx> cargo test --release -- --ignored`.
#[test]
#[ignore = "needs the model files (NYRA_MODELS)"]
fn ac_tag_8_the_real_model_agrees_with_its_reference_and_tags_the_fixtures() {
    let Some(models) = models_dir() else {
        panic!(
            "NYRA_MODELS does not hold {}",
            lucidra_tag::models::CATEGORIES.file
        );
    };
    let pe = lucidra_tag::pe::Pe::load(&models).expect("the model loads");
    if let Some(dir) = std::env::var_os("NYRA_PE_REF_DIR").map(PathBuf::from) {
        let f32s = |name: &str| -> Vec<f32> {
            std::fs::read(dir.join(name))
                .unwrap()
                .as_chunks::<4>()
                .0
                .iter()
                .map(|b| f32::from_le_bytes(*b))
                .collect()
        };
        let (input, want) = (
            f32s("ref_input_1x3x384x384.f32"),
            f32s("ref_ort_output_1x512.f32"),
        );
        let got = pe.embed_raw(&input).expect("runs");
        let dot: f32 = got.iter().zip(&want).map(|(a, b)| a * b).sum();
        let na = got.iter().map(|a| a * a).sum::<f32>().sqrt();
        let nb = want.iter().map(|a| a * a).sum::<f32>().sqrt();
        let cos = dot / (na * nb);
        assert!(cos >= 0.9999, "tract vs ORT cosine {cos}");
        eprintln!("PERF tract_vs_ort_cosine={cos:.8}");
    }
    // timing, one thread
    let t = picture(1.0, 0);
    let _ = pe.embed(&t).unwrap();
    let mut ms = Vec::new();
    for _ in 0..10 {
        let s = Instant::now();
        let _ = pe.embed(&t).unwrap();
        ms.push(s.elapsed().as_secs_f64() * 1e3);
    }
    ms.sort_by(f64::total_cmp);
    eprintln!("PERF pe_embed_median_ms={:.1}", ms[ms.len() / 2]);
}

/// AC-TAG-9, the measuring tool: reads `NYRA_EVAL_CSV` (`<image path>,<acceptable ids joined by
/// '|'>` per line), makes the 320 px tier of each image the way the library does, tags it with the
/// real model and prints per-category precision (a tag counts when it is among the acceptable ids).
/// A category with at least 10 samples and precision under 0.70 is printed as "FAILS": it goes into
/// `cats::DISABLED` (or gets another `min_prob`). The result: docs/perf.md.
#[test]
#[ignore = "needs the model files (NYRA_MODELS) and NYRA_EVAL_CSV"]
fn ac_tag_9_category_precision_on_an_evaluation_set() {
    let models = models_dir().expect("NYRA_MODELS");
    let csv =
        std::fs::read_to_string(std::env::var("NYRA_EVAL_CSV").expect("NYRA_EVAL_CSV")).unwrap();
    let pe = lucidra_tag::pe::Pe::load(&models).unwrap();
    let table = lucidra_tag::cats::table();
    let mut dump = std::env::var_os("NYRA_EVAL_EMBEDDINGS")
        .map(|p| std::io::BufWriter::new(std::fs::File::create(p).unwrap()));
    use std::collections::BTreeMap;
    let mut per: BTreeMap<String, (u32, u32)> = BTreeMap::new();
    let (mut photos, mut tagged, mut hit) = (0u32, 0u32, 0u32);
    for line in csv.lines().filter(|l| !l.trim().is_empty()) {
        let (path, ok) = line.split_once(',').unwrap();
        let ok: Vec<&str> = ok.split('|').collect();
        let Ok(rgba) = thumb::make(
            Path::new(path),
            &lucidra_media::image::Ticket::new(),
            |_| {},
        ) else {
            eprintln!("skipped {path}");
            continue;
        };
        photos += 1;
        let embedding = pe.embed(&rgba).unwrap();
        if let Some(out) = &mut dump {
            // (the path, then the raw f32 embedding: what the floors are fitted on)
            use std::io::Write as _;
            writeln!(out, "{path}").unwrap();
            for x in &embedding {
                out.write_all(&x.to_le_bytes()).unwrap();
            }
        }
        let tags = table.score(&embedding);
        if tags.iter().any(|t| ok.contains(&t.id.as_str())) {
            hit += 1;
        }
        for t in &tags {
            let e = per.entry(t.id.clone()).or_default();
            e.1 += 1;
            if ok.contains(&t.id.as_str()) {
                e.0 += 1;
            }
            tagged += 1;
        }
    }
    let good: u32 = per.values().map(|v| v.0).sum();
    println!(
        "EVAL photos={photos} tags={tagged} precision={:.3} photos_with_a_right_tag={hit}",
        f64::from(good) / f64::from(tagged.max(1))
    );
    for (id, (tp, n)) in &per {
        let p = f64::from(*tp) / f64::from(*n);
        let verdict = if *n >= 10 && p < 0.70 { "FAILS" } else { "" };
        println!("EVAL {id:<16} n={n:<3} precision={p:.2} {verdict}");
    }
}
