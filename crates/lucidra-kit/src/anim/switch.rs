// SPDX-License-Identifier: GPL-3.0-or-later
//! `Switch<K>`: the content for key `K` slides and fades out while the content for the next key
//! slides and fades in (screens, search results, tabs, pages, next / previous photo): direction
//! from navigation, mirrored in RTL, the old content kept (by key) until it has left.
use std::time::Instant;

use iced::widget::{Space, stack};
use iced::{Element, Fill, Vector};

use super::super::context_menu::inert;
use super::super::fade::{self, Shift};
use super::super::motion::{self, Moving, Pace, Spring};
use super::go;

/// One state field: `switch.go(key, forward, now)`; in the view
/// `switch.view(now, |key| element)`. At rest it is just `build(&key)`.
#[derive(Debug, Clone)]
pub struct Switch<K> {
    cur: K,
    prev: Option<K>,
    /// +1: the new content comes from the end edge (forward), -1: from the start edge (back).
    sign: f32,
    shift: f32,
    pace: Pace,
    /// 0 = the old content, 1 = the new, springing.
    k: Spring,
}

impl<K: Clone + PartialEq> Switch<K> {
    /// A screen switch: `PAGE` (280 ms spring, 24 px).
    pub fn page(key: K, now: Instant) -> Switch<K> {
        Switch::with(key, motion::PAGE, motion::PAGE_SHIFT, now)
    }

    /// Next / previous: `SLIDE` (260 ms spring, 40 px).
    pub fn slide(key: K, now: Instant) -> Switch<K> {
        Switch::with(key, motion::SLIDE_PACE, motion::SLIDE_SHIFT, now)
    }

    pub fn with(key: K, pace: Pace, shift: f32, now: Instant) -> Switch<K> {
        Switch {
            cur: key,
            prev: None,
            sign: 1.0,
            shift,
            pace,
            k: Spring::at_rest(1.0, now),
        }
    }

    /// Goes to `key` (`forward`: from the end edge); `false` when it is the current one. A switch
    /// during one in flight starts from the content shown now.
    pub fn go(&mut self, key: K, forward: bool, now: Instant) -> bool {
        if key == self.cur {
            return false;
        }
        self.prev = Some(std::mem::replace(&mut self.cur, key));
        self.sign = if forward { 1.0 } else { -1.0 };
        self.k = Spring::at_rest(0.0, now);
        go(&mut self.k, 1.0, self.pace.open, now);
        true
    }

    pub fn key(&self) -> &K {
        &self.cur
    }

    /// The element at `now`: the current content in a `Fill` stack above the leaving one (an
    /// empty `Space` at rest). **The shape of the tree never changes**, so what the current
    /// content holds (focus, a scroll offset, a text being typed) survives the start and the
    /// end of a switch. The stack fills its parent: give it a size by wrapping it.
    pub fn view<'a, M: 'a>(
        &self,
        now: Instant,
        build: impl Fn(&K) -> Element<'a, M>,
    ) -> Element<'a, M> {
        let moving = self.k.moving(now);
        let Some(prev) = self.prev.as_ref().filter(|_| moving) else {
            return stack![Space::new(), build(&self.cur)]
                .width(Fill)
                .height(Fill)
                .into();
        };
        let (a, new_dx, old_dx) = self.pose(now);
        let new = fade::fade(a, Shift::by(Vector::new(new_dx, 0.0)), || build(&self.cur));
        let old = fade::fade(1.0 - a, Shift::by(Vector::new(old_dx, 0.0)), || build(prev));
        // ponytail: iced does not clip the layers a transformed child makes, so a slide shows
        // outside its pane by up to `shift` px (invisible at the window's edge, where screens
        // switch); clip with a layer hook when a switch sits inside a smaller pane.
        stack![inert(old), new].width(Fill).height(Fill).into()
    }

    /// (the new content's opacity, its x offset, the old content's x offset) at `now`: forward
    /// comes from the end edge (the right in LTR, the left in RTL).
    pub(crate) fn pose(&self, now: Instant) -> (f32, f32, f32) {
        let k = self.k.at(now);
        let a = k.clamp(0.0, 1.0);
        let dir = self.sign * if super::super::dir::rtl() { -1.0 } else { 1.0 };
        (a, dir * (1.0 - k) * self.shift, -dir * a * self.shift)
    }
}

impl<K> Moving for Switch<K> {
    fn moving(&self, now: Instant) -> bool {
        self.prev.is_some() && self.k.moving(now)
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::super::super::{dir, fade};
    use super::*;

    fn gpu() {
        fade::set_cpu(false);
        motion::set_reduced(false);
    }

    /// AC-ML-1: forward comes in from the end edge and the old leaves toward the start edge;
    /// back is the opposite; RTL mirrors both; at the end nothing is left of the old one.
    #[test]
    fn ac_ml_1_switch_slides_by_direction_and_mirrors_in_rtl() {
        gpu();
        let t0 = Instant::now();
        let mut s = Switch::page("a", t0);
        assert!(!s.go("a", true, t0), "the same key: nothing");
        assert!(s.go("b", true, t0));
        let (a, new_dx, old_dx) = s.pose(t0);
        assert_eq!((a, new_dx, old_dx), (0.0, motion::PAGE_SHIFT, 0.0));
        {
            let _rtl = dir::scope(true);
            assert_eq!(s.pose(t0).1, -motion::PAGE_SHIFT, "mirrored");
        }
        let mid = t0 + Duration::from_millis(80);
        let (a, new_dx, old_dx) = s.pose(mid);
        assert!(a > 0.0 && a < 1.0 && new_dx > 0.0 && old_dx < 0.0);
        let end = t0 + motion::PAGE_OPEN;
        assert!(s.moving(mid) && !s.moving(end));
        assert_eq!(s.pose(end), (1.0, 0.0, -motion::PAGE_SHIFT * 1.0));
        // back: from the start edge; the key is the new one
        assert!(s.go("a", false, end));
        assert_eq!(s.key(), &"a");
        assert!(s.pose(end).1 < 0.0);
    }

    /// AC-ML-1 (review 3): the focus and the scroll offset of the current content survive the
    /// start and the end of a switch (the tree keeps its shape).
    #[test]
    fn ac_ml_1_switch_keeps_the_content_state_across_the_motion() {
        gpu();
        let t0 = Instant::now();
        let mut s = Switch::page(1, t0);
        s.go(2, true, t0);
        let ms = |n| t0 + Duration::from_millis(n);
        let view = |now| s.view(now, |_| super::super::stateful());
        assert!(s.moving(ms(100)) && !s.moving(ms(400)));
        assert_eq!(
            super::super::state_kept(&view, ms(100), ms(400)),
            (true, 50.0)
        );
        // and the other way: from rest into a motion
        let mut s = Switch::page(1, t0);
        s.go(2, true, ms(500));
        let view = |now| s.view(now, |_| super::super::stateful());
        assert_eq!(
            super::super::state_kept(&view, ms(490), ms(600)),
            (true, 50.0)
        );
    }

    /// AC-ML-1: switching mid-way keeps the screen shown now as the one that leaves; reduced
    /// motion and the CPU renderer switch at once.
    #[test]
    fn ac_ml_1_switch_is_instant_when_reduced_or_on_the_cpu() {
        let t0 = Instant::now();
        gpu();
        motion::set_reduced(true);
        let mut s = Switch::slide(1, t0);
        s.go(2, true, t0);
        assert!(!s.moving(t0));
        motion::set_reduced(false);
        fade::set_cpu(true);
        let mut s = Switch::slide(1, t0);
        s.go(2, true, t0);
        assert!(!s.moving(t0));
        gpu();
    }
}
