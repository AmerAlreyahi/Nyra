// SPDX-License-Identifier: GPL-3.0-or-later
//! The media scrubber (`docs/design/components/scrubber.md`): the seek bar of the Player's
//! controls, the mini player's thin bar and the now-playing progress. It shows the played and
//! buffered ranges, the chapters as gaps cut into the rail, an A-B loop band, the handle, and
//! while hovered a hover line and a preview card (seek thumbnail, chapter title, timecode)
//! floating above the rail as an overlay, kept inside the window.
//!
//! **It never mirrors** (spec §6.2): media time runs left to right in every language. The whole
//! part is built in `dir::scope(false)`, so the arrows seek as seen (→ forward) and the
//! elapsed time stays at the left, the total at the right; only its surroundings mirror.
//!
//! The look of a state is data (`hover`, `handle`, `dragging`, `focused`), as the kit's other
//! parts take theirs (`icon_button::State`): the host turns pointer and keys into them. Drawn
//! with quads only (renderer-agnostic, no canvas), no shadow.
use std::rc::Rc;

use iced::advanced::layout::{self, Layout};
use iced::advanced::widget::{Operation, Tree, tree};
use iced::advanced::{Clipboard, Shell, Widget, renderer};
use iced::widget::{column, container, image, row};
use iced::{Border, Center, Color, Element, Event, Fill, Length, Point, Rectangle, Size};
use iced::{mouse, touch};

use super::button::faded;
use super::dir;
use super::scale::{half, len};
use super::text;
use super::themes::{c, control};
use super::tokens::player as p;
use super::tokens::{Role, radius};

type R = iced::Renderer;
type T = iced::Theme;

/// Between the rail and the times under it (`stacked`).
const STACK_GAP: f32 = 2.0;

/// `seconds` as the Player writes it: `h:mm:ss` when the media is an hour or longer (so the
/// two timecodes of a film have one width), else `m:ss`. Never translated, Western digits.
pub fn timecode(seconds: f32, total: f32) -> String {
    let s = seconds.max(0.0).round() as u32;
    let (h, m, s) = (s / 3600, s / 60 % 60, s % 60);
    match total >= 3600.0 {
        true => format!("{h}:{m:02}:{s:02}"),
        false => format!("{}:{s:02}", h * 60 + m),
    }
}

/// The pointer over the rail: where, and what the preview shows there.
#[derive(Debug, Clone)]
pub struct Hover {
    /// Seconds under the pointer.
    pub at: f32,
    /// The chapter's title at `at` (only when the media has chapters).
    pub chapter: Option<String>,
    /// The cached seek thumbnail nearest `at` and its aspect (width / height); none: the
    /// preview shows the timecode alone.
    pub thumb: Option<(image::Handle, f32)>,
}

/// What a scrubber is showing.
pub struct Scrubber<'a, M> {
    /// Seconds; 0 = not known yet (loading: the rail alone, timecodes `--:--`).
    pub duration: f32,
    pub position: f32,
    /// The end of the buffered range (network streams and slow drives).
    pub buffered: Option<f32>,
    /// Chapter starts, seconds (the first chapter's 0 may be left out).
    pub chapters: Vec<f32>,
    /// An A-B loop, seconds.
    pub ab: Option<(f32, f32)>,
    pub hover: Option<Hover>,
    /// The pointer is over the controls card: the handle shows.
    pub handle: bool,
    pub dragging: bool,
    /// The keyboard's focus is on it: `accent_soft` over the hit area, the handle in `accent`.
    pub focused: bool,
    /// The end timecode shows the time left (`−1:35:21`) instead of the total.
    pub remaining: bool,
    /// The preview's gap above the rail (more in a card: it clears the card's edge).
    pub lift: f32,
    on_seek: Option<Rc<dyn Fn(f32) -> M + 'a>>,
    on_hover: Option<Rc<dyn Fn(Option<f32>) -> M + 'a>>,
    on_release: Option<Rc<dyn Fn(f32) -> M + 'a>>,
}

impl<'a, M: Clone + 'a> Scrubber<'a, M> {
    pub fn new(duration: f32, position: f32) -> Self {
        Scrubber {
            duration,
            position,
            buffered: None,
            chapters: Vec::new(),
            ab: None,
            hover: None,
            handle: false,
            dragging: false,
            focused: false,
            remaining: false,
            lift: p::PREVIEW_GAP,
            on_seek: None,
            on_hover: None,
            on_release: None,
        }
    }
    pub fn buffered(mut self, to: f32) -> Self {
        self.buffered = Some(to);
        self
    }
    pub fn chapters(mut self, starts: impl IntoIterator<Item = f32>) -> Self {
        self.chapters = starts.into_iter().collect();
        self
    }
    pub fn ab(mut self, a: f32, b: f32) -> Self {
        self.ab = Some((a.min(b), a.max(b)));
        self
    }
    pub fn hover(mut self, hover: Hover) -> Self {
        self.hover = Some(hover);
        self
    }
    pub fn handle(mut self, shown: bool) -> Self {
        self.handle = shown;
        self
    }
    pub fn dragging(mut self, dragging: bool) -> Self {
        self.dragging = dragging;
        self
    }
    pub fn focused(mut self, focused: bool) -> Self {
        self.focused = focused;
        self
    }
    pub fn remaining(mut self, remaining: bool) -> Self {
        self.remaining = remaining;
        self
    }
    /// The preview's gap above the rail (a host whose rail sits inside a card passes the
    /// rail's distance to the card's top edge plus `PREVIEW_GAP`).
    pub fn lift(mut self, px: f32) -> Self {
        self.lift = px;
        self
    }
    /// What a click, a drag, the wheel and the arrows send: the time to seek to.
    pub fn on_seek(mut self, f: impl Fn(f32) -> M + 'a) -> Self {
        self.on_seek = Some(Rc::new(f));
        self
    }
    /// What the end of a seek gesture sends: the drag's release (the time under the pointer)
    /// and each wheel notch (after its `on_seek`). The Player seeks to keyframes while a drag
    /// moves and exactly here (`scrubber.md` "Pressed / dragging").
    pub fn on_release(mut self, f: impl Fn(f32) -> M + 'a) -> Self {
        self.on_release = Some(Rc::new(f));
        self
    }
    /// What the pointer moving over (or leaving) the rail sends.
    pub fn on_hover(mut self, f: impl Fn(Option<f32>) -> M + 'a) -> Self {
        self.on_hover = Some(Rc::new(f));
        self
    }

    /// The Player's row (32 high): elapsed, the rail, total (or remaining).
    pub fn full(self) -> Element<'a, M> {
        let _ltr = dir::scope(false);
        let known = self.duration > 0.0;
        let (elapsed, end) = match known {
            true => (
                timecode(self.position, self.duration),
                match self.remaining {
                    true => format!(
                        "−{}",
                        timecode(self.duration - self.position, self.duration)
                    ),
                    false => timecode(self.duration, self.duration),
                },
            ),
            false => ("--:--".to_string(), "--:--".to_string()),
        };
        let time = |s: String| text::own(Role::TIMECODE, s).color(c().text_sub);
        row![time(elapsed), self.rail(Look::FULL), time(end)]
            .spacing(len(p::TIME_GAP))
            .height(len(p::ROW))
            .align_y(Center)
            .into()
    }

    /// Now playing's form (canvas `NowPlaying.dc.html`): the rail, and under it the elapsed
    /// time at the start and the time left (`−2:16`) at the end, 12 px, quiet.
    pub fn stacked(self) -> Element<'a, M> {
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
        iced::widget::column![
            self.rail(Look::FULL),
            row![
                time(elapsed),
                iced::widget::Space::new().width(iced::Fill),
                time(left)
            ],
        ]
        .spacing(len(STACK_GAP))
        .into()
    }

    /// The mini player's bar: the rail alone, 3 px (6 under the pointer), its preview the
    /// timecode alone.
    pub fn thin(mut self) -> Element<'a, M> {
        let _ltr = dir::scope(false);
        if let Some(h) = &mut self.hover {
            h.thumb = None;
        }
        self.rail(Look::THIN)
    }

    fn rail(self, look: Look) -> Element<'a, M> {
        let bubble = self.hover.as_ref().map(|h| bubble(h, self.duration));
        let seek = self.on_seek.clone();
        let (position, duration) = (self.position, self.duration);
        let rail = Rail {
            s: self,
            look,
            bubble,
        };
        let stop = super::focus::stop(rail, half(radius::CONTROL), None);
        match seek {
            Some(seek) if duration > 0.0 => stop
                .steps(move |step| {
                    let by = match step {
                        super::focus::Step::On => STEP,
                        super::focus::Step::Back => -STEP,
                    };
                    Some(seek((position + by).clamp(0.0, duration)))
                })
                .into(),
            _ => stop.into(),
        }
    }
}

/// An arrow key or a wheel notch: 5 s (spec §10.3).
const STEP: f32 = 5.0;

/// The preview card over the rail: the thumbnail framed in the card (`widget`, the card edge
/// over media, radius `CARD`), the chapter title and the timecode under it.
fn bubble<'a, M: 'a>(h: &Hover, duration: f32) -> Element<'a, M> {
    let frame = len(p::PREVIEW_FRAME);
    let w = len(p::PREVIEW_W);
    let time = text::own(Role::TIMECODE, timecode(h.at, duration)).color(c().text);
    let chapter = h.chapter.as_ref().map(|t| {
        let role = Role::META_STRONG;
        let room = w - 2.0 * len(8.0);
        let t = text::cut(t, text::size(role), text::font(role), room);
        text::own(role, t).color(c().text_sub)
    });
    let mut caption = column![].spacing(len(1.0)).align_x(Center);
    if let Some(t) = chapter {
        caption = caption.push(t);
    }
    caption = caption.push(time);
    let body: Element<'a, M> = match &h.thumb {
        Some((handle, aspect)) => {
            let (lo, hi) = p::PREVIEW_H;
            let th = len((p::PREVIEW_W / aspect.max(0.1)).clamp(lo, hi));
            column![
                image(handle.clone())
                    .opacity(super::fade::alpha())
                    .width(w)
                    .height(th)
                    .content_fit(iced::ContentFit::Cover)
                    .border_radius(half(radius::CARD - p::PREVIEW_FRAME)),
                container(caption).center_x(Fill).padding([len(5.0), 0.0]),
            ]
            .width(w)
            .into()
        }
        None => container(caption).padding([len(4.0), len(8.0)]).into(),
    };
    container(body)
        .padding(frame)
        .style(|_| container::Style {
            background: Some(c().widget.into()),
            border: Border {
                color: super::media::card_edge(),
                width: len(1.0),
                radius: half(radius::CARD).into(),
            },
            ..container::Style::default()
        })
        .into()
}

/// The rail's sizes for a form.
#[derive(Clone, Copy)]
struct Look {
    rail: f32,
    hot: f32,
    hit: f32,
}

impl Look {
    const FULL: Look = Look {
        rail: p::RAIL,
        hot: p::RAIL_HOT,
        hit: p::HIT,
    };
    const THIN: Look = Look {
        rail: p::THIN,
        hot: p::THIN_HOT,
        hit: p::THIN_HIT,
    };
}

struct Rail<'a, M> {
    s: Scrubber<'a, M>,
    look: Look,
    bubble: Option<Element<'a, M>>,
}

#[derive(Default)]
struct State {
    dragging: bool,
    over: bool,
    /// The drag's last time: its release outside the window (no cursor position) ends there.
    last: f32,
}

impl<M> Rail<'_, M> {
    /// The rail's left and width inside `b` (the handle may overhang its ends).
    fn span(&self, b: Rectangle) -> (f32, f32) {
        (b.x, b.width.max(1.0))
    }
    fn x(&self, b: Rectangle, t: f32) -> f32 {
        let (x0, w) = self.span(b);
        let d = self.s.duration.max(1.0);
        x0 + (t / d).clamp(0.0, 1.0) * w
    }
    fn time(&self, b: Rectangle, x: f32) -> f32 {
        let (x0, w) = self.span(b);
        ((x - x0) / w).clamp(0.0, 1.0) * self.s.duration.max(0.0)
    }
    /// The rail's vertical centre.
    fn mid(&self, b: Rectangle) -> f32 {
        b.center_y()
    }
    /// The chapters' segments as time ranges.
    fn segments(&self) -> Vec<(f32, f32)> {
        let d = self.s.duration;
        if d <= 0.0 {
            // not known yet: the whole rail, no chapters (`x` maps 1 to the end)
            return vec![(0.0, 1.0)];
        }
        let mut cuts: Vec<f32> = (self.s.chapters.iter().copied())
            .filter(|t| *t > 0.0 && *t < d)
            .collect();
        cuts.sort_by(f32::total_cmp);
        cuts.dedup();
        let mut edges = vec![0.0];
        edges.extend(cuts);
        edges.push(d.max(0.0));
        edges.windows(2).map(|w| (w[0], w[1])).collect()
    }
}

fn quad(r: &mut R, bounds: Rectangle, fill: Color, radius: f32, edge: Option<Color>) {
    use iced::advanced::Renderer as _;
    let border = match edge {
        Some(e) => Border::default().rounded(radius).width(len(1.0)).color(e),
        None => Border::default().rounded(radius),
    };
    r.fill_quad(
        renderer::Quad {
            bounds,
            border,
            ..renderer::Quad::default()
        },
        fill,
    );
}

/// A horizontal bar from `x0` to `x1`, `h` tall, centred on `cy`, fully round.
fn bar(x0: f32, x1: f32, cy: f32, h: f32) -> Rectangle {
    Rectangle::new(
        Point::new(x0, cy - h / 2.0),
        Size::new((x1 - x0).max(0.0), h),
    )
}

impl<M: Clone> Widget<M, T, R> for Rail<'_, M> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State>()
    }
    fn state(&self) -> tree::State {
        tree::State::new(State::default())
    }
    fn children(&self) -> Vec<Tree> {
        self.bubble.iter().map(Tree::new).collect()
    }
    fn diff(&self, tree: &mut Tree) {
        match &self.bubble {
            Some(b) => tree.diff_children(std::slice::from_ref(b)),
            None => tree.children.clear(),
        }
    }
    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Fixed(len(self.look.hit)))
    }
    fn layout(&mut self, tree: &mut Tree, renderer: &R, limits: &layout::Limits) -> layout::Node {
        let size = limits.resolve(Length::Fill, len(self.look.hit), Size::ZERO);
        let at = self.s.hover.as_ref().map(|h| h.at);
        let (Some(bubble), Some(at), Some(tree)) =
            (&mut self.bubble, at, tree.children.first_mut())
        else {
            return layout::Node::new(size);
        };
        // the preview: centred over the hovered time, `PREVIEW_GAP` above the rail, kept
        // inside the rail's span (it is drawn outside the scrubber's bounds, in a layer of its
        // own, over whatever lies above: the video)
        let loose = layout::Limits::new(Size::ZERO, Size::INFINITE);
        let node = bubble.as_widget_mut().layout(tree, renderer, &loose);
        let s = node.size();
        let local = Rectangle::with_size(size);
        let x = (self.x(local, at) - s.width / 2.0)
            .min(size.width - s.width)
            .max(0.0);
        let top = self.mid(local) - len(self.look.hot) / 2.0;
        let y = top - len(self.s.lift) - s.height;
        layout::Node::with_children(size, vec![node.move_to(Point::new(x, y))])
    }

    fn draw(
        &self,
        tree: &Tree,
        r: &mut R,
        theme: &T,
        style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _: &Rectangle,
    ) {
        let b = layout.bounds();
        let s = &self.s;
        let held = s.dragging || tree.state.downcast_ref::<State>().dragging;
        let cy = self.mid(b);
        let (rail, hot) = (len(self.look.rail), len(self.look.hot));
        if s.focused {
            quad(r, b, c().accent_soft, half(radius::CONTROL), None);
        }
        let known = s.duration > 0.0;
        // the A-B band behind the rail
        if let (true, Some((a, z))) = (known, s.ab) {
            let band = bar(self.x(b, a), self.x(b, z), cy, len(p::AB_BAND));
            quad(r, band, c().accent_soft, half(2.0), None);
        }
        // the segments: track (with the rim), buffered, played; each from its own start
        let gap = len(p::CHAPTER_GAP);
        let segs = self.segments();
        let last = segs.len().saturating_sub(1);
        for (i, (t0, t1)) in segs.into_iter().enumerate() {
            let x0 = self.x(b, t0) + if i > 0 { gap / 2.0 } else { 0.0 };
            let x1 = self.x(b, t1) - if i < last { gap / 2.0 } else { 0.0 };
            let lit = (s.hover.as_ref()).is_some_and(|h| h.at >= t0 && h.at < t1.max(t0 + 0.001));
            let h = if lit { hot } else { rail };
            let round = h / 2.0;
            quad(r, bar(x0, x1, cy, h), control(), round, Some(c().rim));
            let upto = |t: f32| x0.max(self.x(b, t).min(x1));
            if let (true, Some(buf)) = (known, s.buffered) {
                let end = upto(buf);
                if end > x0 {
                    let fill = faded(c().text_sub, p::BUFFERED_ALPHA);
                    quad(r, bar(x0, end, cy, h), fill, round, None);
                }
            }
            let end = upto(s.position);
            if known && end > x0 {
                quad(r, bar(x0, end, cy, h), c().accent, round, None);
            }
        }
        // A and B marks over the rail
        if let (true, Some((a, z))) = (known, s.ab) {
            let [mw, mh] = p::AB_MARK.map(len);
            for t in [a, z] {
                let x = self.x(b, t);
                let mark =
                    Rectangle::new(Point::new(x - mw / 2.0, cy - mh / 2.0), Size::new(mw, mh));
                quad(r, mark, c().accent, half(1.0), None);
            }
        }
        // the hover line
        if let (true, Some(h)) = (known, &s.hover) {
            let x = self.x(b, h.at);
            let (w, tall) = (len(p::HOVER_LINE), hot + len(4.0));
            let line = Rectangle::new(Point::new(x - w / 2.0, cy - tall / 2.0), Size::new(w, tall));
            quad(
                r,
                line,
                faded(c().text, p::HOVER_LINE_ALPHA),
                half(1.0),
                None,
            );
        }
        // the handle
        if known && (s.handle || held || s.focused) {
            let d = len(if held { p::HANDLE_HELD } else { p::HANDLE });
            let x = self.x(b, s.position);
            let knob = Rectangle::new(Point::new(x - d / 2.0, cy - d / 2.0), Size::new(d, d));
            let fill = if s.focused { c().accent } else { c().text };
            quad(r, knob, fill, d / 2.0, Some(c().rim));
        }
        // the preview, in a layer of its own (over the video drawn before the card)
        if let (Some(bubble), Some(child), Some(tree)) = (
            &self.bubble,
            layout.children().next(),
            tree.children.first(),
        ) {
            use iced::advanced::Renderer as _;
            let area = child.bounds();
            r.with_layer(area.expand(len(1.0)), |r| {
                (bubble.as_widget()).draw(tree, r, theme, style, child, cursor, &area)
            });
        }
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _: &R,
        _: &mut dyn Clipboard,
        shell: &mut Shell<'_, M>,
        _: &Rectangle,
    ) {
        let b = layout.bounds();
        if self.s.duration <= 0.0 {
            return;
        }
        let state = tree.state.downcast_mut::<State>();
        let at = cursor.position().map(|p| self.time(b, p.x));
        let over = cursor.is_over(b);
        let seek = |shell: &mut Shell<'_, M>, t: f32| {
            if let Some(f) = &self.s.on_seek {
                shell.publish(f(t));
            }
        };
        let release = |shell: &mut Shell<'_, M>, t: f32| {
            if let Some(f) = &self.s.on_release {
                shell.publish(f(t));
            }
        };
        match event {
            Event::Mouse(mouse::Event::CursorMoved { .. })
            | Event::Touch(touch::Event::FingerMoved { .. }) => {
                if state.dragging
                    && let Some(t) = at
                {
                    state.last = t;
                    seek(shell, t);
                }
                if over || state.over {
                    if let Some(f) = &self.s.on_hover {
                        shell.publish(f(at.filter(|_| over)));
                    }
                    state.over = over;
                }
            }
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left))
            | Event::Touch(touch::Event::FingerPressed { .. })
                if over =>
            {
                state.dragging = true;
                if let Some(t) = at {
                    state.last = t;
                    seek(shell, t);
                }
                shell.capture_event();
            }
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left))
            | Event::Touch(touch::Event::FingerLifted { .. }) => {
                // (released outside the window: no position, the drag ends where it was)
                if std::mem::replace(&mut state.dragging, false) {
                    release(shell, at.unwrap_or(state.last));
                }
            }
            Event::Mouse(mouse::Event::WheelScrolled { delta }) if over => {
                let y = match delta {
                    mouse::ScrollDelta::Lines { y, .. } | mouse::ScrollDelta::Pixels { y, .. } => {
                        *y
                    }
                };
                if y != 0.0 {
                    let by = STEP * y.signum();
                    let t = (self.s.position + by).clamp(0.0, self.s.duration);
                    seek(shell, t);
                    release(shell, t);
                    shell.capture_event();
                }
            }
            _ => {}
        }
    }

    fn mouse_interaction(
        &self,
        _: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _: &Rectangle,
        _: &R,
    ) -> mouse::Interaction {
        match cursor.is_over(layout.bounds()) && self.s.duration > 0.0 {
            true => mouse::Interaction::Pointer,
            false => mouse::Interaction::None,
        }
    }

    fn operate(&mut self, _: &mut Tree, _: Layout<'_>, _: &R, _: &mut dyn Operation) {}
}

impl<'a, M: Clone + 'a> From<Rail<'a, M>> for Element<'a, M> {
    fn from(rail: Rail<'a, M>) -> Self {
        Element::new(rail)
    }
}

/// Room the preview needs over the rail (for hosts that keep it clear of other chrome).
pub fn preview_height(aspect: f32) -> f32 {
    let (lo, hi) = p::PREVIEW_H;
    let th = (p::PREVIEW_W / aspect.max(0.1)).clamp(lo, hi);
    th + 2.0 * p::PREVIEW_FRAME + 44.0 + p::PREVIEW_GAP
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn timecodes_keep_one_width_per_media() {
        assert_eq!(timecode(761.0, 6482.0), "0:12:41");
        assert_eq!(timecode(6482.0, 6482.0), "1:48:02");
        assert_eq!(timecode(72.0, 220.0), "1:12");
        assert_eq!(timecode(0.0, 220.0), "0:00");
    }

    /// Review: a drag released outside the window (no cursor position) still ends the scrub,
    /// at the drag's last time; the Player was stuck in scrub mode.
    #[test]
    fn review_a_drag_released_outside_the_window_still_ends() {
        use iced::advanced::clipboard;
        use iced_runtime::user_interface::{Cache, UserInterface};
        #[derive(Debug, Clone, PartialEq)]
        enum M {
            Seek(f32),
            Done(f32),
        }
        let mut r = crate::testing::shot::renderer();
        let view: Element<'_, M> = Scrubber::new(100.0, 25.0)
            .on_seek(M::Seek)
            .on_release(M::Done)
            .thin();
        let mut ui = UserInterface::build(view, Size::new(200.0, 14.0), Cache::default(), &mut r);
        let mut out = Vec::new();
        let at = |x| mouse::Cursor::Available(Point::new(x, 7.0));
        let press = Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left));
        let moved = Event::Mouse(mouse::Event::CursorMoved {
            position: Point::new(150.0, 7.0),
        });
        let release = Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left));
        let _ = ui.update(&[press], at(100.0), &mut r, &mut clipboard::Null, &mut out);
        let _ = ui.update(&[moved], at(150.0), &mut r, &mut clipboard::Null, &mut out);
        let _ = ui.update(
            &[release],
            mouse::Cursor::Unavailable,
            &mut r,
            &mut clipboard::Null,
            &mut out,
        );
        let done: Vec<f32> = out
            .iter()
            .filter_map(|m| match m {
                M::Done(t) => Some(*t),
                M::Seek(_) => None,
            })
            .collect();
        assert_eq!(done.len(), 1, "{out:?}");
        assert!((done[0] - 75.0).abs() < 2.0, "{done:?}");
    }

    /// The rail never mirrors: the played range starts at the left in both directions.
    #[test]
    fn the_played_range_grows_from_the_left_in_rtl_too() {
        use crate::testing::shot;
        for rtl in [false, true] {
            let _d = dir::scope(rtl);
            let view = Scrubber::<()>::new(100.0, 25.0).thin();
            let px = shot::render(view, 200, 14);
            let accent = c().accent.into_rgba8();
            // the rail's middle row
            let at = |x: usize| px[(7 * 200 + x) * 4..(7 * 200 + x) * 4 + 4] == accent;
            assert!(at(20), "rtl {rtl}: the left quarter is played");
            assert!(!at(180), "rtl {rtl}: the right end is not");
        }
    }
}
