// SPDX-License-Identifier: GPL-3.0-or-later
use std::time::Duration;

use super::super::super::fade;
use super::*;

/// AC-ML-1: the old stays until the new has come in (250 ms), the same value is no change,
/// and the clock stops when it is done.
#[test]
fn ac_ml_1_crossfade_runs_for_its_length_and_stops() {
    fade::set_cpu(false);
    motion::set_reduced(false);
    let t0 = Instant::now();
    let mut x = Crossfade::new("a", t0);
    assert!(!x.moving(t0) && !x.show("a", t0));
    assert!(x.show("b", t0) && x.value() == &"b");
    assert!(x.moving(t0 + Duration::from_millis(100)));
    assert!(!x.moving(t0 + motion::CROSSFADE));
}

/// AC-ML-1 (review, low): the old content is dropped once it has left.
#[test]
fn ac_ml_1_crossfade_prunes_the_old_content() {
    fade::set_cpu(false);
    motion::set_reduced(false);
    let t0 = Instant::now();
    let mut x = Crossfade::new("a", t0);
    x.show("b", t0);
    x.prune(t0 + Duration::from_millis(100));
    assert!(x.prev.is_some(), "still leaving");
    x.prune(t0 + motion::CROSSFADE);
    assert!(x.prev.is_none(), "gone");
}

/// AC-ML-1 (review 3): focus and scroll offset survive the start and the end of a crossfade.
#[test]
fn ac_ml_1_crossfade_keeps_the_content_state_across_the_motion() {
    fade::set_cpu(false);
    motion::set_reduced(false);
    let t0 = Instant::now();
    let ms = |n| t0 + Duration::from_millis(n);
    let mut x = Crossfade::new(1, t0);
    x.show(2, t0);
    let view = |now| x.view(now, |_| super::super::stateful());
    assert_eq!(
        super::super::state_kept(view, ms(100), ms(500)),
        (true, 50.0)
    );
    let mut x = Crossfade::new(1, t0);
    x.show(2, ms(1000));
    let view = |now| x.view(now, |_| super::super::stateful());
    assert_eq!(
        super::super::state_kept(view, ms(990), ms(1100)),
        (true, 50.0)
    );
}

/// AC-ML-8: instant under reduced motion and on the CPU renderer.
#[test]
fn ac_ml_8_crossfade_is_instant_when_reduced_or_on_the_cpu() {
    let t0 = Instant::now();
    fade::set_cpu(false);
    motion::set_reduced(true);
    let mut x = Crossfade::new(1, t0);
    x.show(2, t0);
    assert!(!x.moving(t0));
    motion::set_reduced(false);
    fade::set_cpu(true);
    let mut x = Crossfade::new(1, t0);
    x.show(2, t0);
    assert!(!x.moving(t0));
    fade::set_cpu(false);
}
