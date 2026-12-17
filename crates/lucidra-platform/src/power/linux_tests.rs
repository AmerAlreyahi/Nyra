// SPDX-License-Identifier: GPL-3.0-or-later
use super::is_saver;

/// AC-SAVER-2 (Linux seam): only the `power-saver` profile is the OS saver.
#[test]
fn ac_saver_2_only_power_saver_is_the_saver() {
    assert!(is_saver("power-saver"));
    for p in ["balanced", "performance", "", "Power-Saver", "power-saver "] {
        assert!(!is_saver(p), "{p:?}");
    }
}
