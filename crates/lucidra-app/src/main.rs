// SPDX-License-Identifier: GPL-3.0-or-later
//! Lucidra: the binary. Flags:
//!
//! - `--version`: prints the version and exits.
//! - `--measure-startup`: prints `PERF first_frame_ms=<ms>` (process `main` to the first drawn
//!   frame) and exits; reads and writes no settings (`scripts/perf/run.sh`).
//! - `--tiny-skia`: draws with the CPU renderer (iced's fallback, ADR 0001) instead of wgpu.
//! - `--no-settings`: neither reads nor writes the settings file.
//! - `--self-test-audio <file>`: plays `<file>` through libmpv to a null audio output and exits
//!   0 when it played to its end (CI's installer smoke, ADR 0010); no window.
//!
//! A Windows release build is a GUI program: a double-click opens no console window. Started
//! from a terminal, it writes its output there (`lucidra_platform::console::attach_parent`).
//! Debug builds keep the console.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]
use std::process::ExitCode;
use std::time::Instant;

use lucidra_app::Options;

const HELP: &str = "usage: lucidra [--version] [--measure-startup] [--tiny-skia] [--no-settings]\n               [--self-test-audio <file>]";

fn main() -> ExitCode {
    let started = Instant::now();
    // mpv needs the C numeric locale; set once, before any thread exists
    lucidra_player::mpv::use_c_numeric_locale();
    #[cfg(all(windows, not(debug_assertions)))]
    lucidra_platform::console::attach_parent();
    let mut options = Options::default();
    let mut cpu = false;
    let mut args = std::env::args_os().skip(1);
    while let Some(arg) = args.next() {
        let arg = arg.to_string_lossy().into_owned();
        match arg.as_str() {
            "--self-test-audio" => {
                let Some(file) = args.next() else {
                    eprintln!("lucidra: --self-test-audio needs a file\n{HELP}");
                    return ExitCode::from(2);
                };
                return self_test_audio(std::path::Path::new(&file));
            }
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
            other => {
                eprintln!("lucidra: unknown argument {other:?}\n{HELP}");
                return ExitCode::from(2);
            }
        }
    }
    if cpu {
        // SAFETY: set before any other thread exists (iced reads it when it makes the renderer).
        unsafe { std::env::set_var("ICED_BACKEND", "tiny-skia") };
    }
    match lucidra_app::run(options) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("lucidra: {e}");
            ExitCode::FAILURE
        }
    }
}

/// `println!` that ignores a closed stdout (`| head`): the self-test never panics on output.
macro_rules! out {
    ($($t:tt)*) => {{
        use std::io::Write;
        let _ = writeln!(std::io::stdout(), $($t)*);
    }};
}

/// `--self-test-audio <file>`: libmpv loads, the file plays to its end on a null output.
fn self_test_audio(file: &std::path::Path) -> ExitCode {
    use lucidra_player::mpv::{self, Mpv};
    use lucidra_player::{AudioOptions, Event, PlaybackEngine};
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
            eprintln!("lucidra: {e}");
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
                eprintln!("lucidra: {}: {message}", file.display());
                break ExitCode::FAILURE;
            }
            Ok(_) => {}
            Err(_) => {
                eprintln!("lucidra: {} did not finish within 30 s", file.display());
                break ExitCode::FAILURE;
            }
        }
    };
    engine.shutdown();
    code
}
