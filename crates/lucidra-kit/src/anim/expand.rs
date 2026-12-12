// SPDX-License-Identifier: GPL-3.0-or-later
//! `Expand`: a real animated size (a sidebar's width, a group's height, an error's details, a
//! side panel): the content is laid out in a box of the animated length, clipped, so **the
//! layout around it follows** (neighbours move), not only the drawing.
use std::time::Instant;

use iced::widget::{Space, container};
use iced::{Element, Length};

use super::super::motion::{self, Moving, Spring};
use super::go;

/// One state field: `expand.set(open, now)`; in the view `expand.height(now, full, content)` or
/// `expand.width(now, full, content)` with `full` the open size in px.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Expand {
    open: bool,
    k: Spring,
}

impl Expand {
    pub fn new(open: bool, now: Instant) -> Expand {
        Expand {
            open,
            k: Spring::at_rest(f32::from(u8::from(open)), now),
        }
    }

    /// Opens (a spring, `EXPAND_OPEN`) or closes (shorter, never past closed) from where it is.
    pub fn set(&mut self, open: bool, now: Instant) {
        self.open = open;
        let pace = motion::EXPAND;
        let mv = if open { pace.open } else { pace.close };
        go(&mut self.k, f32::from(u8::from(open)), mv, now);
    }

    pub fn is_open(&self) -> bool {
        self.open
    }

    /// How open at `now`, 0..1 (a little past 1 while the spring settles).
    pub fn at(&self, now: Instant) -> f32 {
        self.k.at(now).max(0.0)
    }

    /// The length at `now` for an open size of `full` px.
    pub fn length(&self, now: Instant, full: f32) -> f32 {
        full * self.at(now)
    }

    fn wrap<'a, M: 'a>(
        &self,
        now: Instant,
        content: Element<'a, M>,
        size: impl Fn(container::Container<'a, M>, f32) -> container::Container<'a, M>,
        full: f32,
    ) -> Element<'a, M> {
        // The same tree whenever the content is drawn (a container around it, clipped only while
        // it moves), so its state survives the start and the end; closed at rest it is dropped.
        let own = content.as_widget().size();
        let boxed = container(content).width(own.width).height(own.height);
        match (self.k.moving(now), self.open) {
            (false, false) => Space::new().width(0).height(0).into(),
            (false, true) => boxed.into(),
            (true, _) => size(boxed.clip(true), self.length(now, full)).into(),
        }
    }

    /// `content` in a box whose height is the animated length (its width is the parent's).
    pub fn height<'a, M: 'a>(
        &self,
        now: Instant,
        full: f32,
        content: Element<'a, M>,
    ) -> Element<'a, M> {
        self.wrap(now, content, |c, l| c.height(Length::Fixed(l)), full)
    }

    /// `content` in a box whose width is the animated length.
    pub fn width<'a, M: 'a>(
        &self,
        now: Instant,
        full: f32,
        content: Element<'a, M>,
    ) -> Element<'a, M> {
        self.wrap(now, content, |c, l| c.width(Length::Fixed(l)), full)
    }
}

impl Moving for Expand {
    fn moving(&self, now: Instant) -> bool {
        self.k.moving(now)
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use iced::widget::{column, container};
    use iced::{Color, Size};

    use super::super::super::testing::{self, Direction, ThemeId};
    use super::super::super::{fade, motion};
    use super::*;

    fn gpu() {
        fade::set_cpu(false);
        motion::set_reduced(false);
    }

    /// The first row (y) where a pure-red marker is drawn.
    fn marker_y(expand: &Expand, now: Instant) -> usize {
        gpu();
        let (w, _, px) = testing::render_rgba(
            || {
                gpu();
                let marker: Element<'_, ()> = container(Space::new())
                    .width(20)
                    .height(6)
                    .style(|_| container::Style {
                        background: Some(Color::from_rgb(1.0, 0.0, 0.0).into()),
                        ..container::Style::default()
                    })
                    .into();
                column![
                    expand.height(now, 40.0, container(Space::new().height(40)).into()),
                    marker
                ]
                .into()
            },
            Size::new(60.0, 100.0),
            1.0,
            ThemeId::Daylight,
            Direction::Ltr,
        );
        let red = |i: usize| px[i * 4] > 240 && px[i * 4 + 1] < 20 && px[i * 4 + 2] < 20;
        (0..px.len() / 4)
            .find(|&i| red(i))
            .map(|i| i / w as usize)
            .expect("the marker is drawn")
    }

    /// AC-ML-1: the layout follows the animated size: what is below an expanding box is pushed
    /// down by its length at that moment (not only drawn over), and back up on close.
    #[test]
    fn ac_ml_1_expand_moves_what_is_around_it() {
        gpu();
        let t0 = Instant::now();
        let ms = |n| t0 + Duration::from_millis(n);
        let mut e = Expand::new(false, t0);
        e.set(true, t0);
        let ys = [0, 60, 120, 300].map(|t| marker_y(&e, ms(t)));
        assert_eq!(ys[0], 0, "closed: the marker is at the top");
        assert!(
            ys[1] > ys[0] && ys[2] > ys[1],
            "pushed down as it opens: {ys:?}"
        );
        assert_eq!(ys[3], 40, "open: below the whole box");
        e.set(false, ms(1000));
        let back = [1060, 1120, 1300].map(|t| marker_y(&e, ms(t)));
        assert!(
            back[0] < 40 && back[1] < back[0] && back[2] == 0,
            "{back:?}"
        );
    }

    /// AC-ML-1: the length overshoots by at most 6 % opening and never goes below 0 closing.
    #[test]
    fn ac_ml_1_expand_overshoots_a_little_and_closes_without_going_under() {
        gpu();
        let t0 = Instant::now();
        let mut e = Expand::new(false, t0);
        e.set(true, t0);
        let top = (0..=300)
            .map(|t| e.length(t0 + Duration::from_millis(t), 100.0))
            .fold(0.0f32, f32::max);
        assert!(top > 100.0 && top <= 106.0, "{top}");
        let t1 = t0 + Duration::from_secs(1);
        e.set(false, t1);
        assert!((0..=240).all(|t| e.length(t1 + Duration::from_millis(t), 100.0) >= 0.0));
        assert!(!e.moving(t1 + motion::EXPAND_CLOSE) && !e.is_open());
    }

    /// AC-ML-1 (review 3): the content's focus and scroll offset survive the end of the opening
    /// and the start of the closing (the container stays in the tree while the content is shown).
    #[test]
    fn ac_ml_1_expand_keeps_the_content_state_across_the_motion() {
        gpu();
        let t0 = Instant::now();
        let ms = |n| t0 + Duration::from_millis(n);
        let mut e = Expand::new(false, t0);
        e.set(true, t0);
        let view = |now| e.height(now, 160.0, super::super::stateful());
        assert!(e.moving(ms(100)) && !e.moving(ms(600)));
        assert_eq!(
            super::super::state_kept(&view, ms(150), ms(600)),
            (true, 50.0)
        );
        e.set(false, ms(1000));
        let view = |now| e.height(now, 160.0, super::super::stateful());
        // (the first frame of the closing: the open one before it is the same tree)
        assert_eq!(
            super::super::state_kept(&view, ms(990), ms(1040)),
            (true, 50.0)
        );
    }

    /// AC-ML-8: reduced motion and the CPU renderer: at once.
    #[test]
    fn ac_ml_8_expand_is_instant_when_reduced_or_on_the_cpu() {
        let t0 = Instant::now();
        gpu();
        motion::set_reduced(true);
        let mut e = Expand::new(false, t0);
        e.set(true, t0);
        assert_eq!((e.length(t0, 50.0), e.moving(t0)), (50.0, false));
        motion::set_reduced(false);
        fade::set_cpu(true);
        let mut e = Expand::new(false, t0);
        e.set(true, t0);
        assert_eq!((e.length(t0, 50.0), e.moving(t0)), (50.0, false));
        gpu();
    }
}
