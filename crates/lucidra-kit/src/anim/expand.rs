// SPDX-License-Identifier: GPL-3.0-or-later
//! `Expand`: a real animated size (a sidebar's width, a group's height, an error's details, a
//! side panel): the content is laid out in a box of the animated length, clipped, so **the
//! layout around it follows** (neighbours move), not only the drawing.
use std::time::Instant;

use iced::advanced::layout;
use iced::advanced::widget::Tree;
use iced::alignment::Horizontal;
use iced::widget::{Space, container};
use iced::{Element, Length, Size};

use super::super::dir;
use super::super::motion::{self, Moving, Spring};
use super::super::wrap::{Hook, wrap};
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

    /// `content` in a box of `length` along the axis (`horizontal`), clipped, **laid out at its
    /// full size** (`full`, not the animated one: a text does not re-wrap and a `Fill` content
    /// does not re-lay out on every frame) and anchored at the start edge, which is the right one
    /// in RTL, so the side that is cut is the end side.
    fn wrap<'a, M: 'a>(
        &self,
        now: Instant,
        content: Element<'a, M>,
        horizontal: bool,
        full: f32,
    ) -> Element<'a, M> {
        // The same tree whenever the content is drawn (a container around it, clipped only while
        // it moves), so its state survives the start and the end; closed at rest it is dropped.
        let own = content.as_widget().size();
        match (self.k.moving(now), self.open) {
            (false, false) => Space::new().width(0).height(0).into(),
            (false, true) => container(content)
                .width(own.width)
                .height(own.height)
                .into(),
            (true, _) => boxed(content, horizontal, self.length(now, full), full),
        }
    }

    /// `content` in a box whose width goes from `floor` px (closed) to `full` (open): the box
    /// while it moves (the content laid out at `full`, clipped, start-aligned, as `width`), and
    /// the content itself, untouched, at rest: for a thing that is never gone (a sidebar that
    /// collapses to a rail).
    pub fn width_from<'a, M: 'a>(
        &self,
        now: Instant,
        floor: f32,
        full: f32,
        content: Element<'a, M>,
    ) -> Element<'a, M> {
        match self.k.moving(now) {
            false => content,
            true => boxed(content, true, floor + (full - floor) * self.at(now), full),
        }
    }

    /// `content` in a box whose height is the animated length (its width is the parent's).
    pub fn height<'a, M: 'a>(
        &self,
        now: Instant,
        full: f32,
        content: Element<'a, M>,
    ) -> Element<'a, M> {
        self.wrap(now, content, false, full)
    }

    /// `content` in a box whose width is the animated length, anchored at the start edge.
    pub fn width<'a, M: 'a>(
        &self,
        now: Instant,
        full: f32,
        content: Element<'a, M>,
    ) -> Element<'a, M> {
        self.wrap(now, content, true, full)
    }
}

/// Draws its content in a layer of its own box, and gives it the pointer only inside that box.
/// (`container(..).clip(true)` only narrows the viewport the children are given: their quads
/// still draw outside.)
struct Clip;

impl<M> Hook<M> for Clip {
    fn update(
        &mut self,
        content: &mut Element<'_, M>,
        tree: &mut Tree,
        event: &iced::Event,
        layout: layout::Layout<'_>,
        cursor: iced::mouse::Cursor,
        renderer: &iced::Renderer,
        clipboard: &mut dyn iced::advanced::Clipboard,
        shell: &mut iced::advanced::Shell<'_, M>,
        viewport: &iced::Rectangle,
    ) {
        let cursor = match cursor.is_over(layout.bounds()) {
            true => cursor,
            false => iced::mouse::Cursor::Unavailable,
        };
        content.as_widget_mut().update(
            tree, event, layout, cursor, renderer, clipboard, shell, viewport,
        );
    }

    fn draw(
        &self,
        content: &Element<'_, M>,
        tree: &Tree,
        renderer: &mut iced::Renderer,
        theme: &iced::Theme,
        style: &iced::advanced::renderer::Style,
        layout: layout::Layout<'_>,
        cursor: iced::mouse::Cursor,
        viewport: &iced::Rectangle,
    ) {
        use iced::advanced::Renderer as _;
        if let Some(clip) = layout.bounds().intersection(viewport) {
            renderer.with_layer(clip, |r| {
                content
                    .as_widget()
                    .draw(tree, r, theme, style, layout, cursor, &clip)
            });
        }
    }
}

/// Lays its content out `full` px along the axis whatever room it is given (the box around it
/// is the animated, shorter one).
struct AtFull {
    horizontal: bool,
    full: f32,
}

impl<M> Hook<M> for AtFull {
    fn layout(
        &mut self,
        content: &mut Element<'_, M>,
        tree: &mut Tree,
        renderer: &iced::Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        let max = limits.max();
        let max = match self.horizontal {
            true => Size::new(self.full, max.height),
            false => Size::new(max.width, self.full),
        };
        content
            .as_widget_mut()
            .layout(tree, renderer, &layout::Limits::new(Size::ZERO, max))
    }
}

/// `content` laid out at `full` along the axis in a clipped box of `length`, anchored at the
/// start edge (the right one in RTL).
fn boxed<'a, M: 'a>(
    content: Element<'a, M>,
    horizontal: bool,
    length: f32,
    full: f32,
) -> Element<'a, M> {
    let own = content.as_widget().size();
    let length = Length::Fixed(length);
    let boxed = container(wrap(content, AtFull { horizontal, full }));
    let boxed = match horizontal {
        true => boxed
            .width(length)
            .height(own.height)
            .align_x(match dir::rtl() {
                true => Horizontal::Right,
                false => Horizontal::Left,
            }),
        false => boxed.width(own.width).height(length),
    };
    wrap(boxed, Clip)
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
            super::super::state_kept(view, ms(150), ms(600)),
            (true, 50.0)
        );
        e.set(false, ms(1000));
        let view = |now| e.height(now, 160.0, super::super::stateful());
        // (the first frame of the closing: the open one before it is the same tree)
        assert_eq!(
            super::super::state_kept(view, ms(990), ms(1040)),
            (true, 50.0)
        );
    }

    /// An opening width at a moment where it is about 24 px of 40, drawn in `dir`.
    fn half_open_width(
        content: impl Fn() -> Element<'static, ()>,
        direction: Direction,
    ) -> (f32, Vec<u8>) {
        gpu();
        let t0 = Instant::now();
        let mut e = Expand::new(false, t0);
        e.set(true, t0);
        let now = (0..300)
            .map(|t| t0 + Duration::from_millis(t))
            .find(|&n| e.length(n, 40.0) > 24.0)
            .expect("passes 24 px");
        let len = e.length(now, 40.0);
        let (_, _, px) = testing::render_rgba(
            || {
                gpu();
                e.width(now, 40.0, content())
            },
            Size::new(60.0, 20.0),
            1.0,
            ThemeId::Daylight,
            direction,
        );
        (len, px)
    }

    fn pixel(px: &[u8], x: usize, y: usize) -> [u8; 3] {
        let i = (y * 60 + x) * 4;
        [px[i], px[i + 1], px[i + 2]]
    }

    /// AC-ML-1 (review 4): an opening width is anchored at the start edge: in LTR the content's
    /// left side shows (red), in RTL its right side (blue), the cut side is the end one.
    #[test]
    fn ac_ml_1_expand_width_anchors_at_the_start_edge_in_rtl() {
        let halves = || -> Element<'static, ()> {
            let block = |c: Color| {
                container(Space::new())
                    .width(20)
                    .height(20)
                    .style(move |_| container::Style {
                        background: Some(c.into()),
                        ..container::Style::default()
                    })
            };
            iced::widget::row![
                block(Color::from_rgb(1.0, 0.0, 0.0)),
                block(Color::from_rgb(0.0, 0.0, 1.0))
            ]
            .into()
        };
        let (len, ltr) = half_open_width(halves, Direction::Ltr);
        assert!(len > 24.0 && len < 40.0);
        assert_eq!(pixel(&ltr, 8, 10), [255, 0, 0], "LTR: the start side shows");
        let (_, rtl) = half_open_width(halves, Direction::Rtl);
        assert_eq!(
            pixel(&rtl, (len - 8.0) as usize, 10),
            [0, 0, 255],
            "RTL: the start side is the right one"
        );
    }

    /// AC-ML-1 (review 4): the content is laid out at its full width, not the animated one (a
    /// `Fill` content is not re-laid out on every frame): a text pushed to the end of a 100 px
    /// content is cut away by a 24 px box, it does not slide into it.
    #[test]
    fn ac_ml_1_expand_lays_the_content_out_at_full_width() {
        let end = || -> Element<'static, ()> {
            container(iced::widget::text("MMMM").size(14))
                .width(Length::Fill)
                .align_x(iced::alignment::Horizontal::Right)
                .into()
        };
        gpu();
        let t0 = Instant::now();
        let mut e = Expand::new(false, t0);
        e.set(true, t0);
        let now = t0 + Duration::from_millis(40);
        assert!(e.length(now, 100.0) > 3.0 && e.length(now, 100.0) < 60.0);
        let (_, _, px) = testing::render_rgba(
            || {
                gpu();
                e.width(now, 100.0, end())
            },
            Size::new(60.0, 20.0),
            1.0,
            ThemeId::Daylight,
            Direction::Ltr,
        );
        let bg = pixel(&px, 59, 19);
        let ink = (0..60 * 20)
            .filter(|i| pixel(&px, i % 60, i / 60) != bg)
            .count();
        assert_eq!(ink, 0, "the text at the far end is not in the small box");
    }

    /// AC-ML-1 (review 4/6, found in the goldens): the box really clips what is drawn (quads
    /// too, not only text): a 40 px solid block in a box that is 20 px open leaves the rows
    /// under the box untouched.
    #[test]
    fn ac_ml_1_expand_clips_what_it_draws() {
        gpu();
        let t0 = Instant::now();
        let mut e = Expand::new(false, t0);
        e.set(true, t0);
        let now = (0..300)
            .map(|t| t0 + Duration::from_millis(t))
            .find(|&n| e.length(n, 40.0) > 20.0)
            .unwrap();
        let len = e.length(now, 40.0);
        let (w, _, px) = testing::render_rgba(
            || {
                gpu();
                let solid: Element<'static, ()> = container(Space::new())
                    .width(Length::Fill)
                    .height(40)
                    .style(|_| container::Style {
                        background: Some(Color::from_rgb(0.0, 1.0, 0.0).into()),
                        ..container::Style::default()
                    })
                    .into();
                column![e.height(now, 40.0, solid), Space::new().height(60)].into()
            },
            Size::new(60.0, 100.0),
            1.0,
            ThemeId::Daylight,
            Direction::Ltr,
        );
        let green = |y: usize| px[(y * w as usize + 30) * 4..][..3] == [0, 255, 0];
        assert!(green(5), "the box shows the block");
        assert!(!green(len as usize + 3), "nothing is drawn under the box");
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
