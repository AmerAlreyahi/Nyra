// SPDX-License-Identifier: GPL-3.0-or-later
//! Now playing's waveform progress (`design/canvas/NowPlaying.dc.html`): 84 round-capped bars,
//! 3 px wide on a 5 px pitch, 420 × 40, the played ones in `accent`, the rest quiet; under it the
//! elapsed time and the time left. A press or a drag seeks. Without peaks (not computed yet, or a
//! format the decoder lacks) every bar is the shortest: a quiet line of dashes, never a spinner.
//!
//! Never mirrored (spec §6.2): time runs left to right in both directions.
use std::rc::Rc;

use iced::widget::canvas::{self, Frame, LineCap, Path, Stroke};
use iced::widget::{Space, column, row};
use iced::{Color, Element, Fill, Point, Rectangle, Renderer, Theme, mouse};

use super::dir;
use super::scale::len;
use super::scrubber::timecode;
use super::text;
use super::themes::c;
use super::tokens::{Role, player as p};

/// What the waveform shows.
pub struct Waveform<'a, M> {
    /// One level per bar (0–255), `None` while not known.
    pub peaks: Option<&'a [u8]>,
    pub duration: f32,
    pub position: f32,
    on_seek: Option<Rc<dyn Fn(f32) -> M + 'a>>,
}

impl<'a, M: Clone + 'a> Waveform<'a, M> {
    pub fn new(peaks: Option<&'a [u8]>, duration: f32, position: f32) -> Self {
        Waveform {
            peaks,
            duration,
            position,
            on_seek: None,
        }
    }

    /// What a press or a drag sends: the time to seek to.
    pub fn on_seek(mut self, f: impl Fn(f32) -> M + 'a) -> Self {
        self.on_seek = Some(Rc::new(f));
        self
    }

    /// The bars and, under them, `1:52` at the start and `−2:16` at the end.
    pub fn view(self) -> Element<'a, M> {
        let _ltr = dir::scope(false);
        let known = self.duration > 0.0;
        let (elapsed, left) = match known {
            true => (
                timecode(self.position, self.duration),
                format!(
                    "−{}",
                    timecode((self.duration - self.position).max(0.0), self.duration)
                ),
            ),
            false => ("--:--".to_string(), "--:--".to_string()),
        };
        let time = |s: String| text::own(Role::NOTE, s).color(c().text_muted);
        let played = match known {
            true => (self.position / self.duration).clamp(0.0, 1.0),
            false => 0.0,
        };
        let bars = Bars {
            peaks: self.peaks.map(<[u8]>::to_vec),
            played,
            duration: self.duration,
            on_seek: self.on_seek,
        };
        column![
            canvas::Canvas::new(bars)
                .width(len(p::WAVE_W))
                .height(len(p::WAVE_H)),
            row![time(elapsed), Space::new().width(Fill), time(left)].width(len(p::WAVE_W)),
        ]
        .spacing(len(p::WAVE_TIME_GAP))
        .into()
    }
}

/// The quiet bars' colour (the canvas' `rgba(155,205,255,0.26)` on Sapphire).
fn quiet() -> Color {
    Color {
        a: 0.26,
        ..c().text_sub
    }
}

struct Bars<'a, M> {
    peaks: Option<Vec<u8>>,
    played: f32,
    duration: f32,
    on_seek: Option<Rc<dyn Fn(f32) -> M + 'a>>,
}

#[derive(Default)]
struct Drag {
    held: bool,
}

impl<M> Bars<'_, M> {
    fn seek(&self, bounds: Rectangle, at: Point) -> Option<canvas::Action<M>> {
        let f = self.on_seek.as_ref()?;
        if self.duration <= 0.0 {
            return None;
        }
        let x = ((at.x - bounds.x) / bounds.width).clamp(0.0, 1.0);
        Some(canvas::Action::publish(f(x * self.duration)).and_capture())
    }
}

impl<M> canvas::Program<M> for Bars<'_, M> {
    type State = Drag;

    fn update(
        &self,
        state: &mut Drag,
        event: &canvas::Event,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Option<canvas::Action<M>> {
        match event {
            canvas::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                let at = cursor.position_over(bounds)?;
                state.held = true;
                self.seek(bounds, at)
            }
            canvas::Event::Mouse(mouse::Event::CursorMoved { .. }) if state.held => {
                self.seek(bounds, cursor.position()?)
            }
            canvas::Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left))
                if state.held =>
            {
                state.held = false;
                Some(canvas::Action::capture())
            }
            _ => None,
        }
    }

    fn draw(
        &self,
        _: &Drag,
        renderer: &Renderer,
        _: &Theme,
        bounds: Rectangle,
        _: mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        let k = bounds.width / p::WAVE_W;
        let mid = bounds.height / 2.0;
        let bars = p::WAVE_BARS;
        let (lo, hi) = (p::WAVE_BAR_MIN * k, p::WAVE_BAR_MAX * k);
        let played_x = self.played * bounds.width;
        let stroke = |colour| {
            Stroke::default()
                .with_width(p::WAVE_BAR_W * k)
                .with_color(colour)
                .with_line_cap(LineCap::Round)
        };
        let (accent, rest) = (stroke(c().accent), stroke(quiet()));
        for i in 0..bars {
            let x = (p::WAVE_FIRST + p::WAVE_PITCH * i as f32) * k;
            let level = self
                .peaks
                .as_ref()
                .and_then(|v| v.get(i * v.len() / bars))
                .copied()
                .unwrap_or(0);
            let h = lo + (hi - lo) * f32::from(level) / 255.0;
            let bar = Path::line(Point::new(x, mid - h / 2.0), Point::new(x, mid + h / 2.0));
            frame.stroke(
                &bar,
                match x <= played_x {
                    true => accent,
                    false => rest,
                },
            );
        }
        vec![frame.into_geometry()]
    }

    fn mouse_interaction(
        &self,
        _: &Drag,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> mouse::Interaction {
        match self.on_seek.is_some() && cursor.is_over(bounds) {
            true => mouse::Interaction::Pointer,
            false => mouse::Interaction::default(),
        }
    }
}

/// One part of Now playing's format line (`FLAC 24-bit · 96 kHz · ● Gapless · ReplayGain …`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Detail {
    Text(String),
    /// A state that is on: a 6 px `SUCCESS` dot before its words.
    On(String),
}

/// The format line: the parts with `·` between them, 12 px, quiet (canvas NowPlaying).
pub fn details<'a, M: 'a>(parts: Vec<Detail>) -> Element<'a, M> {
    let ink = c().text_muted;
    let mut items: Vec<Element<'a, M>> = Vec::with_capacity(parts.len() * 2);
    for (i, part) in parts.into_iter().enumerate() {
        if i > 0 {
            items.push(text::own(Role::NOTE, "·").color(ink).into());
        }
        items.push(match part {
            Detail::Text(t) => text::own(Role::NOTE, t).color(ink).into(),
            Detail::On(t) => row![
                iced::widget::container(Space::new().width(len(6.0)).height(len(6.0))).style(
                    |_| {
                        iced::widget::container::Style::default()
                            .background(super::tokens::fixed::SUCCESS)
                            .border(iced::Border::default().rounded(len(3.0)))
                    }
                ),
                text::own(Role::NOTE, t).color(ink),
            ]
            .spacing(len(5.0))
            .align_y(iced::Center)
            .into(),
        });
    }
    dir::row(items)
        .spacing(len(10.0))
        .align_y(iced::Center)
        .into()
}
