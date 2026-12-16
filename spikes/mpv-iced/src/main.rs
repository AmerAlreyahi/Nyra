//! Spike A – video: iced 0.14 (wgpu) + libmpv via `mpv-engine`, floating controls over video.
//!
//! Usage: `mpv-iced-spike [--sw] [--headless] [--exit-after SECS] [--json PATH] FILE`
//!
//! - default: GPU export path (mpv renders on a hidden GL context into DMA-BUF / shared D3D11
//!   texture / IOSurface; the frame is imported into iced's wgpu 27 device, no pixel copies);
//!   falls back to the SW path automatically if export or import fails.
//! - `--sw`: force the SW path (mpv software render API → RGBA → `queue.write_texture`).
//! - `--headless`: no window. libmpv renders through its SW render API into memory (proves
//!   libmpv loads, decodes and renders); `--null-vo` uses `vo=null` instead (decode only).
//! - `--exit-after SECS`: stop SECS seconds after the load is issued (CI).
//! - `--json PATH`: also write the report there (default `mpv-iced-report.json`).

mod app;
mod gpu_import;
mod headless;
mod metrics;
mod video;

use std::time::Instant;

#[derive(Debug, Clone)]
pub struct Args {
    pub file: String,
    pub sw: bool,
    pub headless: bool,
    pub null_vo: bool,
    pub exit_after: Option<f64>,
    pub json: Option<String>,
    /// Seconds to wait after the first window frame before loading (to sample idle RSS).
    pub load_delay: f64,
    pub hwdec: String,
}

fn usage() -> ! {
    eprintln!(
        "usage: mpv-iced-spike [--sw] [--headless [--null-vo]] [--exit-after SECS] \
         [--json PATH] [--load-delay SECS] [--hwdec MODE] FILE"
    );
    std::process::exit(2)
}

fn parse_args() -> Args {
    let mut it = std::env::args().skip(1);
    let mut args = Args {
        file: String::new(),
        sw: false,
        headless: false,
        null_vo: false,
        exit_after: None,
        json: Some("mpv-iced-report.json".into()),
        load_delay: 1.0,
        hwdec: "auto-safe".into(),
    };
    while let Some(a) = it.next() {
        match a.as_str() {
            "--sw" => args.sw = true,
            "--headless" => args.headless = true,
            "--null-vo" => args.null_vo = true,
            "--exit-after" => {
                args.exit_after = Some(
                    it.next()
                        .and_then(|v| v.parse().ok())
                        .unwrap_or_else(|| usage()),
                )
            }
            "--json" => args.json = Some(it.next().unwrap_or_else(|| usage())),
            "--no-json" => args.json = None,
            "--load-delay" => {
                args.load_delay = it
                    .next()
                    .and_then(|v| v.parse().ok())
                    .unwrap_or_else(|| usage())
            }
            "--hwdec" => args.hwdec = it.next().unwrap_or_else(|| usage()),
            "-h" | "--help" => usage(),
            s if s.starts_with("--") => {
                eprintln!("unknown flag {s}");
                usage()
            }
            _ => args.file = a,
        }
    }
    if args.file.is_empty() {
        usage()
    }
    args
}

fn main() {
    let t_start = Instant::now();
    let args = parse_args();
    let code = if args.headless {
        headless::run(&args, t_start)
    } else {
        app::run(args, t_start)
    };
    std::process::exit(code)
}
