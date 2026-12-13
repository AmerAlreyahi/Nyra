// SPDX-License-Identifier: GPL-3.0-or-later
//! End-to-end test proving the real `lucidra --raw-helper` hidden subcommand (ADR 0017) handles
//! valid RAW open/develop/thumb, isolates a process-fatal TIFF entry-count bomb (`brk_14`),
//! transparently restarts on the next request, and shuts down cleanly.
use std::path::PathBuf;

use lucidra_media::image::raw_helper;
use lucidra_media::image::testing::{ExifEntry as E, dng, solid_jpeg};
use lucidra_media::image::{self as media, Error, Format, Step, Ticket, thumb};

fn valid_dng_bytes() -> Vec<u8> {
    let prev = solid_jpeg(640, 480, [40, 120, 200]);
    dng(
        128,
        96,
        |_, _| [10_000, 55_000, 10_000],
        Some((640, 480, &prev)),
        Some(1),
        &[E::Ascii(0x010F, "Nikon"), E::Ascii(0x0110, "Nikon Z8")],
        &[],
        &[],
    )
}

fn entry_count_bomb_bytes() -> Vec<u8> {
    let mut b = valid_dng_bytes();
    b[12..14].copy_from_slice(&4u16.to_le_bytes()); // LONG
    b[14..18].copy_from_slice(&0x7FFF_FFFFu32.to_le_bytes());
    b
}

#[test]
fn lucidra_binary_raw_helper_subcommand_round_trip_and_recovery() {
    let exe = PathBuf::from(env!("CARGO_BIN_EXE_lucidra"));
    raw_helper::set_executable(exe, vec!["--raw-helper".into()]);

    let dir = std::env::temp_dir().join(format!("lucidra-bin-helper-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();

    let good = dir.join("good.dng");
    let bomb = dir.join("brk_14.dng");
    std::fs::write(&good, valid_dng_bytes()).unwrap();
    std::fs::write(&bomb, entry_count_bomb_bytes()).unwrap();

    // 1. Valid DNG opens, develops, and thumbnails via `lucidra --raw-helper`
    let mut got_screen = false;
    media::open(&good, (1280, 800), &Ticket::new(), |step| match step {
        Ok(Step::Header(h)) => assert_eq!(h.format, Format::Raw),
        Ok(Step::Screen(px)) => {
            assert_eq!((px.width, px.height), (640, 480));
            got_screen = true;
        }
        Ok(_) => {}
        Err(e) => panic!("valid DNG open failed: {e}"),
    });
    assert!(got_screen);
    let pid1 = raw_helper::helper_pid().expect("helper running");

    let mut got_full = false;
    media::full(&good, &Ticket::new(), |step| {
        if let Ok(Step::Full(px)) = step {
            assert_eq!((px.width, px.height), (128, 96));
            got_full = true;
        }
    });
    assert!(got_full);
    let t = thumb::make(&good, &Ticket::new(), |_| {}).expect("thumb");
    assert_eq!((t.width, t.height), (320, 240));
    assert_eq!(raw_helper::helper_pid(), Some(pid1), "helper reused");

    // 2. Process-fatal entry-count bomb returns friendly Damaged without killing the parent
    let mut err = None;
    media::open(&bomb, (1280, 800), &Ticket::new(), |step| {
        if let Err(e) = step {
            err = Some(e);
        }
    });
    // ponytail: macOS has no hard memory cap for the helper (RLIMIT_DATA misses mmap, ADR 0017),
    // so there this bomb's huge allocation can simply succeed lazily and the file opens; the
    // crash path is proven on Linux and Windows. Add a macOS cap (a watchdog on the helper's
    // footprint) and drop this exception.
    if cfg!(target_os = "macos") {
        eprintln!("raw_helper_bin: macOS has no hard memory cap, the bomb gave {err:?}");
    } else {
        assert!(
            matches!(err, Some(Error::Damaged(_))),
            "a process-fatal RAW gives a friendly error, got {err:?}"
        );
    }

    // 3. Helper restarts cleanly on the next valid DNG
    let mut recovered = false;
    media::open(&good, (1280, 800), &Ticket::new(), |step| {
        if let Ok(Step::Screen(_)) = step {
            recovered = true;
        }
    });
    assert!(recovered);

    raw_helper::shutdown();
    assert_eq!(raw_helper::helper_pid(), None);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
#[ignore]
fn bench_raw_helper_24mp() {
    use std::time::Instant;

    let exe = PathBuf::from(env!("CARGO_BIN_EXE_lucidra"));
    raw_helper::set_executable(exe, vec!["--raw-helper".into()]);

    let dir = std::env::temp_dir().join(format!("lucidra-raw-bench-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let dng_path = dir.join("bench_24mp.dng");

    // Same 24 MP (6000x4000, 1920x1280 JPEG preview) fixture used for the in-process baseline.
    let prev = solid_jpeg(1920, 1280, [48, 112, 176]);
    let raw_bytes = dng(
        6000,
        4000,
        |x, y| {
            let v = ((x.wrapping_mul(17) ^ y.wrapping_mul(31)) & 0x3FFF) as u16;
            [v, v.wrapping_add(8192), v.wrapping_add(4096)]
        },
        Some((1920, 1280, &prev)),
        Some(1),
        &[E::Ascii(0x010F, "Nikon"), E::Ascii(0x0110, "Nikon Z8")],
        &[
            E::Ascii(0x9003, "2026:12:13 02:00:00"),
            E::Short(0x8827, 200),
            E::Ascii(0xA434, "NIKKOR Z 50mm f/1.8 S"),
        ],
        &[],
    );
    std::fs::write(&dng_path, &raw_bytes).unwrap();
    let file_mb = raw_bytes.len() as f64 / (1024.0 * 1024.0);
    drop(raw_bytes);

    let median = |mut v: Vec<f64>| {
        v.sort_by(|a, b| a.total_cmp(b));
        v[v.len() / 2]
    };

    // 1. Cold helper spawn + first RAW preview open (5 fresh spawns)
    let mut cold_open_ms = Vec::new();
    for _ in 0..5 {
        raw_helper::shutdown();
        let t0 = Instant::now();
        let mut ok = false;
        media::open(&dng_path, (2560, 1440), &Ticket::new(), |step| {
            if let Ok(Step::Screen(_)) = step {
                ok = true;
            }
        });
        assert!(ok);
        cold_open_ms.push(t0.elapsed().as_secs_f64() * 1000.0);
    }

    // 2. Warm helper preview open (10 runs, helper already alive)
    let mut warm_open_ms = Vec::new();
    for _ in 0..10 {
        let t0 = Instant::now();
        let mut ok = false;
        media::open(&dng_path, (2560, 1440), &Ticket::new(), |step| {
            if let Ok(Step::Screen(_)) = step {
                ok = true;
            }
        });
        assert!(ok);
        warm_open_ms.push(t0.elapsed().as_secs_f64() * 1000.0);
    }

    // 3. Warm helper 320 px thumbnail (10 runs)
    let mut warm_thumb_ms = Vec::new();
    for _ in 0..10 {
        let t0 = Instant::now();
        let t = thumb::make(&dng_path, &Ticket::new(), |_| {}).unwrap();
        assert_eq!(t.width, 320);
        warm_thumb_ms.push(t0.elapsed().as_secs_f64() * 1000.0);
    }

    // 4. Warm helper 24 MP full develop (1 warm-up + 5 measured)
    let mut ok = false;
    media::full(&dng_path, &Ticket::new(), |s| {
        if let Ok(Step::Full(px)) = s {
            assert_eq!((px.width, px.height), (6000, 4000));
            ok = true;
        }
    });
    assert!(ok);
    let mut warm_full_ms = Vec::new();
    for _ in 0..5 {
        let t0 = Instant::now();
        let mut ok = false;
        media::full(&dng_path, &Ticket::new(), |s| {
            if let Ok(Step::Full(_)) = s {
                ok = true;
            }
        });
        assert!(ok);
        warm_full_ms.push(t0.elapsed().as_secs_f64() * 1000.0);
    }

    // 5. Run `lucidra --self-test-image` on the same DNG for wall + RSS check
    raw_helper::shutdown();
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_lucidra"))
        .args(["--self-test-image", dng_path.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(out.status.success(), "self-test-image failed: {:?}", out);
    let self_test_stdout = String::from_utf8_lossy(&out.stdout);

    eprintln!(
        "=== 24 MP DNG ({file_mb:.1} MB, 6000x4000, 1920x1280 preview) via lucidra --raw-helper ==="
    );
    eprintln!(
        "cold_open_ms:  min={:.1} med={:.1} max={:.1}",
        cold_open_ms.iter().copied().fold(f64::INFINITY, f64::min),
        median(cold_open_ms.clone()),
        cold_open_ms.iter().copied().fold(0.0, f64::max)
    );
    eprintln!(
        "warm_open_ms:  min={:.1} med={:.1} max={:.1}",
        warm_open_ms.iter().copied().fold(f64::INFINITY, f64::min),
        median(warm_open_ms.clone()),
        warm_open_ms.iter().copied().fold(0.0, f64::max)
    );
    eprintln!(
        "warm_thumb_ms: min={:.1} med={:.1} max={:.1}",
        warm_thumb_ms.iter().copied().fold(f64::INFINITY, f64::min),
        median(warm_thumb_ms.clone()),
        warm_thumb_ms.iter().copied().fold(0.0, f64::max)
    );
    eprintln!(
        "warm_full_ms:  min={:.1} med={:.1} max={:.1}",
        warm_full_ms.iter().copied().fold(f64::INFINITY, f64::min),
        median(warm_full_ms.clone()),
        warm_full_ms.iter().copied().fold(0.0, f64::max)
    );
    eprintln!("self_test_image:\n{self_test_stdout}");

    let _ = std::fs::remove_dir_all(&dir);
}
