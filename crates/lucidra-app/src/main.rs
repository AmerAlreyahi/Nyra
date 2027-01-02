// SPDX-License-Identifier: GPL-3.0-or-later
//! Nyra: the binary. Flags:
//!
//! - `--version`: prints the version and exits.
//! - `--measure-startup`: prints `PERF first_frame_ms=<ms>` (process `main` to the first drawn
//!   frame) and exits; reads and writes no settings (`scripts/perf/run.sh`).
//! - `--tiny-skia`: draws with the CPU renderer (iced's fallback, ADR 0001) instead of wgpu.
//! - `--no-settings`: neither reads nor writes the settings file.
//! - `--self-test-audio <file>`: plays `<file>` through libmpv to a null audio output and exits
//!   0 when it played to its end (CI's installer smoke, ADR 0010); no window.
//! - `--self-test-video <file>`: plays `<file>` through the video pipeline (libmpv, the software
//!   render into the frame buffers) to a null audio output, prints `PERF video_first_frame_ms=…`
//!   and the frames rendered, and exits 0 at its end (CI's smoke on all three OS, AC-VIDEO-14);
//!   no window.
//! - `--self-test-image <file>`: decodes `<file>` through the Viewer's pipeline (header, embedded
//!   preview, screen level for a 2560 × 1440 stage, full level), prints `PERF` lines and exits 0
//!   (1 when it does not decode); no window (CI's smoke, AC-VIEW-12).
//! - `--self-test-update` (only built with the `update-e2e` feature): check, download, verify and
//!   apply an update from the feed named in `NYRA_UPDATE_FEED` as on quit; exits 0, or non-zero
//!   with the name of the check that refused on stderr (CI's N to N+1 job, AC-UPD-1).
//! - `<path>`: opens an image (the Viewer, with its folder), a folder (its first image) or music
//!   (the player). This is how the OS's "Open with" and file associations start Nyra. A
//!   relative path is made absolute against the working directory. After `--` every argument is
//!   a path (`nyra -- --odd-name.jpg`).
//!
//! One Lucidra per user and library (ADR 0015): when one already runs, a launch hands it its paths
//! (none: its window only comes to the front) and exits before it makes a window. Not for the
//! self-tests, `--version` / `--help`, and not when the library is off (`--no-settings` without
//! `LUCIDRA_DATA_DIR`).
//!
//! A Windows release build is a GUI program: a double-click opens no console window. Started
//! from a terminal, it writes its output there (`lucidra_platform::console::attach_parent`).
//! Debug builds keep the console.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]
use std::process::ExitCode;
use std::time::Instant;

use lucidra_app::Options;
use lucidra_platform::instance;

/// How long a second launch waits for the running Lucidra's answer before it starts on its own
/// (the running one answers from its listener thread, so this only runs out when it is stuck).
const FORWARD_TIMEOUT: std::time::Duration = std::time::Duration::from_millis(1500);
// (the running instance gives a sender less than a launch waits: an idle peer never makes a
// launch that still waits give up, break B3)
const _: () =
    assert!(lucidra_platform::instance::SERVE_DEADLINE.as_millis() < FORWARD_TIMEOUT.as_millis());

const HELP: &str = "usage: nyra [--version] [--measure-startup] [--tiny-skia] [--no-settings] [--check-library]\n               [--self-test-audio <file>] [--self-test-video <file>]\n               [--self-test-image <file>] [--] [<file or folder>]";

fn main() -> ExitCode {
    // Hidden RAW helper subcommand (ADR 0017): enter before iced, wgpu, mpv, or single-instance
    // initialisation so the helper starts in ~10 ms with ~6 MB RSS.
    if std::env::args_os()
        .nth(1)
        .is_some_and(|a| a == "--raw-helper")
    {
        lucidra_media::image::raw_helper::serve();
    }
    // Hidden frame-grab helper subcommand (ADR 0018): libmpv in a child, never in the app.
    if std::env::args_os()
        .nth(1)
        .is_some_and(|a| a == "--grab-helper")
    {
        lucidra_player::mpv::grab::serve();
    }
    // Hidden subcommand for saving a part of a film as a file: the same, in a child of its own.
    if std::env::args_os()
        .nth(1)
        .is_some_and(|a| a == "--convert-helper")
    {
        lucidra_player::mpv::convert::serve();
    }
    let started = Instant::now();
    // mpv needs the C numeric locale; set once, before any thread exists
    lucidra_player::mpv::use_c_numeric_locale();
    // (before any thread too: mpv's threads otherwise leave many arenas of freed pages)
    lucidra_player::limit_heap_arenas();
    #[cfg(all(windows, not(debug_assertions)))]
    lucidra_platform::console::attach_parent();
    lucidra_platform::gpu::prefer_backend();
    lucidra_platform::gpu::prefer_power();
    let mut options = Options::default();
    let mut cpu = false;
    let mut args = std::env::args_os().skip(1);
    let mut paths = Vec::new();
    while let Some(arg_os) = args.next() {
        let arg = arg_os.to_string_lossy().into_owned();
        match arg.as_str() {
            // the end of the options: the rest are paths, even ones that start with "-"
            "--" => {
                paths.extend(args.by_ref());
                break;
            }
            "--self-test-image" => {
                let Some(file) = args.next() else {
                    eprintln!("nyra: --self-test-image needs a file\n{HELP}");
                    return ExitCode::from(2);
                };
                return self_test_image(std::path::Path::new(&file));
            }
            "--self-test-video" => {
                let Some(file) = args.next() else {
                    eprintln!("nyra: --self-test-video needs a file\n{HELP}");
                    return ExitCode::from(2);
                };
                return self_test_video(std::path::Path::new(&file));
            }
            // CI's N to N+1 job only (feature `update-e2e`, never in a release build)
            #[cfg(feature = "update-e2e")]
            "--self-test-update" => {
                return match lucidra_app::updates::self_test() {
                    Ok(()) => ExitCode::SUCCESS,
                    Err(e) => {
                        eprintln!("nyra: update refused or failed ({}): {e}", e.check());
                        ExitCode::FAILURE
                    }
                };
            }
            "--self-test-audio" => {
                let Some(file) = args.next() else {
                    eprintln!("nyra: --self-test-audio needs a file\n{HELP}");
                    return ExitCode::from(2);
                };
                return self_test_audio(std::path::Path::new(&file));
            }
            "--check-library" => return check_library(),
            "--version" | "-V" => {
                println!("{} {}", lucidra_core::APP_NAME, env!("CARGO_PKG_VERSION"));
                return ExitCode::SUCCESS;
            }
            "--help" | "-h" => {
                println!("{HELP}");
                return ExitCode::SUCCESS;
            }
            "--measure-startup" => {
                options.measure_startup = Some(started);
                options.no_settings = true;
            }
            "--tiny-skia" => cpu = true,
            "--no-settings" => options.no_settings = true,
            other if other.starts_with("--") => {
                eprintln!("nyra: unknown argument {other:?}\n{HELP}");
                return ExitCode::from(2);
            }
            // a path (kept as the OS gave it: non-UTF-8 names open too)
            _ => paths.push(arg_os),
        }
    }
    // the paths, absolute, a folder known (one stat each; the same list opens here or is
    // forwarded)
    let items: Vec<instance::Item> = (paths.iter().take(instance::MAX_PATHS))
        .map(|p| {
            let path = absolute(p);
            instance::Item {
                folder: path.is_dir(),
                path,
            }
        })
        .collect();
    // the app was called Lucidra: its folders move to Nyra's once, before anything reads them
    if !options.no_settings {
        lucidra_core::migrate::from_lucidra();
    }
    // one Nyra per user and library (ADR 0015): before anything else is made
    let library_on =
        !options.no_settings || std::env::var_os(lucidra_core::paths::DATA_DIR_ENV).is_some();
    if library_on
        && let (Some(dir), Some(data)) = (
            lucidra_core::paths::instance_dir(),
            lucidra_core::paths::data_dir(),
        )
        && let Ok(at) = instance::Endpoint::new(&dir, &data)
            .inspect_err(|why| eprintln!("nyra: single instance off: {why}"))
    {
        let checked = Instant::now();
        match instance::claim(&at, &items, FORWARD_TIMEOUT) {
            instance::Claim::Primary(p) => options.instance = Some(std::sync::Arc::new(p)),
            instance::Claim::Forwarded => return ExitCode::SUCCESS,
            // (it starts on its own; the library's lock then says the catalog is in use)
            instance::Claim::Alone(why) => eprintln!("nyra: single instance off: {why}"),
        }
        if options.measure_startup.is_some() {
            println!(
                "PERF instance_check_ms={:.2}",
                checked.elapsed().as_secs_f64() * 1e3
            );
        }
    }
    // what this launch opens is what a forwarded one would (AC-SI-9, break B4)
    options.open = items;
    if cpu {
        // SAFETY: set before any other thread exists (iced reads it when it makes the renderer).
        unsafe { std::env::set_var("ICED_BACKEND", "tiny-skia") };
    }
    // (after the single-instance check: a launch that only hands its file over wakes nothing)
    if std::env::var("ICED_BACKEND").as_deref() != Ok("tiny-skia") {
        #[cfg(windows)]
        lucidra_app::direct3d::start();
        lucidra_platform::gpu::wake();
    }
    let code = match lucidra_app::run(options) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("nyra: {e}");
            ExitCode::FAILURE
        }
    };
    lucidra_media::image::raw_helper::shutdown();
    lucidra_player::mpv::grab::child::shutdown();
    // (the TV first: what makes its film would be let go under it)
    lucidra_app::cast::show::shutdown();
    lucidra_player::mpv::convert::child::shutdown();
    lucidra_tag::client::shutdown();
    code
}

/// `arg` as an absolute path (review should-fix 5: `nyra photo.jpg` listed its folder as
/// `./photo.jpg`, lost the shown image and decoded it twice; Explorer and `xdg-open` got a path
/// relative to another directory). No symlink is resolved (the folder is the one named).
fn absolute(arg: &std::ffi::OsStr) -> std::path::PathBuf {
    let path = std::path::Path::new(arg);
    std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf())
}

/// `println!` that ignores a closed stdout (`| head`): the self-test never panics on output.
macro_rules! out {
    ($($t:tt)*) => {{
        use std::io::Write;
        let _ = writeln!(std::io::stdout(), $($t)*);
    }};
}

/// `--self-test-image <file>`: the Viewer's decode pipeline on `file`, timed (ms since the
/// open), and the pixel memory one screen level holds.
fn self_test_image(file: &std::path::Path) -> ExitCode {
    use lucidra_media::image::{self as media, Step, Ticket};
    let started = Instant::now();
    let ms = || started.elapsed().as_secs_f64() * 1e3;
    let mut failed = None;
    let mut screen_bytes = 0;
    media::open(file, (2560, 1440), &Ticket::new(), |step| match step {
        Ok(Step::Header(h)) => out!(
            "header {:?} {} x {} orientation {} ({} bytes)\nPERF image_header_ms={:.1}",
            h.format,
            h.width,
            h.height,
            h.orientation.tag(),
            h.file_bytes,
            ms()
        ),
        Ok(Step::Preview(p)) => out!(
            "preview {} x {}\nPERF image_preview_ms={:.1}",
            p.width,
            p.height,
            ms()
        ),
        Ok(Step::Meta(_)) => {}
        Ok(Step::Screen(p)) => {
            screen_bytes = p.pixels.len();
            out!(
                "screen {} x {}\nPERF image_screen_ms={:.1}",
                p.width,
                p.height,
                ms()
            )
        }
        Ok(Step::Full(_)) | Ok(Step::Animated(_, _)) => {}
        Err(e) => failed = Some(e),
    });
    if let Some(e) = failed {
        lucidra_media::image::raw_helper::shutdown();
        eprintln!("nyra: {}: {e}", file.display());
        return ExitCode::FAILURE;
    }
    let full_from = Instant::now();
    media::full(file, &Ticket::new(), |step| match step {
        Ok(Step::Full(p)) => out!(
            "full {} x {}\nPERF image_full_ms={:.1}",
            p.width,
            p.height,
            full_from.elapsed().as_secs_f64() * 1e3
        ),
        Ok(_) => {}
        Err(e) => failed = Some(e),
    });
    lucidra_media::image::raw_helper::shutdown();
    if let Some(e) = failed {
        eprintln!("nyra: {}: {e}", file.display());
        return ExitCode::FAILURE;
    }
    out!("PERF image_screen_bytes={screen_bytes}");
    ExitCode::SUCCESS
}

/// `--self-test-audio <file>`: libmpv loads, the file plays to its end on a null output.
fn self_test_audio(file: &std::path::Path) -> ExitCode {
    use lucidra_player::mpv::{self, Mpv};
    use lucidra_player::{AudioOptions, Event, PlaybackEngine};
    if let Err(why) = regular_file(file) {
        eprintln!("nyra: {}: {why}", file.display());
        return ExitCode::FAILURE;
    }
    let started = Instant::now();
    let (to, events) = std::sync::mpsc::channel();
    let options = AudioOptions {
        audio_out: Some("null".into()),
        ..AudioOptions::default()
    };
    let engine = match Mpv::new(&options, move |e| {
        let _ = to.send(e);
    }) {
        Ok(engine) => engine,
        Err(e) => {
            eprintln!("nyra: {e}");
            return ExitCode::FAILURE;
        }
    };
    if let Some((from, (major, minor))) = mpv::library_info() {
        out!("libmpv {} (client API {major}.{minor})", from.display());
    }
    engine.load(file, 0.0, false);
    let deadline = std::time::Duration::from_secs(30);
    let code = loop {
        match events.recv_timeout(deadline.saturating_sub(started.elapsed())) {
            Ok(Event::Started { duration, .. }) => {
                out!("started ({:.2} s)", duration.unwrap_or(0.0));
            }
            Ok(Event::Ended) => {
                out!(
                    "PERF self_test_audio_ms={:.1}",
                    started.elapsed().as_secs_f64() * 1e3
                );
                break ExitCode::SUCCESS;
            }
            Ok(Event::Failed { message, .. }) => {
                eprintln!("nyra: {}: {message}", file.display());
                break ExitCode::FAILURE;
            }
            Ok(_) => {}
            Err(_) => {
                eprintln!("nyra: {} did not finish within 30 s", file.display());
                break ExitCode::FAILURE;
            }
        }
    };
    engine.shutdown();
    code
}

/// `--self-test-video <file>`: libmpv loads, the file plays to its end through the software
/// render path into the frame buffers (a 1280 × 720 surface), on a null audio output.
fn self_test_video(file: &std::path::Path) -> ExitCode {
    use lucidra_player::mpv::{self, video::VideoMpv};
    use lucidra_player::{VideoEngine, VideoEvent, VideoOptions};
    if let Err(why) = regular_file(file) {
        eprintln!("nyra: {}: {why}", file.display());
        return ExitCode::FAILURE;
    }
    let started = Instant::now();
    let (to, events) = std::sync::mpsc::channel();
    let options = VideoOptions {
        audio_out: Some("null".into()),
        ..VideoOptions::default()
    };
    let engine = match VideoMpv::new(&options, move |e| {
        let _ = to.send(e);
    }) {
        Ok(engine) => engine,
        Err(e) => {
            eprintln!("nyra: {e}");
            return ExitCode::FAILURE;
        }
    };
    let made_ms = started.elapsed().as_secs_f64() * 1e3;
    if let Some((from, (major, minor))) = mpv::library_info() {
        out!("libmpv {} (client API {major}.{minor})", from.display());
    }
    out!("PERF video_engine_ms={made_ms:.1}");
    let frames = engine.frames();
    frames.set_target(1280, 720);
    let opened = Instant::now();
    engine.load(file, 0.0, false);
    let deadline = std::time::Duration::from_secs(60);
    let mut first = None;
    let mut seek_to = None;
    let code = loop {
        match events.recv_timeout(deadline.saturating_sub(started.elapsed())) {
            Ok(VideoEvent::Loaded { duration, .. }) => {
                out!(
                    "loaded ({:.2} s)\nPERF video_loaded_ms={:.1}",
                    duration.unwrap_or(0.0),
                    opened.elapsed().as_secs_f64() * 1e3
                );
                seek_to = near_end(duration);
            }
            Ok(VideoEvent::Frame) => {
                // (what the surface does: take the newest frame, which allows the next wake-up)
                if let Some(f) = frames.take(0)
                    && first.is_none()
                    && f.width > 0
                {
                    first = Some(opened.elapsed());
                    out!(
                        "first frame {} x {}\nPERF video_first_frame_ms={:.1}",
                        f.width,
                        f.height,
                        opened.elapsed().as_secs_f64() * 1e3
                    );
                    // a long film: its last seconds (the end is what is checked, not the length)
                    if let Some(to) = seek_to.take() {
                        out!("seek to {to:.1} s");
                        engine.seek(to, true);
                    }
                }
            }
            Ok(VideoEvent::Ended) => {
                out!(
                    "PERF video_frames={}\nPERF self_test_video_ms={:.1}",
                    frames.published(),
                    started.elapsed().as_secs_f64() * 1e3
                );
                break match first {
                    Some(_) => ExitCode::SUCCESS,
                    None => {
                        eprintln!("nyra: {} ended without a frame", file.display());
                        ExitCode::FAILURE
                    }
                };
            }
            Ok(VideoEvent::Failed { message, .. }) => {
                eprintln!("nyra: {}: {message}", file.display());
                break ExitCode::FAILURE;
            }
            Ok(_) => {}
            Err(_) => {
                eprintln!("nyra: {} did not finish within 60 s", file.display());
                break ExitCode::FAILURE;
            }
        }
    };
    engine.shutdown();
    code
}

/// The self-tests play a file, never a folder (mpv would play one as a playlist) or a pipe.
fn regular_file(file: &std::path::Path) -> Result<(), &'static str> {
    match std::fs::metadata(file) {
        Ok(m) if m.is_file() => Ok(()),
        Ok(_) => Err("not a regular file (a folder, a pipe or a device)"),
        Err(_) => Err("not found"),
    }
}

/// Where `--self-test-video` jumps after the first frame: 5 s before the end of a film longer
/// than 30 s, so any length finishes well within the 60 s deadline.
fn near_end(duration: Option<f64>) -> Option<f64> {
    duration
        .filter(|d| d.is_finite() && *d > 30.0)
        .map(|d| d - 5.0)
}

#[cfg(test)]
#[path = "main_tests.rs"]
mod tests;

/// `--check-library`: opens the catalog read-only and loads it as the app does, then says what it
/// found or the exact error, on stdout and in `<data>/check-library.txt` (a Windows release build
/// has no console). For support: an empty library with no message.
fn check_library() -> ExitCode {
    let Some(dir) = lucidra_core::paths::data_dir() else {
        eprintln!("nyra: no data folder");
        return ExitCode::FAILURE;
    };
    let report = match lucidra_library::db::open_reader(&dir) {
        Err(e) => format!("open_reader failed: {e:?}"),
        Ok(c) => match lucidra_library::catalog::load(&c) {
            Ok(cat) => format!(
                "ok: items {} timeline {} images {} videos {} audio {} folders {}",
                cat.items.len(),
                cat.timeline.len(),
                cat.images,
                cat.videos,
                cat.audio,
                cat.dirs.len()
            ),
            Err(e) => format!("catalog::load failed: {e:?}"),
        },
    };
    println!("{report}");
    let _ = std::fs::write(dir.join("check-library.txt"), format!("{report}\n"));
    if report.starts_with("ok") {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}
