// SPDX-License-Identifier: GPL-3.0-or-later
use std::time::Duration;

use super::*;

/// AC-ML-6 (GLIDE): the edge is dark at rest, comes up over the frames after the pill gets
/// focus, goes back down when it loses it, and is instant on the CPU renderer.
#[test]
fn ac_ml_6_the_search_pills_edge_fades_in_and_out() {
    fade::set_cpu(false);
    motion::set_reduced(false);
    let t0 = Instant::now();
    let ms = |n| t0 + Duration::from_millis(n);
    FRAME.set(Some(t0));
    GLOW.set(Shown::at_rest(motion::WIDGET, false, t0));
    assert_eq!(level(false), 0.0);
    assert_eq!(level(true), 0.0, "focus just came: it starts dark");
    FRAME.set(Some(ms(60)));
    let mid = level(true);
    assert!(mid > 0.05 && mid < 1.0, "{mid}");
    FRAME.set(Some(ms(800)));
    assert_eq!(level(true), 1.0);
    assert!(!GLOW.get().moving(ms(800)));
    level(false);
    FRAME.set(Some(ms(840)));
    let down = level(false);
    assert!(down > 0.0 && down < 1.0, "{down}");
    FRAME.set(Some(ms(2000)));
    assert_eq!(level(false), 0.0);
    fade::set_cpu(true);
    assert_eq!(level(true), 1.0, "the CPU renderer");
    FRAME.set(None);
}

/// AC-ML-8: under reduced motion the edge is lit at once and nothing is left moving.
#[test]
fn ac_ml_8_the_edge_is_instant_when_motion_is_reduced() {
    fade::set_cpu(false);
    motion::set_reduced(true);
    let t0 = Instant::now();
    FRAME.set(Some(t0));
    GLOW.set(Shown::at_rest(motion::WIDGET, false, t0));
    assert_eq!(level(true), 1.0);
    assert!(!GLOW.get().moving(t0));
    assert_eq!(level(false), 0.0);
    assert!(!GLOW.get().moving(t0));
    motion::set_reduced(false);
    FRAME.set(None);
}
