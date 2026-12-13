// SPDX-License-Identifier: GPL-3.0-or-later
use std::time::Duration;

use super::*;

fn gpu() {
    fade::set_cpu(false);
    motion::set_reduced(false);
    dir::set_default(false);
}

/// AC-ML-5 SLIDE: the arriving photo starts `SLIDE_SHIFT` px out on the travel side, fully
/// opaque (+16 ms after a step too), and ends in place; the leaving one is the mirror (fades out, drifts away); back
/// travels the other way; RTL swaps the sides; at rest nothing moves.
#[test]
fn ac_ml_5_a_step_slides_in_from_the_travel_side() {
    gpu();
    let t0 = Instant::now();
    let mut s = Slide::idle(t0);
    assert!(!s.moving(t0));
    s.start(true, t0);
    assert!(s.moving(t0));
    let (e, l) = (s.entering(t0), s.leaving(t0));
    assert_eq!(
        (e.alpha, e.dx),
        (1.0, motion::SLIDE_SHIFT),
        "forward: from the right, opaque at once"
    );
    assert_eq!((l.alpha, l.dx), (1.0, 0.0), "the old one starts in place");
    let first = s.entering(t0 + Duration::from_millis(16));
    assert_eq!(first.alpha, 1.0, "the new photo is never faint");
    let mid = t0 + Duration::from_millis(80);
    let (e, l) = (s.entering(mid), s.leaving(mid));
    assert!(e.alpha == 1.0 && e.dx > 0.0 && e.dx < motion::SLIDE_SHIFT);
    assert!(
        l.alpha > 0.0 && l.alpha < 1.0 && l.dx < 0.0,
        "the old one drifts left"
    );
    let end = t0 + Duration::from_secs(2);
    assert!(!s.moving(end));
    assert_eq!((s.entering(end).alpha, s.entering(end).dx), (1.0, 0.0));
    assert_eq!(s.leaving(end).alpha, 0.0);
    s.start(false, end);
    assert_eq!(
        s.entering(end).dx,
        -motion::SLIDE_SHIFT,
        "back: from the left"
    );
    dir::set_default(true);
    s.start(true, end);
    assert_eq!(
        s.entering(end).dx,
        -motion::SLIDE_SHIFT,
        "RTL forward: from the left"
    );
    dir::set_default(false);
}

/// AC-ML-8: no step moves under reduced motion or on the CPU renderer.
#[test]
fn ac_ml_8_a_step_is_instant_when_reduced_or_on_the_cpu() {
    gpu();
    let t0 = Instant::now();
    motion::set_reduced(true);
    let mut s = Slide::idle(t0);
    s.start(true, t0);
    assert!(!s.moving(t0), "reduced");
    assert_eq!(s.entering(t0).dx, 0.0);
    motion::set_reduced(false);
    fade::set_cpu(true);
    s.start(true, t0);
    assert!(!s.moving(t0), "cpu");
    fade::set_cpu(false);
}
