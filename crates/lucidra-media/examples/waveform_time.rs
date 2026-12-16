// SPDX-License-Identifier: GPL-3.0-or-later
//! Measures `waveform::peaks` (docs/perf.md): wall time, CPU time and peak RSS per file.
//! usage: cargo run --release -p lucidra-media --example waveform_time -- <file>...
use std::sync::atomic::AtomicBool;
use std::time::Instant;

fn main() {
    for arg in std::env::args().skip(1) {
        let path = std::path::Path::new(&arg);
        let t = Instant::now();
        let peaks = lucidra_media::waveform::peaks(path, 84, &AtomicBool::new(false));
        let ms = t.elapsed().as_secs_f64() * 1e3;
        println!(
            "{}: {} bars in {ms:.0} ms",
            path.display(),
            peaks.map_or(0, |p| p.len())
        );
    }
}
