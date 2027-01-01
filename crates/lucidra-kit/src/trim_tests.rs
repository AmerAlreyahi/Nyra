// SPDX-License-Identifier: GPL-3.0-or-later
use super::*;

const B: Rectangle = Rectangle {
    x: 0.0,
    y: 0.0,
    width: 1000.0 + 2.0 * k::HANDLE,
    height: k::HEIGHT,
};

fn trim() -> Trim<'static, Touch> {
    Trim::new((100.0, 200.0), 1000.0, 150.0, |t| t).part(130.0, 160.0)
}

/// `x` on the pictures, at their middle.
fn p(x: f32) -> Point {
    Point::new(k::HANDLE + x, k::OVER + k::STRIP_H / 2.0)
}

/// AC-CV-10: each end is taken by its handle, outside the part and a little inside; the pictures between and
/// around are the film's place, the thin line the whole film's.
#[test]
fn ac_cv_10_what_a_press_takes_hold_of() {
    let t = trim();
    assert_eq!(t.hold(B, p(295.0)), (Hold::First, 5.0));
    assert_eq!(t.hold(B, p(304.0)), (Hold::First, -4.0));
    assert_eq!(t.hold(B, p(605.0)), (Hold::Last, -5.0));
    assert_eq!(t.hold(B, p(450.0)).0, Hold::Place);
    assert_eq!(t.hold(B, p(50.0)).0, Hold::Place);
    assert_eq!(t.hold(B, Point::new(500.0, k::HEIGHT - 2.0)).0, Hold::Line);
    // the whole film: nothing to drag
    let whole = Trim::new((0.0, 1000.0), 1000.0, 0.0, |t| t);
    assert_eq!(whole.hold(B, p(0.0)).0, Hold::Place);
}

/// A part a hair wide still gives both ends, each on its own side.
#[test]
fn ac_cv_10_a_tiny_part_keeps_both_ends() {
    let t = Trim::new((0.0, 7200.0), 7200.0, 0.0, |t| t).part(3600.0, 3600.5);
    assert_eq!(t.hold(B, p(496.0)).0, Hold::First);
    assert_eq!(t.hold(B, p(506.0)).0, Hold::Last);
}

#[test]
fn ac_cv_10_places_are_inside_the_pictures() {
    let t = trim();
    assert_eq!(t.touch(B, Hold::Last, p(700.0).x), Touch::End(true, 170.0));
    assert_eq!(t.touch(B, Hold::First, -50.0), Touch::End(false, 100.0));
    assert_eq!(t.touch(B, Hold::Place, 5000.0), Touch::At(200.0));
    assert_eq!(t.touch(B, Hold::Line, p(500.0).x), Touch::Far(500.0));
}
