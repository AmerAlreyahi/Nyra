// SPDX-License-Identifier: GPL-3.0-or-later
//! `render-screens`: draws the registered design screens to PNGs (PLAN.md §15.3, §16).
//!
//! ```sh
//! cargo render-screens                       # everything (alias of the line below)
//! cargo run -p lucidra-design --profile design -- --group viewer
//! cargo run -p lucidra-design --profile design -- --screen viewer-toolbar --no-sheets
//! cargo run -p lucidra-design --profile design -- --logos   # design/brand/logo-<x>-<size>.png
//! ```
//!
//! Options: `--group <g>` (repeatable), `--screen <group-name>` (repeatable), `--out <dir>`
//! (default `design/screens` in the repository), `--accent iris|ember|lagoon` (default iris),
//! `--threads <n>`, `--no-sheets`, `--logos`, `--list`.
use std::path::PathBuf;

use lucidra_design::brand::Accent;
use lucidra_design::{Screen, render};

fn repo() -> PathBuf {
    let p = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    p.canonicalize().unwrap_or(p)
}

fn main() {
    let mut groups: Vec<String> = Vec::new();
    let mut ids: Vec<String> = Vec::new();
    let mut out = repo().join("design/screens");
    let mut accent = Accent::Iris;
    let mut threads = std::thread::available_parallelism().map_or(4, |n| n.get());
    let (mut sheets, mut logos, mut list) = (true, false, false);
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        let mut value = || {
            args.next().unwrap_or_else(|| {
                eprintln!("{a} needs a value");
                std::process::exit(2)
            })
        };
        match a.as_str() {
            "--group" => groups.push(value()),
            "--screen" => ids.push(value()),
            "--out" => out = PathBuf::from(value()),
            "--accent" => {
                let v = value();
                accent = Accent::parse(&v).unwrap_or_else(|| {
                    eprintln!("unknown accent {v} (iris, ember, lagoon)");
                    std::process::exit(2)
                })
            }
            "--threads" => threads = value().parse().unwrap_or(threads),
            "--no-sheets" => sheets = false,
            "--logos" => logos = true,
            "--list" => list = true,
            "-h" | "--help" => {
                eprintln!(
                    "render-screens [--group g]… [--screen group-name]… [--out dir] \
                     [--accent iris|ember|lagoon] [--threads n] [--no-sheets] [--logos] [--list]"
                );
                return;
            }
            other => {
                eprintln!("unknown argument {other} (--help)");
                std::process::exit(2)
            }
        }
    }
    let all = lucidra_design::all();
    if list {
        for s in &all {
            println!("{}  {}x{}", s.id(), s.size.width, s.size.height);
        }
        return;
    }
    if logos {
        let dir = repo().join("design/brand");
        match render::logos(&dir) {
            Ok(files) => eprintln!("{} logo PNGs in {}", files.len(), dir.display()),
            Err(e) => {
                eprintln!("logos: {e}");
                std::process::exit(1)
            }
        }
        if groups.is_empty() && ids.is_empty() {
            return;
        }
    }
    let chosen: Vec<Screen> = all
        .iter()
        .filter(|s| groups.is_empty() || groups.iter().any(|g| g == s.group))
        .filter(|s| ids.is_empty() || ids.contains(&s.id()))
        .copied()
        .collect();
    if chosen.is_empty() {
        eprintln!("no screen matches (--list shows them)");
        std::process::exit(2);
    }
    let started = std::time::Instant::now();
    eprintln!(
        "{} screens x 8 variants, accent {}, {threads} threads -> {}",
        chosen.len(),
        accent.id(),
        out.display()
    );
    if let Err(e) = render::screens(&chosen, accent, &out, threads) {
        eprintln!("render: {e}");
        std::process::exit(1);
    }
    if sheets {
        let mut seen: Vec<&str> = chosen.iter().map(|s| s.group).collect();
        seen.dedup();
        for g in seen {
            // a sheet shows the whole group: only the screens drawn now when filtered by id
            let members: Vec<Screen> = chosen.iter().filter(|s| s.group == g).copied().collect();
            match render::contact_sheet(g, &members, &out) {
                Ok(p) => eprintln!("sheet {}", p.display()),
                Err(e) => eprintln!("sheet {g}: {e}"),
            }
        }
    }
    eprintln!("done in {:.1} s", started.elapsed().as_secs_f32());
}
