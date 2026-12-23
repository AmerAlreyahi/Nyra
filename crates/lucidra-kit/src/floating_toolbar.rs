// SPDX-License-Identifier: GPL-3.0-or-later
//! The floating chrome over media (`docs/design/components/floating_toolbar.md`, spec §9, §10.2;
//! `docs/specs/chrome-and-scale.md`): the toolbar (`toolbar` of `segment`s of round icon buttons,
//! `action`, `readout`), the edge buttons for the previous / next item (`nav`), the media top bar
//! (`top_bar`: the round back button, the title pill, the caption buttons) and the minimap.
//!
//! Every one of them is the kit's ONE floating widget, `chrome::surface` (owner 2026-12-07):
//! Liquid Glass where wgpu draws it, the flat `GLASS` fill elsewhere; one corner, one bar height,
//! one hairline, one inset; the toolbar is one surface whose groups are parted by dividers. Text
//! over media is on that surface, never on a scrim alone (§9.3). Build the chrome inside
//! `media::chrome_dark` (white labels on the dark glass, both themes). The whole toolbar is a set
//! of `focus` stops in reading order: wrap the window in `focus::scope` and Tab walks it. Every
//! icon button names its action in a tooltip with its shortcut (`Rotate · R`). A focused stop
//! shows the kit's shade AND its glyph in `accent` (§8.1: the shade alone is under 3:1).
//!
//! Show / hide: there is no group fade in iced 0.14 (`media.rs`), so the screen builds the
//! chrome or leaves it out.
use iced::widget::tooltip::Position;
use iced::widget::{Space, button, container};
use iced::{Border, Center, Element, Fill};

use super::button::faded;
use super::icon::{self, Icon};
use super::icon_button::quiet_style;
use super::scale::{half, len};
use super::themes::c;
use super::tokens::{
    Role, chrome as ck, fixed, media as m, player as pt, radius, size, viewer as v, widget_e,
};
use super::tooltip::{self, Why};
use super::{chrome, dir, focus, media, text};

/// One toolbar action: its glyph, its name and shortcut (the tooltip `Rotate · R`), what it
/// sends (`None`: dimmed, same place), and its state.
pub struct Action<'a, M> {
    pub icon: Icon,
    pub label: &'a str,
    /// The shortcut as the `?` sheet writes it (`R`, `Ctrl+D`); empty: none.
    pub keys: &'a str,
    pub on_press: Option<M>,
    /// A toggle that is on (favourite, sync, info open): the glyph in `accent`.
    pub on: bool,
    /// The chosen mode of a group (2-up / 4-up): `accent_soft` behind an `accent` glyph.
    pub chosen: bool,
}

impl<'a, M> Action<'a, M> {
    pub fn new(icon: Icon, label: &'a str, keys: &'a str, on_press: Option<M>) -> Self {
        Action {
            icon,
            label,
            keys,
            on_press,
            on: false,
            chosen: false,
        }
    }
    pub fn on(mut self, on: bool) -> Self {
        self.on = on;
        self
    }
    pub fn chosen(mut self, chosen: bool) -> Self {
        self.chosen = chosen;
        self
    }
}

/// `label` with its shortcut as the visible tooltip above `content` (below it in the top bar).
/// None for a `familiar` glyph (close, back, play, previous / next, zoom: `tooltip::familiar`).
fn named<'a, M: 'a>(
    icon: Option<Icon>,
    content: impl Into<Element<'a, M>>,
    label: &'a str,
    keys: &'a str,
    side: Position,
) -> Element<'a, M> {
    if icon.is_some_and(tooltip::familiar) {
        return tooltip::tip(content, label, side);
    }
    let why = match keys.is_empty() {
        true => Why::Icon,
        false => Why::Keys(keys),
    };
    tooltip::hint(content, label, why, side)
}

/// A round 34 px icon button of the toolbar (16 px glyph): quiet at rest (`text_sub`), the
/// `hover` wash under the cursor, the 2 px inset edge while pressed (`icon_button`'s rule).
pub fn action<'a, M: Clone + 'a>(a: Action<'a, M>) -> Element<'a, M> {
    round(a, Some(Position::Top))
}

/// [`action`] with no tooltip: for a control everyone knows (a close ×, zoom ±, play / pause;
/// owner 2026-12-07: "don't over-exaggerate").
pub fn bare<'a, M: Clone + 'a>(a: Action<'a, M>) -> Element<'a, M> {
    round(a, None)
}

/// [`action`] at the film bar's size (`player::BUTTON` 40, a 20 px glyph), brighter at rest: over a
/// film the quiet grey is lost.
pub fn large<'a, M: Clone + 'a>(a: Action<'a, M>) -> Element<'a, M> {
    sized(a, Some(Position::Top), LARGE)
}

fn round<'a, M: Clone + 'a>(a: Action<'a, M>, side: Option<Position>) -> Element<'a, M> {
    sized(a, side, SMALL)
}

/// A round button's side, its glyph, and whether it is bright at rest.
#[derive(Clone, Copy)]
struct Sized(f32, f32, bool);

const SMALL: Sized = Sized(size::ICON_BUTTON, size::ICON, false);
const LARGE: Sized = Sized(pt::BUTTON, pt::GLYPH, true);

fn sized<'a, M: Clone + 'a>(
    a: Action<'a, M>,
    side: Option<Position>,
    Sized(edge, px, bright): Sized,
) -> Element<'a, M> {
    let live = a.on_press.is_some();
    let (on, chosen) = (a.on, a.chosen);
    let edge = len(edge);
    let corner = edge / 2.0;
    let face: Element<'a, M> = match (on && live, filled(a.icon)) {
        (true, true) => glyph_filled(a.icon, px),
        _ => icon::icon(a.icon, px).into(),
    };
    let b = button(container(face).center(Fill))
        .width(edge)
        .height(edge)
        .padding(0)
        .style(move |_, status| {
            let rest = match () {
                _ if !live => faded(c().text_muted, 0.6),
                _ if on || chosen => c().accent,
                _ if bright => c().text,
                _ => c().text_sub,
            };
            let status = if live { status } else { button::Status::Active };
            let mut s = quiet_style(chosen && live, false, corner, rest, status);
            if on && live {
                s.text_color = c().accent;
            }
            s
        });
    let stop = focus::press(b, corner, a.on_press).glyph(a.icon.glyph(), len(px), c().accent);
    match side {
        Some(side) => named(Some(a.icon), stop, a.label, a.keys, side),
        None => stop.into(),
    }
}

/// "Back `secs` s" or "forward `secs` s" on the film bar: a round arrow with the figure in it, so
/// the button says how far it goes. Never mirrored (the timeline is not).
pub fn jump<'a, M: Clone + 'a>(
    forward: bool,
    secs: u8,
    label: &'a str,
    keys: &'a str,
    on_press: Option<M>,
) -> Element<'a, M> {
    let live = on_press.is_some();
    let edge = len(pt::BUTTON);
    let corner = edge / 2.0;
    let arrow = match forward {
        true => Icon::RotateCw,
        false => Icon::RotateCcw,
    };
    let figure = iced::widget::text(secs.to_string())
        .size(len(pt::JUMP_FIGURE))
        .font(text::font(Role::ROW_TITLE))
        .line_height(1.0);
    // (the arrow's circle sits a hair under the glyph box's middle)
    let figure = container(figure).center(Fill).padding(iced::Padding {
        top: len(1.0),
        ..iced::Padding::ZERO
    });
    let face = iced::widget::stack![
        container(icon::icon(arrow, pt::JUMP_GLYPH)).center(Fill),
        figure
    ];
    let b = button(face)
        .width(edge)
        .height(edge)
        .padding(0)
        .style(move |_, status| {
            let rest = match live {
                true => c().text,
                false => faded(c().text_muted, 0.6),
            };
            let status = if live { status } else { button::Status::Active };
            quiet_style(false, false, corner, rest, status)
        });
    named(
        None,
        focus::press(b, corner, on_press),
        label,
        keys,
        Position::Top,
    )
}

/// Glyphs the icon font has no form for, drawn on Lucide's 24 grid: the canvas designs'
/// filled skip marks (⏮ ⏭), the queue's `≡` and the current row's ▶.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Drawn {
    SkipBack,
    SkipForward,
    Lines,
    Play,
}

/// `shape` `px` square in `ink`.
pub fn drawn<'a, M: 'a>(shape: Drawn, px: f32, ink: iced::Color) -> Element<'a, M> {
    iced::widget::canvas(DrawnGlyph(shape, ink))
        .width(len(px))
        .height(len(px))
        .into()
}

struct DrawnGlyph(Drawn, iced::Color);

impl<M> iced::widget::canvas::Program<M> for DrawnGlyph {
    type State = ();

    fn draw(
        &self,
        _: &(),
        renderer: &iced::Renderer,
        _: &iced::Theme,
        bounds: iced::Rectangle,
        _: iced::mouse::Cursor,
    ) -> Vec<iced::widget::canvas::Geometry> {
        use iced::Point;
        use iced::widget::canvas::{Frame, LineCap, LineJoin, Path, Stroke};
        let mut frame = Frame::new(renderer, bounds.size());
        let k = bounds.width / 24.0;
        let p = |x: f32, y: f32| Point::new(x * k, y * k);
        let ink = self.1;
        let round = |w: f32| {
            Stroke::default()
                .with_width(w * k)
                .with_color(ink)
                .with_line_cap(LineCap::Round)
                .with_line_join(LineJoin::Round)
        };
        let triangle = |a: Point, b: Point, c: Point| {
            Path::new(|path| {
                path.move_to(a);
                path.line_to(b);
                path.line_to(c);
                path.close();
            })
        };
        match self.0 {
            // lucide "skip-back" / "skip-forward", the triangle filled
            Drawn::SkipBack | Drawn::SkipForward => {
                let back = self.0 == Drawn::SkipBack;
                let x = |v: f32| if back { v } else { 24.0 - v };
                let t = triangle(p(x(19.0), 20.0), p(x(9.0), 12.0), p(x(19.0), 4.0));
                frame.fill(&t, ink);
                frame.stroke(&t, round(2.0));
                frame.stroke(&Path::line(p(x(5.0), 19.0), p(x(5.0), 5.0)), round(2.0));
            }
            // three lines (lucide "menu")
            Drawn::Lines => {
                for y in [6.0, 12.0, 18.0] {
                    frame.stroke(&Path::line(p(4.0, y), p(20.0, y)), round(2.0));
                }
            }
            Drawn::Play => {
                let t = triangle(p(6.0, 4.0), p(20.0, 12.0), p(6.0, 20.0));
                frame.fill(&t, ink);
                frame.stroke(&t, round(1.5));
            }
        }
        vec![frame.into_geometry()]
    }
}

/// [`action`] with a [`Drawn`] glyph: the same round 34 px quiet button, tooltip and focus.
pub fn drawn_action<'a, M: Clone + 'a>(
    shape: Drawn,
    label: &'a str,
    keys: &'a str,
    on_press: Option<M>,
) -> Element<'a, M> {
    let live = on_press.is_some();
    let edge = len(size::ICON_BUTTON);
    let corner = edge / 2.0;
    let ink = match live {
        true => c().text_sub,
        false => faded(c().text_muted, 0.6),
    };
    let b = button(container(drawn::<M>(shape, size::ICON, ink)).center(Fill))
        .width(edge)
        .height(edge)
        .padding(0)
        .style(move |_, status| {
            let status = if live { status } else { button::Status::Active };
            quiet_style(false, false, corner, ink, status)
        });
    let stop = focus::press(b, corner, on_press);
    // (the drawn skip marks and play are previous / next / play: familiar)
    let familiar = match shape {
        Drawn::SkipBack => Some(Icon::SkipBack),
        Drawn::SkipForward => Some(Icon::SkipForward),
        Drawn::Play => Some(Icon::Play),
        Drawn::Lines => None,
    };
    named(familiar, stop, label, keys, Position::Top)
}

/// Lucide is outline only (spec §12 gap 3): the heart and the star have a filled form, drawn.
pub fn filled(icon: Icon) -> bool {
    matches!(icon, Icon::Heart | Icon::Star)
}

/// The heart or the star (`filled`) drawn filled in `accent`, `px` square on Lucide's 24 grid
/// (the outline's 2 px stroke kept round it, so it has the outline glyph's size).
pub fn glyph_filled<'a, M: 'a>(icon: Icon, px: f32) -> Element<'a, M> {
    iced::widget::canvas(Filled(icon))
        .width(len(px))
        .height(len(px))
        .into()
}

struct Filled(Icon);

impl<M> iced::widget::canvas::Program<M> for Filled {
    type State = ();

    fn draw(
        &self,
        _: &(),
        renderer: &iced::Renderer,
        _: &iced::Theme,
        bounds: iced::Rectangle,
        _: iced::mouse::Cursor,
    ) -> Vec<iced::widget::canvas::Geometry> {
        use iced::Point;
        use iced::widget::canvas::{Frame, LineJoin, Path, Stroke};
        let mut frame = Frame::new(renderer, bounds.size());
        let k = bounds.width / 24.0;
        let p = |x: f32, y: f32| Point::new(x * k, y * k);
        let path = match self.0 {
            // lucide "heart", its arcs as cubic quarter circles
            Icon::Heart => Path::new(|b| {
                b.move_to(p(19.0, 14.0));
                b.bezier_curve_to(p(20.49, 12.54), p(22.0, 10.79), p(22.0, 8.5));
                b.bezier_curve_to(p(22.0, 5.46), p(19.54, 3.0), p(16.5, 3.0));
                b.bezier_curve_to(p(14.74, 3.0), p(13.5, 3.5), p(12.0, 5.0));
                b.bezier_curve_to(p(10.5, 3.5), p(9.26, 3.0), p(7.5, 3.0));
                b.bezier_curve_to(p(4.46, 3.0), p(2.0, 5.46), p(2.0, 8.5));
                b.bezier_curve_to(p(2.0, 10.8), p(3.5, 12.55), p(5.0, 14.0));
                b.line_to(p(12.0, 21.0));
                b.close();
            }),
            // lucide "star": five points round (12, 12.6)
            _ => Path::new(|b| {
                let (cx, cy, outer, inner) = (12.0_f32, 12.6_f32, 10.3_f32, 4.4_f32);
                for i in 0..10 {
                    let r = if i % 2 == 0 { outer } else { inner };
                    let a = (-90.0 + 36.0 * i as f32).to_radians();
                    let at = p(cx + r * a.cos(), cy + r * a.sin());
                    match i {
                        0 => b.move_to(at),
                        _ => b.line_to(at),
                    }
                }
                b.close();
            }),
        };
        let ink = c().accent;
        frame.fill(&path, ink);
        frame.stroke(
            &path,
            Stroke::default()
                .with_width(2.0 * k)
                .with_color(ink)
                .with_line_join(LineJoin::Round),
        );
        vec![frame.into_geometry()]
    }
}

/// The photo fitted whole on the stage (letterboxed, never cropped), `image` px big in a
/// `room` px window, with the scrims over the PHOTO only (§9.1: they quiet the media under the
/// chrome; over the stage beside it they would only grey the canvas).
pub fn fitted<'a, M: 'a>(
    stage: media::Stage,
    photo: iced::widget::image::Handle,
    image: iced::Size,
    room: iced::Size,
    scrims: bool,
) -> Element<'a, M> {
    let z = (room.width / image.width).min(room.height / image.height);
    let (w, h) = ((image.width * z).round(), (image.height * z).round());
    let pic = container(media::scrims(media::cover(photo), scrims, scrims))
        .width(w)
        .height(h);
    media::stage(stage, pic)
}

/// A group of the toolbar: its `action`s in reading order (no surface of its own: the toolbar
/// is ONE chrome surface, its groups parted by dividers; owner 2026-12-07, again 2026-12-13).
pub fn segment<'a, M: 'a>(items: Vec<Element<'a, M>>) -> Vec<Element<'a, M>> {
    items
}

/// The toolbar: its groups (`segment`s) on ONE chrome bar (`chrome::bar`: 44 px, a capsule, the
/// same face as the title pill and the round buttons), parted by dividers. A group with no
/// button is not drawn. The groups' order mirrors in RTL.
pub fn toolbar<'a, M: 'a>(segments: Vec<Vec<Element<'a, M>>>) -> Element<'a, M> {
    chrome::bar(segments)
}

/// A mono figure in the toolbar (the zoom readout `100%`, `—` while decoding): 44 px wide
/// (wider for a longer figure), the button's height; it opens the zoom menu.
pub fn readout<'a, M: Clone + 'a>(
    figure: String,
    label: &'a str,
    on_press: Option<M>,
) -> Element<'a, M> {
    let live = on_press.is_some();
    let px = text::size(Role::FIGURE);
    let w = (text::width(&figure, px, text::font(Role::FIGURE)) + len(16.0))
        .max(len(44.0))
        .ceil();
    let corner = len(radius::CONTROL);
    // no colour of its own: the figure takes the button's
    let figure = iced::widget::text(figure)
        .size(px)
        .font(text::font(Role::FIGURE))
        .wrapping(iced::widget::text::Wrapping::None);
    let b = button(container(figure).center(Fill))
        .width(w)
        .height(len(size::ICON_BUTTON))
        .padding(0)
        .style(move |_, status| {
            let rest = match live {
                true => c().text,
                false => faded(c().text_muted, 0.6),
            };
            let status = if live { status } else { button::Status::Active };
            quiet_style(false, false, corner, rest, status)
        });
    named(
        None,
        focus::press(b, corner, on_press),
        label,
        "",
        Position::Top,
    )
}

/// The edge button for the previous (`forward: false`) or next item: a round chrome surface
/// (`chrome::HEIGHT` 44, Liquid Glass), a 20 px chevron. In RTL the next item is on the left
/// (`Icon::directed`, §6.1): put `nav(false, ..)` first in a `dir::row`. No tooltip: everyone
/// knows a chevron (owner 2026-12-07: "don't over-exaggerate"); `label` and `keys` stay for the
/// screen reader iced does not have yet.
pub fn nav<'a, M: Clone + 'a>(
    forward: bool,
    label: &'a str,
    keys: &'a str,
    on_press: Option<M>,
) -> Element<'a, M> {
    let _ = (label, keys);
    let glyph = match forward {
        true => Icon::ChevronRight,
        false => Icon::ChevronLeft,
    }
    .directed();
    round_on_glass(glyph, m::ICON_PRIMARY, on_press, false, chrome::round, None)
}

/// The ✕ of a picture's corner (the floating video widget): the edge buttons' own face (`nav`:
/// a round chrome surface, a 20 px white glyph) with a close glyph. No tooltip (owner, 2026-12-15).
pub fn close_on_glass<'a, M: Clone + 'a>(on_press: Option<M>) -> Element<'a, M> {
    round_on_glass(
        Icon::Close,
        m::ICON_PRIMARY,
        on_press,
        false,
        chrome::round,
        Some(super::float_player::CLOSE_ID),
    )
}

/// A round chrome button of the media top bar (back): the same round chrome surface as the edge
/// buttons, a 16 px white glyph. No tooltip (a back arrow needs none).
pub fn glass<'a, M: Clone + 'a>(a: Action<'a, M>) -> Element<'a, M> {
    round_on_glass(a.icon, size::ICON, a.on_press, a.on, chrome::round, None)
}

/// A `chrome::HEIGHT` round button on its own round chrome surface: the glyph white (`accent`
/// while `on`, faded while it has no action), the chrome's hover wash under the cursor.
fn round_on_glass<'a, M: Clone + 'a>(
    glyph: Icon,
    glyph_px: f32,
    on_press: Option<M>,
    on: bool,
    on_face: fn(Element<'a, M>) -> Element<'a, M>,
    id: Option<&'static str>,
) -> Element<'a, M> {
    let live = on_press.is_some();
    let edge = len(ck::HEIGHT);
    let b = button(container(icon::icon(glyph, glyph_px)).center(Fill))
        .width(edge)
        .height(edge)
        .padding(0)
        .style(move |_, status| on_glass_style(live, on, edge / 2.0, status));
    let mut stop =
        focus::press(b, edge / 2.0, on_press).glyph(glyph.glyph(), len(glyph_px), c().accent);
    if let Some(id) = id {
        stop = stop.id(id);
    }
    on_face(stop.into())
}

/// A button's face on the chrome surface: no fill at rest (the glass shows), the theme's hover
/// wash under the cursor, the theme's text colour (`accent` while `on`): the glass face follows
/// the theme, so do its labels.
fn on_glass_style(live: bool, on: bool, corner: f32, status: button::Status) -> button::Style {
    let hot = live && matches!(status, button::Status::Hovered | button::Status::Pressed);
    let ink = match () {
        _ if !live => faded(c().text_muted, 0.6),
        _ if on => c().accent,
        _ => c().text,
    };
    button::Style {
        background: hot.then(|| c().hover.into()),
        text_color: ink,
        border: Border::default().rounded(corner),
        ..button::Style::default()
    }
}

/// The window's caption buttons (minimise, maximise, close) on one chrome bar: a media window
/// draws its own title bar. Close takes `CLOSE_HOVER` under the cursor.
pub fn captions<'a, M: Clone + 'a>(
    labels: [&'a str; 3],
    on_press: [Option<M>; 3],
) -> Element<'a, M> {
    let glyphs = [Icon::Minimise, Icon::Maximise, Icon::Close];
    let edge = len(size::ICON_BUTTON);
    let buttons = glyphs
        .into_iter()
        .zip(labels)
        .zip(on_press)
        .enumerate()
        .map(|(i, ((glyph, label), press))| {
            let live = press.is_some();
            let close = i == 2;
            let b = button(container(icon::icon(glyph, size::ICON_SMALL)).center(Fill))
                .width(edge)
                .height(edge)
                .padding(0)
                .style(move |_, status| {
                    let hot =
                        live && matches!(status, button::Status::Hovered | button::Status::Pressed);
                    let mut s = on_glass_style(live, false, edge / 2.0, button::Status::Active);
                    s.background = match (hot, close) {
                        (true, true) => Some(super::fade::apply(fixed::CLOSE_HOVER).into()),
                        (true, false) => Some(c().hover.into()),
                        _ => None,
                    };
                    s
                });
            named(
                Some(glyph),
                focus::press(b, edge / 2.0, press),
                label,
                "",
                Position::Bottom,
            )
        })
        .collect::<Vec<_>>();
    chrome::bar(vec![buttons])
}

/// The title pill on a chrome bar (§9.3): the file name (its own direction, ellipsised in the
/// middle past `room` px) and the position in its folder (`3 / 128`, mono, never mirrored).
pub fn title<'a, M: 'a>(name: &str, position: Option<(usize, usize)>, room: f32) -> Element<'a, M> {
    title_tagged(name, position, room, None)
}

/// [`title`] with a tag after the position (the Viewer's "Transparent", owner 2026-12-15): a thin
/// divider, a 12 px checker icon and the word in the position's size, a little brighter. Same
/// pill; `None` is exactly [`title`] (no divider, no change of layout).
pub fn title_tagged<'a, M: 'a>(
    name: &str,
    position: Option<(usize, usize)>,
    room: f32,
    tag: Option<&'a str>,
) -> Element<'a, M> {
    let font = text::font(Role::ROW_TITLE);
    let shown = text::cut_middle(name, text::size(Role::ROW_TITLE), font, room);
    let mut line = vec![
        text::own(Role::ROW_TITLE, shown)
            .color(c().text)
            .wrapping(iced::widget::text::Wrapping::None)
            .into(),
    ];
    if let Some((at, of)) = position {
        line.push(
            text::own(Role::FIGURE, format!("{at} / {of}"))
                .color(c().text_sub)
                .wrapping(iced::widget::text::Wrapping::None)
                .into(),
        );
    }
    if let Some(tag) = tag {
        line.push(tag_divider());
        line.push(
            dir::row([
                checker_icon(),
                text::own(Role::FIGURE, tag)
                    .color(tag_tone())
                    .wrapping(iced::widget::text::Wrapping::None)
                    .into(),
            ])
            .spacing(len(6.0))
            .align_y(Center)
            .into(),
        );
    }
    chrome::text_bar(dir::row(line).spacing(len(10.0)).align_y(Center))
}

/// The tag's tone: between the position's and the name's.
fn tag_tone() -> iced::Color {
    let (a, b) = (c().text_sub, c().text);
    iced::Color {
        r: (a.r + b.r) / 2.0,
        g: (a.g + b.g) / 2.0,
        b: (a.b + b.b) / 2.0,
        a: (a.a + b.a) / 2.0,
    }
}

/// The 1 px divider, 16 px tall, white at 14 %.
fn tag_divider<'a, M: 'a>() -> Element<'a, M> {
    container(Space::new())
        .width(1)
        .height(len(16.0))
        .style(|_| container::Style::default().background(fixed::TAG_DIVIDER))
        .into()
}

/// A 12 px rounded two-by-two checker.
fn checker_icon<'a, M: 'a>() -> Element<'a, M> {
    let tone = tag_tone();
    let square = move |on: bool| -> Element<'a, M> {
        container(Space::new())
            .width(len(6.0))
            .height(len(6.0))
            .style(move |_| {
                container::Style::default().background(iced::Color {
                    a: tone.a * if on { 0.9 } else { 0.3 },
                    ..tone
                })
            })
            .into()
    };
    container(iced::widget::column![
        dir::row([square(true), square(false)]),
        dir::row([square(false), square(true)]),
    ])
    .width(len(12.0))
    .height(len(12.0))
    .clip(true)
    .style(|_| container::Style {
        border: iced::Border::default().rounded(len(3.0)),
        ..container::Style::default()
    })
    .into()
}

/// The media window's top bar (§10.2, no band): `start` (back, the title) at the start edge,
/// `end` (the captions) at the end, each a chrome surface `EDGE` in from the window's edges.
pub fn top_bar<'a, M: 'a>(start: Vec<Element<'a, M>>, end: Vec<Element<'a, M>>) -> Element<'a, M> {
    let gap = len(widget_e::WIDGET_GAP);
    let mut items = start;
    items.push(Space::new().width(Fill).into());
    items.extend(end);
    container(dir::row(items).spacing(gap).align_y(Center).width(Fill))
        .height(len(v::TOP_BAR))
        .padding([len(v::EDGE), len(v::EDGE)])
        .width(Fill)
        .into()
}

/// `toolbar` at the bottom centre of the window, `EDGE` above its bottom edge.
pub fn bottom<'a, M: 'a>(toolbar: impl Into<Element<'a, M>>) -> Element<'a, M> {
    container(toolbar)
        .center_x(Fill)
        .align_bottom(Fill)
        .padding(iced::Padding::ZERO.bottom(len(v::EDGE)))
        .into()
}

/// The previous / next edge buttons at the window's sides (vertically centred, `EDGE` in):
/// previous at the start, next at the end (the left in RTL). `None` hides one (a single file).
pub fn sides<'a, M: 'a>(
    previous: Option<Element<'a, M>>,
    next: Option<Element<'a, M>>,
) -> Element<'a, M> {
    let hole = || -> Element<'a, M> {
        Space::new()
            .width(len(ck::HEIGHT))
            .height(len(ck::HEIGHT))
            .into()
    };
    let items = vec![
        previous.unwrap_or_else(hole),
        Space::new().width(Fill).into(),
        next.unwrap_or_else(hole),
    ];
    container(dir::row(items).align_y(Center).width(Fill))
        .center_y(Fill)
        .padding([0.0, len(v::EDGE)])
        .width(Fill)
        .into()
}

/// The minimap of a zoomed image (bottom end corner, `EDGE` in): the whole image fitted on a
/// chrome surface `width` wide (`PAD` round it, its corners following the surface's), the part
/// in view outlined in `accent` and the rest dimmed with `GLASS`. `view` is the visible part in
/// image-relative coordinates (0..1). Never mirrored (content).
pub fn minimap<'a, M: 'a>(
    image: iced::widget::image::Handle,
    aspect: f32,
    width: f32,
    view: iced::Rectangle,
) -> Element<'a, M> {
    let (w, h) = (len(width), (len(width) / aspect).round());
    let inner = (half(ck::RADIUS) - len(ck::PAD)).max(0.0);
    let pic = iced::widget::image(image)
        .opacity(super::fade::alpha())
        .width(w)
        .height(h)
        .border_radius(inner)
        .content_fit(iced::ContentFit::Fill);
    let mark = iced::widget::canvas(InView(view, inner)).width(w).height(h);
    chrome::surface(container(media::clip(iced::widget::stack![pic, mark])).padding(len(ck::PAD)))
}

/// The part in view (image-relative) and the picture's corner radius.
struct InView(iced::Rectangle, f32);

impl<M> iced::widget::canvas::Program<M> for InView {
    type State = ();

    fn draw(
        &self,
        _: &(),
        renderer: &iced::Renderer,
        _: &iced::Theme,
        bounds: iced::Rectangle,
        _: iced::mouse::Cursor,
    ) -> Vec<iced::widget::canvas::Geometry> {
        use iced::Point;
        use iced::widget::canvas::{Fill as Paint, Frame, Path, Stroke, fill};
        let mut frame = Frame::new(renderer, bounds.size());
        let (bw, bh) = (bounds.width, bounds.height);
        let r = iced::Rectangle {
            x: self.0.x * bw,
            y: self.0.y * bh,
            width: self.0.width * bw,
            height: self.0.height * bh,
        };
        // (drawn inside the chrome's `fade` scope: at its opacity)
        let dim = super::fade::apply(super::themes::glass().scale_alpha(0.7));
        // the picture's rounded face less the part in view (even-odd: the hole stays clear)
        let veil = Path::new(|b| {
            b.rounded_rectangle(Point::ORIGIN, bounds.size(), self.1.into());
            b.rectangle(r.position(), r.size());
        });
        frame.fill(
            &veil,
            Paint {
                style: iced::widget::canvas::Style::Solid(dim),
                rule: fill::Rule::EvenOdd,
            },
        );
        frame.stroke(
            &Path::rectangle(r.position(), r.size()),
            Stroke::default()
                .with_width(len(1.5))
                .with_color(c().accent),
        );
        vec![frame.into_geometry()]
    }
}
