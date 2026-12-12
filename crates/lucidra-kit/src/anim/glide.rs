// SPDX-License-Identifier: GPL-3.0-or-later
//! `Glide<N>`: N numbers that glide to new values (a toggle knob's x, a segmented thumb's x and
//! width, an indicator's y, a slider handle, a scroll offset): each is a spring that keeps its
//! position and velocity when retargeted. `Morph` is four of them, a rect turning into another.
use std::time::Instant;

use iced::{Element, Length, Padding, Rectangle, widget::container};

use super::super::motion::{self, Move, Moving, Spring};
use super::go;

/// One state field: `glide.set([x, w], now)`, then `glide.get(0, now)` in the view.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Glide<const N: usize> {
    springs: [Spring; N],
    mv: Move,
}

impl<const N: usize> Glide<N> {
    /// At rest on `values`; `mv` is how it moves (`GLIDE`: [`Glide::new`]).
    pub fn with(values: [f32; N], mv: Move, now: Instant) -> Glide<N> {
        Glide {
            springs: values.map(|v| Spring::at_rest(v, now)),
            mv,
        }
    }

    /// At rest on `values`, gliding by `GLIDE` (260 ms spring).
    pub fn new(values: [f32; N], now: Instant) -> Glide<N> {
        Glide::with(values, Move::spring(motion::GLIDE), now)
    }

    /// Glides to `values` from where each is and how fast it goes.
    pub fn set(&mut self, values: [f32; N], now: Instant) {
        for (s, v) in self.springs.iter_mut().zip(values) {
            go(s, v, self.mv, now);
        }
    }

    /// Value `i` at `now` (a spring may be past its target a moment).
    pub fn get(&self, i: usize, now: Instant) -> f32 {
        self.springs[i].at(now)
    }

    /// Every value at `now`.
    pub fn all(&self, now: Instant) -> [f32; N] {
        self.springs.map(|s| s.at(now))
    }

    /// Where each is going.
    pub fn target(&self) -> [f32; N] {
        self.springs.map(|s| s.target())
    }
}

impl<const N: usize> Moving for Glide<N> {
    fn moving(&self, now: Instant) -> bool {
        self.springs.iter().any(|s| s.moving(now))
    }
}

/// A segmented control's thumb: it glides from the old choice to the new (`GLIDE`), as the
/// progress `segmented` takes (`from`, `chosen`, `progress`). Choices are indices into the
/// control's options.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Thumb {
    from: usize,
    to: usize,
    k: Glide<1>,
}

impl Thumb {
    pub fn new(choice: usize, now: Instant) -> Thumb {
        Thumb {
            from: choice,
            to: choice,
            k: Glide::new([1.0], now),
        }
    }

    /// Glides to `choice` (`false` when it is the one it is on).
    // ponytail: a choice made mid-glide starts from the old choice, not from where the thumb
    // is; carry the thumb's position when a control is flipped faster than 260 ms matters.
    pub fn choose(&mut self, choice: usize, now: Instant) -> bool {
        if choice == self.to {
            return false;
        }
        self.from = self.to;
        self.to = choice;
        self.k = Glide::new([0.0], now);
        self.k.set([1.0], now);
        true
    }

    /// The choice the thumb leaves and the one it goes to.
    pub fn from(&self) -> usize {
        self.from
    }
    pub fn to(&self) -> usize {
        self.to
    }

    /// 0 at the old choice, 1 at the new one (a little past while the spring settles).
    pub fn progress(&self, now: Instant) -> f32 {
        self.k.get(0, now)
    }
}

impl Moving for Thumb {
    fn moving(&self, now: Instant) -> bool {
        self.k.moving(now)
    }
}

/// A rect that turns into another (grid tile -> viewer, mini player -> stage): `[x, y, w, h]`
/// glide by `HERO`. In the view, `morph.view(now, content)` places the content in the animated
/// rect (window coordinates) inside a parent that fills the window.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Morph(Glide<4>);

impl Morph {
    pub fn new(rect: Rectangle, now: Instant) -> Morph {
        Morph(Glide::with(
            Self::of(rect),
            Move::spring(motion::HERO_OPEN),
            now,
        ))
    }

    fn of(r: Rectangle) -> [f32; 4] {
        [r.x, r.y, r.width, r.height]
    }

    /// Turns into `rect`: coming in (bigger) springs, going back is the shorter exit.
    pub fn to(&mut self, rect: Rectangle, now: Instant) {
        let t = self.0.target();
        let grows = rect.width * rect.height >= t[2] * t[3];
        self.0.mv = match grows {
            true => Move::spring(motion::HERO_OPEN),
            false => Move::exit(motion::HERO_CLOSE),
        };
        self.0.set(Self::of(rect), now);
    }

    /// The rect at `now` (width and height never negative).
    pub fn rect(&self, now: Instant) -> Rectangle {
        let [x, y, w, h] = self.0.all(now);
        Rectangle {
            x,
            y,
            width: w.max(0.0),
            height: h.max(0.0),
        }
    }

    /// `content` in the rect at `now`, laid out for real (its size is the rect's).
    pub fn view<'a, M: 'a>(&self, now: Instant, content: Element<'a, M>) -> Element<'a, M> {
        let r = self.rect(now);
        container(
            container(content)
                .width(Length::Fixed(r.width))
                .height(Length::Fixed(r.height)),
        )
        // (a spring may pass a negative x or y for a moment: no negative padding)
        .padding(Padding {
            top: r.y.max(0.0),
            left: r.x.max(0.0),
            ..Padding::ZERO
        })
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
    }
}

impl Moving for Morph {
    fn moving(&self, now: Instant) -> bool {
        self.0.moving(now)
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use iced::widget::Space;
    use iced::{Color, Size};

    use super::super::super::testing::{self, Direction, ThemeId};
    use super::super::super::{fade, motion};
    use super::*;

    fn gpu() {
        fade::set_cpu(false);
        motion::set_reduced(false);
    }

    /// AC-ML-4 (GLIDE): a segmented thumb goes from the old choice to the new by a progress that
    /// is partway on the way, is 1 once settled, and stops asking for frames.
    #[test]
    fn ac_ml_4_a_thumb_glides_from_the_old_choice_to_the_new() {
        gpu();
        let t0 = Instant::now();
        let mut t = Thumb::new(0, t0);
        assert!(!t.moving(t0) && t.progress(t0) == 1.0);
        assert!(!t.choose(0, t0), "the same choice is nothing");
        assert!(t.choose(1, t0));
        assert_eq!((t.from(), t.to()), (0, 1));
        assert!(t.progress(t0) < 0.05);
        let mid = t.progress(t0 + Duration::from_millis(70));
        assert!(mid > 0.1 && mid < 0.95, "{mid}");
        assert!(t.moving(t0 + Duration::from_millis(70)));
        let end = t0 + Duration::from_secs(2);
        assert!((t.progress(end) - 1.0).abs() < 0.01 && !t.moving(end));
        // the CPU renderer has no frame to spare: there it is at the end at once
        fade::set_cpu(true);
        let mut t = Thumb::new(0, t0);
        t.choose(1, t0);
        assert_eq!((t.progress(t0), t.moving(t0)), (1.0, false));
        gpu();
    }

    /// AC-ML-1: a glide overshoots its target a little and settles on it; a retarget keeps each
    /// value's position and speed.
    #[test]
    fn ac_ml_1_glide_springs_and_keeps_velocity_when_retargeted() {
        gpu();
        let t0 = Instant::now();
        let ms = |n| t0 + Duration::from_millis(n);
        let mut g = Glide::new([0.0, 10.0], t0);
        g.set([100.0, 10.0], t0);
        let peak = (0..=260).map(|t| g.get(0, ms(t))).fold(0.0f32, f32::max);
        assert!(peak > 100.0 && peak <= 106.0, "{peak}");
        assert_eq!(g.all(ms(260)), [100.0, 10.0]);
        assert!(g.moving(ms(100)) && !g.moving(ms(260)));
        let (before, speed) = (g.get(0, ms(80)), g.springs[0].velocity(ms(80)));
        g.set([0.0, 10.0], ms(80));
        assert!((g.get(0, ms(80)) - before).abs() < 1e-3, "no jump");
        assert!(
            (g.springs[0].velocity(ms(80)) - speed).abs() < 0.05,
            "same speed"
        );
        assert_eq!(g.target(), [0.0, 10.0]);
    }

    /// AC-ML-1: a morph's rect goes from one rect to the other (never a negative size) and the
    /// content is laid out in it for real: its pixels are where the rect is.
    #[test]
    fn ac_ml_1_morph_turns_a_rect_into_another_and_lays_out_in_it() {
        gpu();
        let t0 = Instant::now();
        let a = Rectangle {
            x: 10.0,
            y: 10.0,
            width: 20.0,
            height: 10.0,
        };
        let b = Rectangle {
            x: 10.0,
            y: 10.0,
            width: 80.0,
            height: 60.0,
        };
        let mut m = Morph::new(a, t0);
        assert_eq!(m.rect(t0), a);
        m.to(b, t0);
        assert!(m.moving(t0 + Duration::from_millis(100)));
        for t in 0..=340 {
            let r = m.rect(t0 + Duration::from_millis(t));
            assert!(r.width >= 0.0 && r.height >= 0.0);
        }
        assert_eq!(m.rect(t0 + motion::HERO_OPEN), b);
        // the content's pixels at the middle: its red box is as wide as the rect then
        let mid = t0 + Duration::from_millis(90);
        let r = m.rect(mid);
        let (w, h, px) = testing::render_rgba(
            || {
                gpu();
                m.view::<()>(
                    mid,
                    container(Space::new())
                        .style(|_| container::Style {
                            background: Some(Color::from_rgb(1.0, 0.0, 0.0).into()),
                            ..container::Style::default()
                        })
                        .width(Length::Fill)
                        .height(Length::Fill)
                        .into(),
                )
            },
            Size::new(120.0, 90.0),
            1.0,
            ThemeId::Daylight,
            Direction::Ltr,
        );
        let red = |x: u32, y: u32| {
            let i = ((y * w + x) * 4) as usize;
            px[i] > 240 && px[i + 1] < 20 && px[i + 2] < 20
        };
        let xs: Vec<u32> = (0..w).filter(|&x| (0..h).any(|y| red(x, y))).collect();
        let (lo, hi) = (
            *xs.first().unwrap() as f32,
            *xs.last().unwrap() as f32 + 1.0,
        );
        assert!(
            (lo - r.x).abs() <= 1.0 && (hi - lo - r.width).abs() <= 1.5,
            "{lo} {hi} {r:?}"
        );
        assert!(r.width > a.width && r.width < b.width * 1.06);
    }

    /// AC-ML-1 (review, low): a morph whose spring passes a negative x or y for a moment does not
    /// get a negative padding (the box would shrink and move): its width at that moment is the
    /// rect's, from the left edge.
    #[test]
    fn ac_ml_1_morph_never_pads_negatively() {
        gpu();
        let t0 = Instant::now();
        let at = |x: f32| Rectangle {
            x,
            y: 0.0,
            width: 40.0,
            height: 20.0,
        };
        let mut m = Morph::new(at(100.0), t0);
        m.to(at(0.0), t0);
        let now = (0..=340)
            .map(|t| t0 + Duration::from_millis(t))
            .find(|&n| m.rect(n).x < -2.0)
            .expect("the spring passes below zero");
        let (w, h, px) = testing::render_rgba(
            || {
                gpu();
                m.view::<()>(
                    now,
                    container(Space::new())
                        .style(|_| container::Style {
                            background: Some(Color::from_rgb(1.0, 0.0, 0.0).into()),
                            ..container::Style::default()
                        })
                        .width(Length::Fill)
                        .height(Length::Fill)
                        .into(),
                )
            },
            Size::new(120.0, 30.0),
            1.0,
            ThemeId::Daylight,
            Direction::Ltr,
        );
        let red = |x: u32| {
            let i = ((10 * w + x) * 4) as usize;
            h > 10 && px[i] > 240 && px[i + 1] < 20 && px[i + 2] < 20
        };
        let hi = (0..w).rfind(|&x| red(x)).unwrap();
        assert_eq!(hi, 39, "from x = 0, 40 px wide");
    }

    /// AC-ML-8: reduced motion and the CPU renderer: at once.
    #[test]
    fn ac_ml_8_glide_is_instant_when_reduced_or_on_the_cpu() {
        let t0 = Instant::now();
        gpu();
        motion::set_reduced(true);
        let mut g = Glide::new([0.0], t0);
        g.set([9.0], t0);
        assert_eq!((g.get(0, t0), g.moving(t0)), (9.0, false));
        motion::set_reduced(false);
        fade::set_cpu(true);
        let mut g = Glide::new([0.0], t0);
        g.set([9.0], t0);
        assert_eq!((g.get(0, t0), g.moving(t0)), (9.0, false));
        gpu();
    }
}
