// SPDX-License-Identifier: GPL-3.0-or-later
//! Integration tests for the `lucidra-raw` helper process (ADR 0017): normal open/develop/thumb
//! through the real child process, helper reuse & restart after crash, wall-clock timeout, OS
//! memory cap, cancellation, and every process-fatal breaker generator (`brk_04`, `brk_05`,
//! `brk_06`, `brk_14`, `brk_15`, `brk_17`) plus the breaker crash corpus when present.
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use lucidra_media::image::raw_helper;
use lucidra_media::image::testing::{ExifEntry as E, dng, solid_jpeg};
use lucidra_media::image::{self as media, Error, Format, Step, Ticket, thumb};

static SERIAL: Mutex<()> = Mutex::new(());

fn setup_helper() -> std::sync::MutexGuard<'static, ()> {
    let guard = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let exe = PathBuf::from(env!("CARGO_BIN_EXE_lucidra-raw"));
    raw_helper::set_executable(exe, Vec::new());
    guard
}

fn temp_dir(tag: &str) -> PathBuf {
    let dir =
        std::env::temp_dir().join(format!("lucidra-helper-test-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn valid_dng_bytes() -> Vec<u8> {
    let prev = solid_jpeg(800, 600, [40, 120, 200]);
    dng(
        128,
        96,
        |_, _| [10_000, 55_000, 10_000],
        Some((800, 600, &prev)),
        Some(1),
        &[E::Ascii(0x010F, "Nikon"), E::Ascii(0x0110, "Nikon Z8")],
        &[
            E::Ascii(0x9003, "2026:12:13 02:00:00"),
            E::Short(0x8827, 200),
            E::Ascii(0xA434, "NIKKOR Z 50mm f/1.8 S"),
        ],
        &[],
    )
}

/// Generates a TIFF/DNG whose IFD0 `next_ifd` pointer points back to IFD0 (offset 8):
/// `brk_04_ifd_self_loop` — loops infinitely in `rawler` until OOM or timeout.
fn gen_brk_04_ifd_self_loop() -> Vec<u8> {
    let mut b = valid_dng_bytes();
    // IFD0 starts at offset 8; count is u16 at [8..10]; next_ifd u32 is at 8 + 2 + count*12.
    let count = u16::from_le_bytes([b[8], b[9]]) as usize;
    let next_at = 8 + 2 + count * 12;
    b[next_at..next_at + 4].copy_from_slice(&8u32.to_le_bytes());
    b
}

/// Generates a TIFF/DNG with a huge entry count (`0x7FFF_FFFF`) on a tag: `brk_14_tiff_entry_count_bomb`.
fn gen_brk_14_entry_count_bomb() -> Vec<u8> {
    let mut b = valid_dng_bytes();
    // Patch the first IFD0 entry's count (bytes 14..18) to 0x7FFF_FFFF (type LONG -> 8 GB).
    b[12..14].copy_from_slice(&4u16.to_le_bytes()); // LONG
    b[14..18].copy_from_slice(&0x7FFF_FFFFu32.to_le_bytes());
    b
}

/// Generates a DNG with `TileWidth` (0x0142) = 300_000 and `TileLength` (0x0143) = 300_000:
/// `brk_05` / `brk_06` tile bomb.
fn gen_brk_05_tile_bomb() -> Vec<u8> {
    // Minimal TIFF/DNG with DNGVersion + TileWidth=300000 + TileLength=300000 on root/raw.
    let mut out = b"II\x2a\x00\x08\x00\x00\x00".to_vec();
    let entries: &[(u16, u16, u32, [u8; 4])] = &[
        (0x00FE, 4, 1, 0u32.to_le_bytes()),       // NewSubFileType = 0
        (0x0100, 4, 1, 64u32.to_le_bytes()),      // ImageWidth
        (0x0101, 4, 1, 64u32.to_le_bytes()),      // ImageLength
        (0x0102, 3, 1, [16, 0, 0, 0]),            // BitsPerSample
        (0x0103, 3, 1, [1, 0, 0, 0]),             // Compression = None
        (0x0106, 3, 1, 32803u32.to_le_bytes()),   // Photometric = CFA
        (0x0115, 3, 1, [1, 0, 0, 0]),             // SamplesPerPixel
        (0x0142, 4, 1, 300_000u32.to_le_bytes()), // TileWidth = 300000
        (0x0143, 4, 1, 300_000u32.to_le_bytes()), // TileLength = 300000
        (0x0144, 4, 1, 200u32.to_le_bytes()),     // TileOffsets
        (0x0145, 4, 1, 16u32.to_le_bytes()),      // TileByteCounts
        (0xC612, 1, 4, [1, 4, 0, 0]),             // DNGVersion
    ];
    out.extend_from_slice(&(entries.len() as u16).to_le_bytes());
    for &(tag, ty, cnt, val) in entries {
        out.extend_from_slice(&tag.to_le_bytes());
        out.extend_from_slice(&ty.to_le_bytes());
        out.extend_from_slice(&cnt.to_le_bytes());
        out.extend_from_slice(&val);
    }
    out.extend_from_slice(&0u32.to_le_bytes());
    out.resize(256, 0);
    out
}

/// Generates a DNG whose root IFD is a preview (`NewSubFileType=1`) with `TileWidth=300_000`
/// and `TileLength=300_000`: `brk_06` preview-IFD tile bomb.
fn gen_brk_06_preview_tile_bomb() -> Vec<u8> {
    let mut out = b"II\x2a\x00\x08\x00\x00\x00".to_vec();
    let entries: &[(u16, u16, u32, [u8; 4])] = &[
        (0x00FE, 4, 1, 1u32.to_le_bytes()), // NewSubFileType = 1 (preview)
        (0x0100, 4, 1, 800u32.to_le_bytes()), // ImageWidth
        (0x0101, 4, 1, 600u32.to_le_bytes()), // ImageLength
        (0x0102, 3, 1, [8, 0, 0, 0]),       // BitsPerSample
        (0x0103, 3, 1, [1, 0, 0, 0]),       // Compression = None
        (0x0106, 3, 1, [2, 0, 0, 0]),       // Photometric = RGB
        (0x0115, 3, 1, [3, 0, 0, 0]),       // SamplesPerPixel
        (0x0142, 4, 1, 300_000u32.to_le_bytes()), // TileWidth = 300000
        (0x0143, 4, 1, 300_000u32.to_le_bytes()), // TileLength = 300000
        (0x0144, 4, 1, 200u32.to_le_bytes()), // TileOffsets
        (0x0145, 4, 1, 16u32.to_le_bytes()), // TileByteCounts
        (0xC612, 1, 4, [1, 4, 0, 0]),       // DNGVersion
    ];
    out.extend_from_slice(&(entries.len() as u16).to_le_bytes());
    for &(tag, ty, cnt, val) in entries {
        out.extend_from_slice(&tag.to_le_bytes());
        out.extend_from_slice(&ty.to_le_bytes());
        out.extend_from_slice(&cnt.to_le_bytes());
        out.extend_from_slice(&val);
    }
    out.extend_from_slice(&0u32.to_le_bytes());
    out.resize(256, 0);
    out
}

/// Generates a DNG whose preview SubIFD has `SamplesPerPixel = 16387`: `brk_17`.
fn gen_brk_17_samples_per_pixel_bomb() -> Vec<u8> {
    let mut b = valid_dng_bytes();
    // Find SamplesPerPixel (tag 0x0115, SHORT=3, count=1, val=3) in the preview SubIFD and patch to 16387.
    let mut needle = [0u8; 12];
    needle[0..2].copy_from_slice(&0x0115u16.to_le_bytes());
    needle[2..4].copy_from_slice(&3u16.to_le_bytes());
    needle[4..8].copy_from_slice(&1u32.to_le_bytes());
    needle[8..10].copy_from_slice(&3u16.to_le_bytes());
    if let Some(pos) = b.windows(12).position(|w| w == needle) {
        b[pos + 8..pos + 10].copy_from_slice(&16_387u16.to_le_bytes());
    }
    b
}

/// Generates a minimal RW2 (`IIU\0`) header with 64×2 sensor and overflowing active area: `brk_15`.
fn gen_brk_15_tiny_rw2() -> Vec<u8> {
    let mut out = b"IIU\x00\x08\x00\x00\x00".to_vec();
    let entries: &[(u16, u16, u32, [u8; 4])] = &[
        (0x0002, 3, 1, [64, 0, 0, 0]),  // SensorWidth
        (0x0003, 3, 1, [2, 0, 0, 0]),   // SensorHeight
        (0x0004, 3, 1, [8, 0, 0, 0]),   // SensorTopBorder
        (0x0005, 3, 1, [8, 0, 0, 0]),   // SensorLeftBorder
        (0x0006, 3, 1, [200, 0, 0, 0]), // SensorBottomBorder (overflows)
        (0x0007, 3, 1, [8, 0, 0, 0]),   // SensorRightBorder
    ];
    out.extend_from_slice(&(entries.len() as u16).to_le_bytes());
    for &(tag, ty, cnt, val) in entries {
        out.extend_from_slice(&tag.to_le_bytes());
        out.extend_from_slice(&ty.to_le_bytes());
        out.extend_from_slice(&cnt.to_le_bytes());
        out.extend_from_slice(&val);
    }
    out.extend_from_slice(&0u32.to_le_bytes());
    out.resize(512, 0);
    out
}

fn assert_valid_dng_opens(path: &Path) {
    let mut got_header = false;
    let mut got_meta = false;
    let mut got_screen = false;
    media::open(path, (1920, 1080), &Ticket::new(), |step| match step {
        Ok(Step::Header(h)) => {
            assert_eq!(h.format, Format::Raw);
            assert_eq!((h.width, h.height), (128, 96));
            got_header = true;
        }
        Ok(Step::Meta(m)) => {
            assert_eq!(m.camera.as_deref(), Some("Nikon Z8"));
            assert_eq!(m.lens.as_deref(), Some("NIKKOR Z 50mm f/1.8 S"));
            got_meta = true;
        }
        Ok(Step::Screen(px)) => {
            assert_eq!((px.width, px.height), (800, 600));
            got_screen = true;
        }
        Ok(_) => {}
        Err(e) => panic!("valid DNG failed: {e}"),
    });
    assert!(got_header && got_meta && got_screen);
}

#[test]
fn adr_0017_helper_reuses_process_for_open_full_and_thumb() {
    let _g = setup_helper();
    let dir = temp_dir("reuse");
    let path = dir.join("shot.dng");
    std::fs::write(&path, valid_dng_bytes()).unwrap();

    // First open spawns the helper lazily
    assert_valid_dng_opens(&path);
    let pid1 = raw_helper::helper_pid().expect("helper running");

    // Full develop reuses the exact same helper PID
    let mut got_full = false;
    media::full(&path, &Ticket::new(), |step| match step {
        Ok(Step::Full(px)) => {
            assert_eq!((px.width, px.height), (128, 96));
            got_full = true;
        }
        Ok(_) => {}
        Err(e) => panic!("full develop failed: {e}"),
    });
    assert!(got_full);
    assert_eq!(raw_helper::helper_pid(), Some(pid1), "helper reused");

    // Library thumbnail routes through the helper too and reuses the same PID
    let t = thumb::make(&path, &Ticket::new(), |_| {}).expect("thumb via helper");
    assert_eq!((t.width, t.height), (320, 240));
    assert_eq!(raw_helper::helper_pid(), Some(pid1), "helper reused");

    raw_helper::shutdown();
    assert_eq!(raw_helper::helper_pid(), None);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn adr_0017_breaker_bombs_fail_friendly_and_helper_restarts() {
    let _g = setup_helper();
    // Bound infinite-loop cases (brk_04) so the test stays fast while still exercising real timeouts.
    unsafe {
        std::env::set_var("LUCIDRA_RAW_TIMEOUT_MS", "1000");
    }
    let dir = temp_dir("bombs");
    let good = dir.join("good.dng");
    std::fs::write(&good, valid_dng_bytes()).unwrap();

    assert_valid_dng_opens(&good);
    let initial_pid = raw_helper::helper_pid().expect("helper started");

    let cases: &[(&str, Vec<u8>)] = &[
        ("brk_04_ifd_loop.dng", gen_brk_04_ifd_self_loop()),
        ("brk_14_entry_count.dng", gen_brk_14_entry_count_bomb()),
        ("brk_05_tile_bomb.dng", gen_brk_05_tile_bomb()),
        (
            "brk_06_preview_tile_bomb.dng",
            gen_brk_06_preview_tile_bomb(),
        ),
        ("brk_17_spp_bomb.dng", gen_brk_17_samples_per_pixel_bomb()),
        ("brk_15_tiny_rw2.rw2", gen_brk_15_tiny_rw2()),
    ];
    for (name, bytes) in cases {
        let p = dir.join(name);
        std::fs::write(&p, bytes).unwrap();
        let mut err = None;
        media::open(&p, (1280, 800), &Ticket::new(), |step| {
            if let Err(e) = step {
                err = Some(e);
            }
        });
        assert!(
            matches!(err, Some(Error::Damaged(_) | Error::TooLarge)),
            "{name}: expected friendly Damaged/TooLarge error, got {err:?}"
        );
        // Also verify full() and thumb::make() never crash the parent process
        let mut full_err = None;
        media::full(&p, &Ticket::new(), |step| {
            if let Err(e) = step {
                full_err = Some(e);
            }
        });
        if !name.contains("spp_bomb") {
            assert!(full_err.is_some(), "{name}: full() must return an error");
        }
        let _ = thumb::make(&p, &Ticket::new(), |_| {});

        // Parent is still alive and the helper transparently restarts for the next valid RAW!
        assert_valid_dng_opens(&good);
    }

    // At least one of the bombs (brk_04 / brk_14) killed the helper, so PID changed on restart
    let after_pid = raw_helper::helper_pid().expect("helper restarted");
    assert_ne!(
        after_pid, initial_pid,
        "helper must have restarted with a new PID after bomb"
    );

    unsafe {
        std::env::remove_var("LUCIDRA_RAW_TIMEOUT_MS");
    }
    raw_helper::shutdown();
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn adr_0017_cancel_aborts_in_flight_request_and_recovers() {
    let _g = setup_helper();
    let dir = temp_dir("cancel");
    let good = dir.join("good.dng");
    let loop_dng = dir.join("loop.dng");
    std::fs::write(&good, valid_dng_bytes()).unwrap();
    std::fs::write(&loop_dng, gen_brk_04_ifd_self_loop()).unwrap();

    let ticket = Ticket::new();
    let cancel_handle = ticket.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(120));
        cancel_handle.cancel();
    });

    let t0 = Instant::now();
    let mut got_step = false;
    media::open(&loop_dng, (1280, 800), &ticket, |_| {
        got_step = true;
    });
    assert!(
        t0.elapsed() < Duration::from_secs(2),
        "cancellation must abort well before the 5 s open timeout, took {:?}",
        t0.elapsed()
    );
    assert!(!got_step, "cancelled request should emit no steps");

    // Next valid RAW recovers cleanly
    assert_valid_dng_opens(&good);
    raw_helper::shutdown();
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn adr_0017_wall_clock_timeout_and_memory_cap_recover_cleanly() {
    let _g = setup_helper();
    let dir = temp_dir("timeout-mem");
    let good = dir.join("good.dng");
    let loop_dng = dir.join("loop.dng");
    let entry_bomb = dir.join("entry.dng");
    std::fs::write(&good, valid_dng_bytes()).unwrap();
    std::fs::write(&loop_dng, gen_brk_04_ifd_self_loop()).unwrap();
    std::fs::write(&entry_bomb, gen_brk_14_entry_count_bomb()).unwrap();

    // Test wall-clock timeout (300 ms) on the IFD self-loop
    // SAFETY: serialized by SERIAL mutex; no other threads in this test mutate env vars.
    unsafe {
        std::env::set_var("LUCIDRA_RAW_TIMEOUT_MS", "300");
        std::env::set_var("LUCIDRA_RAW_MEM_LIMIT_MB", "256");
    }
    raw_helper::shutdown(); // pick up new mem limit on spawn

    let t0 = Instant::now();
    let mut err = None;
    media::open(&loop_dng, (1280, 800), &Ticket::new(), |step| {
        if let Err(e) = step {
            err = Some(e);
        }
    });
    assert!(
        matches!(err, Some(Error::Damaged(_))),
        "expected Damaged on timeout/OOM, got {err:?}"
    );
    assert!(
        t0.elapsed() < Duration::from_secs(3),
        "must abort within bounded timeout, took {:?}",
        t0.elapsed()
    );

    // Entry-count bomb under 256 MB memory cap fails cleanly and helper recovers
    let mut err2 = None;
    media::open(&entry_bomb, (1280, 800), &Ticket::new(), |step| {
        if let Err(e) = step {
            err2 = Some(e);
        }
    });
    assert!(matches!(err2, Some(Error::Damaged(_))));

    // Restore defaults and verify fresh helper works
    unsafe {
        std::env::remove_var("LUCIDRA_RAW_TIMEOUT_MS");
        std::env::remove_var("LUCIDRA_RAW_MEM_LIMIT_MB");
    }
    raw_helper::shutdown();
    assert_valid_dng_opens(&good);

    raw_helper::shutdown();
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn adr_0017_breaker_crash_corpus_never_kills_parent() {
    let crash_dir = Path::new(
        "/tmp/claude-1000/-home-az-work-MainHub-Apps-lucidra/9fb10524-da88-409d-b061-a668d2c32ee2/scratchpad/breaker-raw/crash",
    );
    if !crash_dir.is_dir() {
        return;
    }
    let _g = setup_helper();
    // Use a short timeout so any infinite-loop crash input finishes quickly.
    unsafe {
        std::env::set_var("LUCIDRA_RAW_TIMEOUT_MS", "1000");
    }
    let dir = temp_dir("corpus");
    let good = dir.join("good.dng");
    std::fs::write(&good, valid_dng_bytes()).unwrap();

    let mut tested = 0usize;
    for entry in std::fs::read_dir(crash_dir).unwrap().flatten() {
        let p = entry.path();
        if !p.is_file() {
            continue;
        }
        // Copy with a `.dng` extension if `.bin` so Format::Raw routes every crash file through the helper
        let target = if p.extension().is_some_and(|e| e == "bin") {
            let copy = dir.join(format!("{}.dng", p.file_stem().unwrap().to_string_lossy()));
            std::fs::copy(&p, &copy).unwrap();
            copy
        } else {
            p
        };
        media::open(&target, (1280, 800), &Ticket::new(), |_| {});
        media::full(&target, &Ticket::new(), |_| {});
        let _ = thumb::make(&target, &Ticket::new(), |_| {});
        tested += 1;
    }
    unsafe {
        std::env::remove_var("LUCIDRA_RAW_TIMEOUT_MS");
    }
    assert!(tested > 0, "expected breaker crash files");
    // After surviving every single crash file in the corpus, a valid DNG still opens cleanly!
    assert_valid_dng_opens(&good);
    raw_helper::shutdown();
    let _ = std::fs::remove_dir_all(&dir);
}
