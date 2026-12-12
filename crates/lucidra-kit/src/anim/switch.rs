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
/// `switch.view(now, |key| element)`. At rest it is just `build(&key)` in a `Fill` stack.
#[derive(Debug, Clone)]
pub struct Switch<K> {
    cur: K,
    /// The place of the current content in the view's stack (see `SLOTS`).
    cur_slot: usize,
    /// +1: the new content comes from the end edge (forward), -1: from the start edge (back).
    sign: f32,
    shift: f32,
    pace: Pace,
    /// 0 = nothing of the current content yet, 1 = all of it, springing.
    k: Spring,
    /// The contents on their way out, each from the pose it had when it was left (a switch in
    /// the middle of another continues from what is shown, nothing jumps or vanishes).
    leaving: Vec<Leaving<K>>,
}

#[derive(Debug, Clone)]
struct Leaving<K> {
    key: K,
    /// The place it keeps in the stack while it leaves, so its widget state (a scroll offset)
    /// stays with it and it slides out exactly as it was.
    slot: usize,
    /// The opacity and the x offset (logical: positive toward the end edge) when it was left...
    alpha: f32,
    dx: f32,
    /// ...and the x offset it goes to.
    to_dx: f32,
    /// 0 = as left, 1 = gone, springing.
    k: Spring,
}

/// The places of the view's stack: the current content and up to two that are leaving. A new
/// content takes a free place, so a leaving one keeps its own.
const SLOTS: usize = 3;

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
            cur_slot: 0,
            sign: 1.0,
            shift,
            pace,
            k: Spring::at_rest(1.0, now),
            leaving: Vec::new(),
        }
    }

    /// Goes to `key` (`forward`: from the end edge); `false` when it is the current one. A switch
    /// during one in flight starts from what is shown now: the half-arrived content leaves from
    /// its pose, the one already leaving carries on.
    pub fn go(&mut self, key: K, forward: bool, now: Instant) -> bool {
        if key == self.cur {
            return false;
        }
        self.prune(now);
        let (alpha, dx) = self.current(now);
        let sign = if forward { 1.0 } else { -1.0 };
        let prev = std::mem::replace(&mut self.cur, key);
        if !fade::cpu() {
            let mut k = Spring::at_rest(0.0, now);
            go(&mut k, 1.0, self.pace.open, now);
            let slot = self.cur_slot;
            // (a free place; with all taken, the oldest leaving one gives its place up)
            if self.leaving.len() + 1 >= SLOTS {
                self.leaving.remove(0);
            }
            self.cur_slot = (0..SLOTS)
                .find(|&i| i != slot && self.leaving.iter().all(|l| l.slot != i))
                .unwrap_or(0);
            self.leaving.push(Leaving {
                key: prev,
                slot,
                alpha,
                dx,
                to_dx: -sign * self.shift,
                k,
            });
        }
        self.sign = sign;
        self.k = Spring::at_rest(0.0, now);
        go(&mut self.k, 1.0, self.pace.open, now);
        true
    }

    pub fn key(&self) -> &K {
        &self.cur
    }

    /// Drops the contents that have left (call on a frame; optional, it only frees memory).
    pub fn prune(&mut self, now: Instant) {
        self.leaving.retain(|l| l.k.moving(now));
    }

    /// The element at `now`: the current content in a `Fill` stack above the leaving ones (an
    /// empty `Space` at rest). **The shape of the tree never changes**, so what the current
    /// content holds (focus, a scroll offset, a text being typed) survives the start and the
    /// end of a switch. The stack fills its parent: give it a size by wrapping it. The slide is
    /// clipped to the stack's own bounds (a switch inside a pane does not bleed over the rest).
    pub fn view<'a, M: 'a>(
        &self,
        now: Instant,
        build: impl Fn(&K) -> Element<'a, M>,
    ) -> Element<'a, M> {
        let mirror = match super::super::dir::rtl() {
            true => -1.0,
            false => 1.0,
        };
        let mut slots: Vec<Element<'a, M>> = (0..SLOTS).map(|_| Space::new().into()).collect();
        for l in self.leaving.iter().filter(|l| l.k.moving(now)) {
            let (alpha, dx) = self.leave(l, now);
            let shift = Shift::by(Vector::new(dx * mirror, 0.0)).clipped();
            slots[l.slot] = inert(fade::fade(alpha, shift, || build(&l.key)));
        }
        slots[self.cur_slot] = match self.k.moving(now) {
            false => build(&self.cur),
            true => {
                let (a, dx) = self.current(now);
                let shift = Shift::by(Vector::new(dx * mirror, 0.0)).clipped();
                fade::fade(a, shift, || build(&self.cur))
            }
        };
        stack(slots).width(Fill).height(Fill).into()
    }

    /// (the current content's opacity, its x offset) at `now`, the offset logical (positive
    /// toward the end edge: forward comes from there).
    fn current(&self, now: Instant) -> (f32, f32) {
        let k = self.k.at(now);
        (k.clamp(0.0, 1.0), self.sign * (1.0 - k) * self.shift)
    }

    /// (opacity, x offset) of a leaving content at `now`.
    fn leave(&self, l: &Leaving<K>, now: Instant) -> (f32, f32) {
        let k = l.k.at(now);
        (
            l.alpha * (1.0 - k.clamp(0.0, 1.0)),
            motion::lerp(l.dx, l.to_dx, k),
        )
    }

    /// The x offset of the content coming in at `now` on screen (positive: to the right): forward
    /// starts toward the end edge, back toward the start edge; 0 at rest.
    pub fn offset(&self, now: Instant) -> f32 {
        let mirror = if super::super::dir::rtl() { -1.0 } else { 1.0 };
        self.current(now).1 * mirror
    }

    /// (the new content's opacity, its x offset, the offset of the latest content that left) at
    /// `now`, in the screen's direction: forward comes from the end edge (the right in LTR, the
    /// left in RTL).
    #[cfg(test)]
    pub(crate) fn pose(&self, now: Instant) -> (f32, f32, f32) {
        let mirror = match super::super::dir::rtl() {
            true => -1.0,
            false => 1.0,
        };
        let (a, dx) = self.current(now);
        let old = self.leaving.last().map_or(0.0, |l| self.leave(l, now).1);
        (a, dx * mirror, old * mirror)
    }
}

impl<K> Moving for Switch<K> {
    fn moving(&self, now: Instant) -> bool {
        self.k.moving(now) || self.leaving.iter().any(|l| l.k.moving(now))
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::super::super::{dir, fade};
    use super::*;
    use iced::Fill;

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
            super::super::state_kept(view, ms(100), ms(400)),
            (true, 50.0)
        );
        // and the other way: from rest into a motion
        let mut s = Switch::page(1, t0);
        s.go(2, true, ms(500));
        let view = |now| s.view(now, |_| super::super::stateful());
        assert_eq!(
            super::super::state_kept(view, ms(490), ms(600)),
            (true, 50.0)
        );
    }

    /// A full-size screen of one colour.
    fn screen(c: iced::Color) -> Element<'static, ()> {
        iced::widget::container(Space::new())
            .width(Fill)
            .height(Fill)
            .style(move |_| iced::widget::container::Style {
                background: Some(c.into()),
                ..Default::default()
            })
            .into()
    }

    fn colour_of(key: &u8) -> iced::Color {
        match key {
            1 => iced::Color::from_rgb(1.0, 0.0, 0.0),
            2 => iced::Color::from_rgb(0.0, 1.0, 0.0),
            _ => iced::Color::from_rgb(0.0, 0.0, 1.0),
        }
    }

    fn frame(s: &Switch<u8>, now: Instant) -> Vec<u8> {
        gpu();
        let (_, _, px) = super::super::super::testing::render_rgba(
            || {
                gpu();
                s.view(now, |k| screen(colour_of(k)))
            },
            iced::Size::new(80.0, 30.0),
            1.0,
            super::super::super::testing::ThemeId::Daylight,
            super::super::super::testing::Direction::Ltr,
        );
        px
    }

    /// AC-ML-3: the page that leaves slides out exactly as it was: a scrolled page keeps its
    /// scroll offset (its widget state stays in its own place of the stack) while it leaves.
    #[test]
    fn ac_ml_3_a_leaving_page_keeps_its_scroll_offset() {
        use iced::advanced::widget::{Id, operation::scrollable};
        use iced_runtime::user_interface::{Cache, UserInterface};
        gpu();
        let t0 = Instant::now();
        // page 1: 60 px of red, then blue; page 2: nothing (so only page 1 can be seen)
        let page = |k: &u8| -> Element<'static, ()> {
            match k {
                1 => super::super::super::scroll::scroll(iced::widget::column![
                    iced::widget::container(Space::new())
                        .width(Fill)
                        .height(60)
                        .style(|_| iced::widget::container::Style {
                            background: Some(iced::Color::from_rgb(1.0, 0.0, 0.0).into()),
                            ..Default::default()
                        }),
                    iced::widget::container(Space::new())
                        .width(Fill)
                        .height(600)
                        .style(|_| iced::widget::container::Style {
                            background: Some(iced::Color::from_rgb(0.0, 0.0, 1.0).into()),
                            ..Default::default()
                        }),
                ])
                .id("page")
                .height(Fill)
                .into(),
                _ => Space::new().into(),
            }
        };
        let size = iced::Size::new(80.0, 40.0);
        let mut r = super::super::super::testing::shot::renderer();
        let mut s = Switch::page(1u8, t0);
        let mut ui = UserInterface::build(s.view(t0, page), size, Cache::default(), &mut r);
        ui.operate(
            &r,
            &mut scrollable::scroll_to::<()>(
                Id::new("page"),
                scrollable::AbsoluteOffset {
                    x: None,
                    y: Some(60.0),
                },
            ),
        );
        let cache = ui.into_cache();
        gpu();
        s.go(2, true, t0);
        let mid = t0 + Duration::from_millis(40);
        let ui = UserInterface::build(s.view(mid, page), size, cache, &mut r);
        let mut ui = ui;
        let style = iced::advanced::renderer::Style {
            text_color: iced::Color::WHITE,
        };
        ui.draw(
            &mut r,
            &iced::Theme::Dark,
            &style,
            iced::mouse::Cursor::Unavailable,
        );
        let (w, h) = (80u32, 40u32);
        let mut pixmap = tiny_skia::Pixmap::new(w, h).unwrap();
        let mut mask = tiny_skia::Mask::new(w, h).unwrap();
        super::super::super::testing::shot::cpu(&mut r).draw(
            &mut pixmap.as_mut(),
            &mut mask,
            &iced::advanced::graphics::Viewport::with_physical_size(iced::Size::new(w, h), 1.0),
            &[iced::Rectangle::with_size(size)],
            iced::Color::BLACK,
        );
        let px = pixmap.data();
        let at = |x: usize, y: usize| &px[(y * 80 + x) * 4..][..4];
        // (BGRA) at the top of the leaving page: scrolled by 60 px it is blue, not red
        let p = at(40, 2);
        assert!(p[0] > p[2], "blue over red at the top: {p:?}");
    }

    /// AC-ML-1 (review 6): a switch inside a pane slides **inside** it: the leaving screen,
    /// shifted toward the start edge, does not bleed over the neighbour (the sidebar) next to it.
    #[test]
    fn ac_ml_1_switch_slide_is_clipped_to_its_pane() {
        gpu();
        let t0 = Instant::now();
        let mut s = Switch::page(1u8, t0);
        s.go(2, true, t0);
        let now = t0 + Duration::from_millis(100);
        let (a, _, old_dx) = s.pose(now);
        assert!(a > 0.2 && old_dx < -3.0, "mid-slide: {a} {old_dx}");
        let (w, _, px) = super::super::super::testing::render_rgba(
            || {
                gpu();
                iced::widget::row![
                    iced::widget::container(Space::new())
                        .width(20)
                        .height(Fill)
                        .style(|_| iced::widget::container::Style {
                            background: Some(iced::Color::from_rgb(0.0, 0.0, 1.0).into()),
                            ..Default::default()
                        }),
                    s.view(now, |k| screen(colour_of(k)))
                ]
                .into()
            },
            iced::Size::new(100.0, 30.0),
            1.0,
            super::super::super::testing::ThemeId::Daylight,
            super::super::super::testing::Direction::Ltr,
        );
        let blue = |x: usize, y: usize| px[(y * w as usize + x) * 4..][..3] == [0, 0, 255];
        assert!(
            (0..30).all(|y| (0..20).all(|x| blue(x, y))),
            "the neighbour is untouched"
        );
        assert!(!blue(40, 10), "the screens are drawn in the pane");
    }

    /// AC-ML-1 (review 8): a second switch within the first one's 280 ms starts from what is
    /// shown: the picture at that instant is the same before and after the second `go` (the
    /// half-arrived screen leaves from its pose and the first one keeps leaving; before, the
    /// half-arrived one jumped to full and the leaving one vanished).
    #[test]
    fn ac_ml_1_switching_again_midway_does_not_jump() {
        gpu();
        let t0 = Instant::now();
        let ms = |n| t0 + Duration::from_millis(n);
        let mut s = Switch::page(1u8, t0);
        s.go(2, true, t0);
        for at in [60, 120, 200] {
            let before = frame(&s, ms(at));
            let mut again = s.clone();
            gpu();
            assert!(again.go(3, true, ms(at)));
            assert!(frame(&again, ms(at)) == before, "at {at} ms: a jump");
            gpu();
            assert!(again.moving(ms(at + 150)), "it carries on");
            // both earlier screens are still on their way out a little later
            assert_eq!(again.leaving.len(), 2);
            assert!(again.leaving.iter().all(|l| l.k.moving(ms(at + 20))));
        }
        // everything is gone once the last one has arrived
        let mut s2 = s.clone();
        gpu();
        s2.go(3, true, ms(100));
        assert!(!s2.moving(ms(100) + motion::PAGE_OPEN));
        s2.prune(ms(100) + motion::PAGE_OPEN);
        assert!(s2.leaving.is_empty());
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
