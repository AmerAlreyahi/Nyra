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
    /// An A-B loop, seconds (`(a, None)` while waiting for B; `(a, Some(b))` once both are set).
    pub ab: Option<(f32, Option<f32>)>,
    /// Bookmarks, seconds: a small flag over the rail at each. The pointer near one is on it.
    pub flags: Vec<f32>,
    pub hover: Option<Hover>,
    /// The pointer is over the controls card: the handle shows.
    pub handle: bool,
    pub dragging: bool,
    /// The keyboard's focus is on it: `accent_soft` over the hit area, the handle in `accent`.
    pub focused: bool,
    /// The end timecode shows the time left (`−1:35:21`) instead of the total.
    pub remaining: bool,
    /// The end says this instead of a time (a live link: "Live").
    pub end: Option<&'a str>,
    /// The part not played yet is bright (over a film, where the quiet rail is lost).
    pub bright: bool,
    /// The preview's gap above the rail (more in a card: it clears the card's edge).
    pub lift: f32,
    start: Option<Element<'a, M>>,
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
            flags: Vec::new(),
            hover: None,
            handle: false,
            dragging: false,
            focused: false,
            remaining: false,
            end: None,
            bright: false,
            lift: p::PREVIEW_GAP,
            start: None,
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
    pub fn ab(self, a: f32, b: f32) -> Self {
        self.ab_span(a, Some(b))
    }
    /// Sets A (and optionally B) on the rail; when both are present they are ordered `min..max`.
    pub fn ab_span(mut self, a: f32, b: Option<f32>) -> Self {
        self.ab = Some(match b {
            Some(b) => (a.min(b), Some(a.max(b))),
            None => (a, None),
        });
        self
    }
    pub fn flags(mut self, at: impl IntoIterator<Item = f32>) -> Self {
        self.flags = at.into_iter().collect();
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
    pub fn end(mut self, words: Option<&'a str>) -> Self {
        self.end = words;
        self
    }
    pub fn bright(mut self) -> Self {
        self.bright = true;
        self
    }
    /// The preview's gap above the rail (a host whose rail sits inside a card passes the
    /// rail's distance to the card's top edge plus `PREVIEW_GAP`).
    pub fn lift(mut self, px: f32) -> Self {
        self.lift = px;
        self
    }
    /// What stands at the start of [`Self::full`] instead of the elapsed time.
    pub fn start(mut self, start: impl Into<Element<'a, M>>) -> Self {
        self.start = Some(start.into());
        self
    }
    /// What a click, a drag, the wheel and the arrows send: the time to seek to.
    pub fn on_seek(mut self, f: impl Fn(f32) -> M + 'a) -> Self {
        self.on_seek = Some(Rc::new(f));
        self
    }
    /// What the end of a seek gesture sends: the drag's release (the time under the pointer)
    /// and each wheel notch and arrow step (after its `on_seek`). The Player seeks to keyframes while a drag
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
    pub fn full(mut self) -> Element<'a, M> {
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
        let start = self.start.take().unwrap_or_else(|| time(elapsed).into());
        let end: Element<'a, M> = match self.end {
            Some(words) => text::text(Role::CARD_TITLE, words).color(c().text).into(),
            None => time(end).into(),
        };
        row![start, self.rail(Look::FULL), end]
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

    /// The rail alone, as wide as its room (the full-width bar: its times stand under it).
    pub fn alone(self) -> Element<'a, M> {
        let _ltr = dir::scope(false);
        self.rail(Look::FULL)
    }

    fn rail(self, look: Look) -> Element<'a, M> {
        let bubble = self.hover.as_ref().map(|h| bubble(h, self.duration));
        let seek = self.on_seek.clone();
        let release = self.on_release.clone();
        let (position, duration) = (self.position, self.duration);
        let rail = Rail {
            s: self,
            look,
            bubble,
        };
        let stop = super::focus::stop(rail, half(radius::CONTROL), None);
        match seek {
            // an arrow is a whole seek gesture: the seek, then its end, as a wheel notch
            Some(seek) if duration > 0.0 => {
                let to = move |step| {
                    let by = match step {
                        super::focus::Step::On => STEP,
                        super::focus::Step::Back => -STEP,
                    };
                    (position + by).clamp(0.0, duration)
                };
                stop.steps(move |step| Some(seek(to(step))))
                    .after_steps(move |step| release.as_ref().map(|f| f(to(step))))
                    .into()
            }
            _ => stop.into(),
        }
    }
}

/// An arrow key or a wheel notch: 5 s (spec §10.3).
const STEP: f32 = 5.0;

/// The preview card over the rail: the thumbnail framed in the card (glass over a film, else `widget`; the card edge
/// over media, radius `CARD`), the chapter title and the timecode under it.
fn bubble<'a, M: 'a>(h: &Hover, duration: f32) -> Element<'a, M> {
    // (the glass shows round the picture; the time alone needs less)
    let frame = len(if h.thumb.is_some() {
        p::PREVIEW_FRAME
    } else {
        p::PREVIEW_PAD
    });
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
                super::fade::picture(handle.clone())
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
    let card = container(body).padding(frame).style(|_| container::Style {
        // (on glass over a film: the glass is its face)
        background: (!super::glass::frosting()).then(|| c().widget.into()),
        border: Border {
            color: super::media::card_edge(),
            width: len(1.0),
            radius: half(radius::CARD).into(),
        },
        ..container::Style::default()
    });
    super::glass::frosted_preview(half(radius::CARD), card)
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
    /// The flag's moment when `t` is near one, else `t`.
    fn flag_near(&self, b: Rectangle, t: f32) -> f32 {
        let away = |f: f32| (self.x(b, f) - self.x(b, t)).abs();
        (self.s.flags.iter().copied())
            .filter(|f| away(*f) <= len(p::FLAG_NEAR))
            .min_by(|f, g| away(*f).total_cmp(&away(*g)))
            .unwrap_or(t)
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

/// A bookmark's flag standing on `foot`: a ribbon with a notch cut into its foot.
fn flag(r: &mut R, x: f32, foot: f32, fill: Color) {
    let [w, h] = p::FLAG.map(len);
    let (left, notch) = (x - w / 2.0, w / 2.0);
    let body = Rectangle::new(Point::new(left, foot - h), Size::new(w, h - notch));
    quad(r, body, fill, 0.0, None);
    let (steps, top) = (3, foot - notch);
    for i in 0..steps {
        // (each step of the notch is as wide as it is half way down it)
        let (step, i) = (notch / steps as f32, i as f32);
        let leg = Size::new(w / 2.0 - (i + 0.5) * step, step);
        let y = top + i * step;
        quad(r, Rectangle::new(Point::new(left, y), leg), fill, 0.0, None);
        let right = Point::new(left + w - leg.width, y);
        quad(r, Rectangle::new(right, leg), fill, 0.0, None);
    }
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
        // the A-B band behind the rail (only once both A and B are set)
        if let (true, Some((a, Some(z)))) = (known, s.ab) {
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
            match s.bright {
                true => {
                    let fill = faded(c().text, p::BRIGHT_ALPHA);
                    quad(r, bar(x0, x1, cy, h), fill, round, None);
                }
                false => quad(r, bar(x0, x1, cy, h), control(), round, Some(c().rim)),
            }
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
        // A (and B, when set) marks over the rail
        if let (true, Some((a, b_end))) = (known, s.ab) {
            let [mw, mh] = p::AB_MARK.map(len);
            for t in std::iter::once(a).chain(b_end) {
                let x = self.x(b, t);
                let mark =
                    Rectangle::new(Point::new(x - mw / 2.0, cy - mh / 2.0), Size::new(mw, mh));
                quad(r, mark, c().accent, half(1.0), None);
            }
        }
        // the bookmarks' flags, the one under the pointer lit
        for t in s.flags.iter().filter(|t| known && **t <= s.duration) {
            let on = (s.hover.as_ref()).is_some_and(|h| (h.at - t).abs() < 0.01);
            let fill = if on { c().accent } else { c().text };
            flag(r, self.x(b, *t), cy - hot / 2.0 - len(p::FLAG_GAP), fill);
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
        // (near a flag: its moment, unless a drag goes past it)
        let near = at.map(|t| self.flag_near(b, t));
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
                // (a drag keeps the preview, wherever the pointer strays: "hovered or dragging")
                let shown = over || state.dragging;
                if shown || state.over {
                    if let Some(f) = &self.s.on_hover {
                        let at = if state.dragging { at } else { near };
                        shell.publish(f(at.filter(|_| shown)));
                    }
                    state.over = shown;
                }
            }
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left))
            | Event::Touch(touch::Event::FingerPressed { .. })
                if over =>
            {
                state.dragging = true;
                if let Some(t) = near {
                    state.last = t;
                    seek(shell, t);
                }
                shell.capture_event();
            }
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left))
            | Event::Touch(touch::Event::FingerLifted { .. }) => {
                // (released outside the window: no position, the drag ends where it was)
                if std::mem::replace(&mut state.dragging, false) {
                    // (let go on the flag that was pressed: its moment)
                    let at = near.filter(|t| *t == state.last).or(at);
                    release(shell, at.unwrap_or(state.last));
                    // (the preview a drag kept goes when the pointer is no longer over the rail)
                    if !over && state.over {
                        state.over = false;
                        if let Some(f) = &self.s.on_hover {
                            shell.publish(f(None));
                        }
                    }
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

#[cfg(test)]
#[path = "scrubber_tests.rs"]
mod tests;
