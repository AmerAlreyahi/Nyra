// SPDX-License-Identifier: GPL-3.0-or-later
use super::*;

/// AC-UPD-2: equal, lower, pre-release and junk versions are never "newer".
#[test]
fn ac_upd_2_only_a_plain_greater_release_is_newer() {
    assert!(is_newer("0.2.0", "0.3.0"));
    assert!(is_newer("0.2.0", "0.2.1"));
    assert!(is_newer("0.9.9", "0.10.0"), "numeric, not text, order");
    assert!(is_newer("0.2.0-dev", "0.2.1"));
    assert!(!is_newer("0.2.0", "0.2.0"));
    assert!(!is_newer("0.3.0", "0.2.9"));
    assert!(!is_newer("0.2.0", "0.3.0-rc1"));
    assert!(!is_newer("0.2.0", "0.3.0+x"));
    assert!(!is_newer("0.2.0", "0.3"));
    assert!(!is_newer("0.2.0", "0.3.0.1"));
    assert!(!is_newer("0.2.0", ""));
    assert!(!is_newer("0.2.0", "a.b.c"));
    assert!(!is_newer("0.2.0", "0.-1.0"));
}
