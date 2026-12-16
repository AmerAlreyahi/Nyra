// SPDX-License-Identifier: GPL-3.0-or-later
use super::*;

#[test]
fn a_histogram_puts_each_channel_in_its_bins() {
    // half pure red, half mid grey
    let mut px = Vec::new();
    for i in 0..200 {
        px.extend_from_slice(if i % 2 == 0 {
            &[255, 0, 0, 255]
        } else {
            &[128, 128, 128, 255]
        });
    }
    let h = Histogram::of_rgba(&px);
    assert_eq!(h.r.len(), Histogram::BINS);
    assert!(h.r[63] > 0.3 && h.r[32] > 0.3, "{:?}", &h.r[30..]);
    assert!(h.g[0] > 0.3 && h.g[63] < 0.01);
    // transparent pixels are skipped
    let empty = Histogram::of_rgba(&[0, 0, 0, 0]);
    assert!(empty.r.iter().all(|&v| v == 0.0));
}
