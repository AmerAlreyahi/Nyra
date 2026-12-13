// SPDX-License-Identifier: GPL-3.0-or-later
use super::*;

#[test]
fn regions_are_independent() {
    let mut h = Hover::default();
    h.set(0, true);
    h.set(2, true);
    h.set(0, false);
    assert!(h.any(), "region 2 is still hovered");
    h.set(2, false);
    assert!(!h.any());
}
