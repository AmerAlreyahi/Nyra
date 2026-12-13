// SPDX-License-Identifier: GPL-3.0-or-later
use std::time::Duration;

use super::super::super::motion;
use super::*;

fn gpu() {
    fade::set_cpu(false);
    motion::set_reduced(false);
}

/// AC-ML-1: it keeps the last value as a leaving copy while it fades out, then lets go; shown
/// again while leaving it comes back from where it is (no jump); the view is the content
/// itself at rest.
#[test]
fn ac_ml_1_appear_keeps_a_leaving_copy_and_turns_without_a_jump() {
    gpu();
    let t0 = Instant::now();
    let ms = |n| t0 + Duration::from_millis(n);
    let mut a = Appear::new(motion::DIALOG, motion::DIALOG_ENTER, t0);
    assert!(!a.visible(t0) && a.value().is_none());
    a.show("dialog", t0);
    assert!(a.visible(t0) && a.moving(ms(100)) && !a.moving(ms(300)));
    a.hide(ms(400));
    assert!(!a.on() && a.value() == Some(&"dialog"), "the copy stays");
    assert!(a.visible(ms(450)) && a.alpha(ms(450)) < 1.0);
    let mid = a.alpha(ms(450));
    a.show("again", ms(450));
    assert!(
        (a.alpha(ms(450)) - mid).abs() < 1e-5,
        "no jump back to clear"
    );
    assert_eq!(a.value(), Some(&"again"));
    a.hide(ms(1000));
    assert!(!a.visible(ms(1200)), "gone after its exit");
    a.prune(ms(1200));
    assert!(a.value().is_none());
    assert!(!a.moving(ms(1200)));
}

/// AC-ML-1: the entering pose is the token's and the exit is opacity only.
#[test]
fn ac_ml_1_appear_enters_by_its_pose_and_leaves_in_place() {
    gpu();
    let t0 = Instant::now();
    let mut a = Appear::<u8>::new(motion::WIDGET, motion::MENU_ENTER, t0);
    a.show(1, t0);
    assert_eq!(a.shown.pose(t0, motion::MENU_ENTER), (0.92, 0.0, 6.0));
    a.hide(t0 + motion::OPEN);
    let leaving = a.shown.pose(
        t0 + motion::OPEN + Duration::from_millis(30),
        motion::MENU_ENTER,
    );
    assert_eq!(leaving, (1.0, 0.0, 0.0));
}

/// AC-ML-1 (review 2): a press on the leaving copy makes no message (it is drawn, not live);
/// the same press on the shown one does.
#[test]
fn ac_ml_1_appear_leaving_copy_takes_no_press() {
    use iced::widget::button;
    use iced::{Point, Size};

    gpu();
    let t0 = Instant::now();
    let size = Size::new(120.0, 60.0);
    let at = Point::new(30.0, 20.0);
    let view = |a: &Appear<u8>, now| -> Element<'_, u8> {
        a.view(now, None, |_| {
            let b = button("go").width(100).height(40);
            b.on_press(7u8).into() // mouse only: a test fixture
        })
        .expect("drawn")
    };
    let mut a = Appear::new(motion::DIALOG, motion::DIALOG_ENTER, t0);
    a.show(1, t0);
    let live = t0 + Duration::from_secs(1);
    assert_eq!(
        super::super::super::testing::shot::click(view(&a, live), size, at),
        vec![7],
        "the shown one is live"
    );
    a.hide(live);
    let mid = live + Duration::from_millis(40);
    assert!(a.visible(mid));
    assert!(
        super::super::super::testing::shot::click(view(&a, mid), size, at).is_empty(),
        "the leaving copy takes no press"
    );
}

/// AC-ML-8: instant under reduced motion and on the CPU renderer; nothing is kept.
#[test]
fn ac_ml_8_appear_is_instant_when_reduced_or_on_the_cpu() {
    let t0 = Instant::now();
    gpu();
    motion::set_reduced(true);
    let mut a = Appear::new(motion::DIALOG, motion::DIALOG_ENTER, t0);
    a.show(1, t0);
    assert_eq!((a.alpha(t0), a.moving(t0)), (1.0, false));
    a.hide(t0);
    assert!(!a.visible(t0));
    motion::set_reduced(false);
    fade::set_cpu(true);
    let mut a = Appear::new(motion::DIALOG, motion::DIALOG_ENTER, t0);
    a.show(1, t0);
    assert_eq!((a.alpha(t0), a.moving(t0)), (1.0, false));
    a.hide(t0);
    assert!(!a.visible(t0) && a.value().is_none());
    gpu();
}
