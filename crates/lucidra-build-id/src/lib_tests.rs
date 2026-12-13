// SPDX-License-Identifier: GPL-3.0-or-later
#[test]
fn the_hash_is_stamped() {
    assert!(!super::BUILD_ID.is_empty());
}
