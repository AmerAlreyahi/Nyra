// SPDX-License-Identifier: GPL-3.0-or-later
use super::*;

/// AC-ML-5 chrome: a bar is in its place when shown, and away toward its own edge by
/// `CHROME_SHIFT` when clear; the sides follow the reading direction.
#[test]
fn ac_ml_5_chrome_bars_travel_toward_their_edge() {
    assert_eq!(shift(1.0, Edge::Top), Shift::NONE);
    assert_eq!(shift(0.0, Edge::Top).offset.y, -motion::CHROME_SHIFT);
    assert_eq!(shift(0.0, Edge::Bottom).offset.y, motion::CHROME_SHIFT);
    let half = shift(0.5, Edge::Bottom).offset.y;
    assert!(half > 0.0 && half < motion::CHROME_SHIFT);
    dir::set_default(false);
    assert!(shift(0.0, Edge::Start).offset.x < 0.0);
    assert!(shift(0.0, Edge::End).offset.x > 0.0);
    dir::set_default(true);
    assert!(shift(0.0, Edge::Start).offset.x > 0.0, "mirrored in RTL");
    assert!(shift(0.0, Edge::End).offset.x < 0.0);
    dir::set_default(false);
}
