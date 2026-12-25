// SPDX-License-Identifier: GPL-3.0-or-later
use super::*;

/// Guard `ac_upd_guard_keys`: exactly two embedded keys, both parse and differ.
#[test]
fn ac_upd_guard_keys_two_distinct_keys_parse() {
    assert_eq!(PUBLIC_KEYS.len(), 2);
    assert_eq!(builtin().len(), 2);
    assert_ne!(PUBLIC_KEYS[0], PUBLIC_KEYS[1]);
}
