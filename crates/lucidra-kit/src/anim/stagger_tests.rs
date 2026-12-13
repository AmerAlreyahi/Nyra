// SPDX-License-Identifier: GPL-3.0-or-later
use std::time::Duration;

use super::super::super::fade;
use super::*;

/// AC-ML-1: item i starts 30 ms after item i-1, the first 12 only (the rest start with the
/// last), so the whole entrance ends within 360 ms plus one item's spring.
#[test]
fn ac_ml_1_stagger_delays_by_index_and_caps_at_twelve() {
    assert_eq!(Stagger::delay(0), Duration::ZERO);
    assert_eq!(Stagger::delay(1), Duration::from_millis(30));
    assert_eq!(Stagger::delay(12), Duration::from_millis(360));
    assert_eq!(Stagger::delay(500), Duration::from_millis(360));
}

/// AC-ML-1: it moves from `restart` until the last item has come in, and not at all before
/// one or after.
#[test]
fn ac_ml_1_stagger_moves_only_between_restart_and_the_last_item() {
    fade::set_cpu(false);
    motion::set_reduced(false);
    let t0 = Instant::now();
    let mut s = Stagger::new();
    assert!(!s.moving(t0), "nothing entering until asked");
    s.restart(t0);
    assert!(s.moving(t0) && s.moving(t0 + Duration::from_millis(300)));
    assert!(!s.moving(t0 + Duration::from_millis(360) + motion::LIST_OPEN));
}

/// Review (low): a tile has the same widget tree entering and at rest (its hover lift lives in
/// it), and it is drawn as it is once it has arrived.
#[test]
fn ac_ml_1_a_tile_keeps_its_tree_from_entering_to_rest() {
    use iced::advanced::widget::Tree;
    fade::set_cpu(false);
    motion::set_reduced(false);
    let t0 = Instant::now();
    let mut s = Stagger::new();
    s.restart(t0);
    let shape = |now| {
        let el: Element<'_, ()> = s.view(now, 3, || iced::widget::Space::new().into());
        let t = Tree::new(&el);
        (t.tag, t.children.len(), t.children.first().map(|c| c.tag))
    };
    let mid = shape(t0 + Duration::from_millis(50));
    assert_eq!(mid, shape(t0 + Duration::from_secs(5)), "the tree changed");
}

/// AC-ML-8: reduced motion and the CPU renderer: nothing enters.
#[test]
fn ac_ml_8_stagger_is_instant_when_reduced_or_on_the_cpu() {
    let t0 = Instant::now();
    fade::set_cpu(false);
    motion::set_reduced(true);
    let mut s = Stagger::new();
    s.restart(t0);
    assert!(!s.moving(t0));
    // (turned on after the restart: nothing moves either)
    motion::set_reduced(false);
    s.restart(t0);
    assert!(s.moving(t0));
    motion::set_reduced(true);
    assert!(!s.moving(t0), "reduced motion stops a running entrance");
    motion::set_reduced(false);
    fade::set_cpu(true);
    s.restart(t0);
    assert!(!s.moving(t0));
    fade::set_cpu(false);
}
