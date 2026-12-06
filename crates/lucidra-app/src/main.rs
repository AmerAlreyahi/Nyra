// SPDX-License-Identifier: GPL-3.0-or-later
//! Lucidra: the binary. Flags:
//!
//! - `--version`: prints the version and exits.
//! - `--measure-startup`: prints `PERF first_frame_ms=<ms>` (process `main` to the first drawn
//!   frame) and exits; reads and writes no settings (`scripts/perf/run.sh`).
//! - `--tiny-skia`: draws with the CPU renderer (iced's fallback, ADR 0001) instead of wgpu.
//! - `--no-settings`: neither reads nor writes the settings file.
//!
//! A Windows release build is a GUI program: a double-click opens no console window. Started
//! from a terminal, it writes its output there (`lucidra_platform::console::attach_parent`).
//! Debug builds keep the console.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]
use std::process::ExitCode;
use std::time::Instant;

use lucidra_app::Options;

const HELP: &str = "usage: lucidra [--version] [--measure-startup] [--tiny-skia] [--no-settings]";

fn main() -> ExitCode {
    let started = Instant::now();
    #[cfg(all(windows, not(debug_assertions)))]
    lucidra_platform::console::attach_parent();
    let mut options = Options::default();
    let mut cpu = false;
    for arg in std::env::args().skip(1) {
        match arg.as_str() {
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
