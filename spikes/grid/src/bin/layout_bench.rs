//! Headless benchmark of the grid layout math (Spike C). No GPU, no window.
//!
//!   layout-bench [--items 100000] [--json out.json]
//!
//! Measures: full justified/square layout for N items at common window widths, a window-resize
//! sweep (relayout every frame while dragging), and visible-range queries at random scroll
//! offsets. Prints a table to stderr and JSON to stdout.

use std::hint::black_box;
use std::time::Instant;

use spike_grid::{Layout, Mode, sample_aspects};

fn arg(args: &[String], name: &str) -> Option<String> {
    args.iter()
        .position(|a| a == name)
        .and_then(|i| args.get(i + 1).cloned())
}

/// Run `f` repeatedly (>= `min_iters`, ~0.5 s) and return (min, median) in ms.
fn time_ms(min_iters: usize, mut f: impl FnMut()) -> (f64, f64) {
    let mut v = Vec::new();
    let start = Instant::now();
    while v.len() < min_iters || (start.elapsed().as_secs_f64() < 0.5 && v.len() < 1000) {
        let t = Instant::now();
        f();
        v.push(t.elapsed().as_secs_f64() * 1000.0);
    }
    v.sort_by(|a, b| a.partial_cmp(b).unwrap());
    (v[0], v[v.len() / 2])
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let n: usize = arg(&args, "--items")
        .and_then(|s| s.parse().ok())
        .unwrap_or(100_000);
    let aspects = sample_aspects(n, 0x5eed);
    let mut results = Vec::new();

    let modes = [
        ("justified", Mode::Justified { row_h: 220.0 }),
        ("square", Mode::Square { cell: 180.0 }),
    ];
    for (name, mode) in modes {
        for width in [1280.0f32, 1920.0, 2560.0, 3440.0, 3840.0] {
            let mut l = Layout::new(&aspects, mode, width, 4.0);
            let (min, med) = time_ms(10, || {
                l.relayout(black_box(&aspects), width);
                black_box(&l);
            });
            eprintln!(
                "layout {name:<9} n={n} width={width:>4}: min {min:>7.3} ms  median {med:>7.3} ms  rows={} height={:.0}px",
                l.rows.len(),
                l.height
            );
            results.push(format!(
                r#"{{"bench":"layout","mode":"{name}","items":{n},"width":{width},"rows":{},"height_px":{:.0},"ms_min":{min:.4},"ms_median":{med:.4}}}"#,
                l.rows.len(),
                l.height
            ));
        }
    }

    // Window-resize drag: 120 consecutive widths, relayout each (what a live resize costs/frame).
    for (name, mode) in modes {
        let mut l = Layout::new(&aspects, mode, 1600.0, 4.0);
        let t = Instant::now();
        for k in 0..120 {
            l.relayout(&aspects, 1600.0 + k as f32 * 8.0);
            black_box(&l);
        }
        let per = t.elapsed().as_secs_f64() * 1000.0 / 120.0;
        eprintln!("resize sweep {name:<9}: {per:.3} ms per relayout (120 widths)");
        results.push(format!(
            r#"{{"bench":"resize_sweep","mode":"{name}","items":{n},"ms_per_relayout":{per:.4}}}"#
        ));
    }

    // Visible-range queries at pseudo-random scroll offsets (viewport 1440 px tall).
    for (name, mode) in modes {
        let l = Layout::new(&aspects, mode, 2560.0, 4.0);
        let q = 1_000_000u64;
        let mut s = 0x9e3779b97f4a7c15u64;
        let mut total = 0usize;
        let t = Instant::now();
        for _ in 0..q {
            s = s
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            let y0 = (s >> 11) as f64 / (1u64 << 53) as f64 * l.height as f64;
            let r = l.visible(y0 as f32, y0 as f32 + 1440.0);
            total += r.len();
        }
        let ns = t.elapsed().as_secs_f64() * 1e9 / q as f64;
        let avg = total as f64 / q as f64;
        eprintln!("visible query {name:<9}: {ns:.1} ns/query, avg {avg:.1} items visible");
        results.push(format!(
            r#"{{"bench":"visible_query","mode":"{name}","items":{n},"ns_per_query":{ns:.2},"avg_visible":{avg:.1}}}"#
        ));
    }

    let mem = std::mem::size_of::<spike_grid::Rect>() * n;
    eprintln!(
        "rect storage: {:.1} MB for {n} items",
        mem as f64 / 1048576.0
    );
    let json = format!(
        r#"{{"tool":"spike-grid layout-bench","os":"{}","arch":"{}","items":{n},"rect_storage_mb":{:.2},"results":[{}]}}"#,
        std::env::consts::OS,
        std::env::consts::ARCH,
        mem as f64 / 1048576.0,
        results.join(",")
    );
    if let Some(p) = arg(&args, "--json") {
        std::fs::write(&p, &json).expect("write json");
    }
    println!("{json}");
}
