// SPDX-License-Identifier: GPL-3.0-or-later
//! `Appear<T>`: a thing that enters and leaves (a dialog, a menu, a toast, a floating player, a
//! card): it comes in by its `Enter` pose and `Pace` and, when hidden, **stays drawn as a copy**
//! of the last `T` while it fades out (the leaving copy the app used to keep by hand).
use std::time::Instant;

use iced::{Element, Point};

use super::super::context_menu::inert;
use super::super::fade;
use super::super::motion::{Enter, Moving, Pace, Shown};
use super::shift_of;

/// One state field: `appear.show(value, now)` / `appear.hide(now)`, then in the view
/// `appear.view(now, origin, |value| element)` (`None` when nothing is drawn).
#[derive(Debug, Clone)]
pub struct Appear<T> {
    shown: Shown,
    enter: Enter,
    value: Option<T>,
}

impl<T> Appear<T> {
    /// Hidden, nothing moving.
    pub fn new(pace: Pace, enter: Enter, now: Instant) -> Appear<T> {
        Appear {
            shown: Shown::at_rest(pace, false, now),
            enter,
            value: None,
        }
    }

    /// Shows `value` (a new one while one is leaving replaces it and comes back from where it is).
    pub fn show(&mut self, value: T, now: Instant) {
        self.value = Some(value);
        match fade::cpu() {
            true => self.shown = Shown::at_rest(self.shown.pace(), true, now),
            false => self.shown.open(now),
        }
    }

    /// Replaces the value of what is shown, without restarting its entrance (a counter that
    /// ticks while its line is up).
    pub fn refresh(&mut self, value: T) {
        if self.on() {
            self.value = Some(value);
        }
    }

    /// Hides it: the last value fades out as a copy.
    pub fn hide(&mut self, now: Instant) {
        match fade::cpu() {
            true => {
                self.shown = Shown::at_rest(self.shown.pace(), false, now);
                self.value = None;
            }
            false => self.shown.close(now),
        }
    }

    /// Asked to be shown (opening or open).
    pub fn on(&self) -> bool {
        self.shown.is_open()
    }

    /// Drawn at all at `now`: shown, or still leaving.
    pub fn visible(&self, now: Instant) -> bool {
        self.value.is_some() && (self.on() || self.shown.alpha(now) > 0.0)
    }

    /// Its opacity at `now` (0..1).
    pub fn alpha(&self, now: Instant) -> f32 {
        self.shown.alpha(now)
    }

    /// The value shown or leaving.
    pub fn value(&self) -> Option<&T> {
        self.value.as_ref()
    }

    /// The value shown or leaving, to change a part of it in place.
    pub fn value_mut(&mut self) -> Option<&mut T> {
        self.value.as_mut()
    }

    /// Drops the leaving copy once it is gone (call on a frame; optional, it only frees memory).
    pub fn prune(&mut self, now: Instant) {
        if !self.visible(now) {
            self.value = None;
        }
    }

    /// The element at `now`: `build(&value)` as it is when at rest (no wrapper, no cost), else
    /// at its opacity and pose (`origin`: the point it grows from; `None`: its own centre).
    /// A leaving copy is drawn, not live: it is wrapped in `context_menu::inert` (no event, no
    /// hover, no focus) while it fades, so it never takes a press meant for what is under it.
    pub fn view<'a, M: 'a>(
        &self,
        now: Instant,
        origin: Option<Point>,
        build: impl FnOnce(&T) -> Element<'a, M>,
    ) -> Option<Element<'a, M>> {
        let value = self.value.as_ref().filter(|_| self.visible(now))?;
        let alpha = self.shown.alpha(now);
        let pose = self.shown.pose(now, self.enter);
        let element = match (alpha >= 1.0, pose == (1.0, 0.0, 0.0)) {
            (true, true) => build(value),
            _ => fade::fade(alpha, shift_of(pose, origin), || build(value)),
        };
        Some(match self.on() {
            true => element,
            false => inert(element),
        })
    }
}

impl<T> Moving for Appear<T> {
    fn moving(&self, now: Instant) -> bool {
        self.shown.moving(now)
    }
}

#[cfg(test)]
mod tests {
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
}
