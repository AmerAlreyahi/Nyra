// SPDX-License-Identifier: GPL-3.0-or-later
//! What the Quality sort says of some pictures (docs/specs/sorting.md, AC-SO-11), the best first:
//! `cargo run --release -p lucidra-media --example picture_quality -- FILE...`
use std::path::Path;
use std::time::Instant;

use lucidra_media::image::{decode, quality};

fn main() {
    let mut told = Vec::new();
    for file in std::env::args().skip(1) {
        let path = Path::new(&file);
        let size = decode::read(path).and_then(|s| decode::header(&s));
        let (w, h, bytes) = size.map_or((0, 0, 0), |h| (h.width, h.height, h.file_bytes));
        let start = Instant::now();
        let share = quality::of_file(path);
        let ms = start.elapsed().as_millis();
        let pixels = f64::from(w) * f64::from(h);
        let (held, word) = match share {
            Ok(Some(s)) => (pixels * f64::from(s * s), format!("{s:.2} of its width")),
            Ok(None) => (0.0, "nothing to tell it by".into()),
            Err(e) => (0.0, e.to_string()),
        };
        told.push((
            held,
            format!("{w} x {h}, {} KB, {word}, {ms} ms: {file}", bytes / 1024),
        ));
    }
    told.sort_by(|a, b| b.0.total_cmp(&a.0));
    for (held, line) in told {
        println!("{:6.2} megapixels held: {line}", held / 1e6);
    }
}
