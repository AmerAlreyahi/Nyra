// SPDX-License-Identifier: GPL-3.0-or-later
use super::*;

#[test]
fn review_ss_5_shuffle_seed_has_entropy() {
    let mut a = Slideshow::default();
    let mut b = Slideshow::default();
    // Two fresh slideshows starting at the same synthetic Instant must not share a seed.
    let s1 = a.next_seed();
    let s2 = b.next_seed();
    assert_ne!(
        s1, s2,
        "fresh slideshows must get independent OS-seeded entropy"
    );
    assert_ne!(a.next_seed(), s1, "repeated calls must advance entropy");
}
