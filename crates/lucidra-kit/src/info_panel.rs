// SPDX-License-Identifier: GPL-3.0-or-later
//! The info panel (`docs/design/components/info_panel.md`): everything known about the current
//! item on a floating card 380 wide at the window's end edge (the left in RTL), over the media
//! or docked beside it (the screen decides; the card is the same). A header (title, dock, close),
//! then sections of key / value rows under `SECTION` captions (in `text_sub`, spec §8.3),
//! the rating, tags and a histogram.
//!
//! Values that are numbers, paths, codecs and coordinates are mono and keep their own direction
//! (`text::own`), aligned to the start of the value column. The histogram is a measurement axis:
//! dark → light runs left → right in both directions.
use iced::widget::canvas::{self, Frame, Geometry, Path, Stroke};
use iced::widget::tooltip::Position;
use iced::widget::{Space, button, column, container};
use iced::{Border, Center, Element, Fill, Point, Rectangle, mouse};

use super::floating_toolbar::{Action, action, bare};
use super::icon::{self, Icon};
use super::scale::{half, len};
use super::themes::c;
use super::tokens::{Role, radius, settings, size, space, viewer as v};
use super::{dir, divider, focus, media, scroll, text, tooltip};

/// The panel's width (`slide_over::WIDTH`, not resizable in v1).
pub const WIDTH: f32 = super::slide_over::WIDTH;

/// The panel: `title` and its close button, then `body` (sections) in a scroll area. Fills its
/// height; the caller insets it (`viewer::EDGE` from the edges). On a floating card (outside the
/// media; over the media use [`over_media`]). (Its dock button is gone: the owner removed the
/// docked mode, 2026-12-07.)
pub fn panel<'a, M: Clone + 'a>(
    title: &'a str,
    close: Action<'a, M>,
    body: Vec<Element<'a, M>>,
) -> Element<'a, M> {
    media::card(content(title, close, body))
        .width(len(WIDTH))
        .height(Fill)
        .into()
}

/// [`panel`] floating over the media: the same content on the chrome surface (Liquid Glass,
/// `chrome::surface`: the one floating widget over media). Build it in `media::chrome_dark`.
pub fn over_media<'a, M: Clone + 'a>(
    title: &'a str,
    close: Action<'a, M>,
    body: Vec<Element<'a, M>>,
) -> Element<'a, M> {
    super::chrome::surface(
        container(content(title, close, body))
            .width(len(WIDTH))
            .height(Fill),
    )
}

/// [`over_media`] with `head` (the expanded player's `Up next · Info` tabs) in the title's place
/// and the body as one element (a list that scrolls itself); `width` wide (the player's 340).
pub fn over_media_with<'a, M: Clone + 'a>(
    head: Element<'a, M>,
    close: Action<'a, M>,
    body: Element<'a, M>,
    width: f32,
) -> Element<'a, M> {
    let column = column![header(head, close), divider::divider(), body]
        .width(Fill)
        .height(Fill);
    super::chrome::surface(container(column).width(len(width)).height(Fill))
}

fn header<'a, M: Clone + 'a>(title: Element<'a, M>, close: Action<'a, M>) -> Element<'a, M> {
    container(
        dir::row(vec![
            title,
            Space::new().width(Fill).into(),
            // (no tooltip on a close ×: everyone knows it, owner 2026-12-07)
            bare(close),
        ])
        .spacing(len(2.0))
        .align_y(Center)
        .width(Fill),
    )
    .height(len(size::HEADER + 8.0))
    .center_y(len(size::HEADER + 8.0))
    .padding(dir::pad(iced::Padding {
        top: 0.0,
        bottom: 0.0,
        left: len(space::PANEL + 4.0),
        right: len(space::PANEL - 4.0),
    }))
    .into()
}

fn content<'a, M: Clone + 'a>(
    title: &'a str,
    close: Action<'a, M>,
    body: Vec<Element<'a, M>>,
) -> Element<'a, M> {
    let head = container(
        dir::row(vec![
            text::text(Role::PAGE_TITLE, title).into(),
            Space::new().width(Fill).into(),
            // (no tooltip on a close ×: everyone knows it, owner 2026-12-07)
            bare(close),
        ])
        .spacing(len(2.0))
        .align_y(Center)
        .width(Fill),
    )
    .height(len(size::HEADER + 8.0))
    .center_y(len(size::HEADER + 8.0))
    .padding(dir::pad(iced::Padding {
        top: 0.0,
        bottom: 0.0,
        left: len(space::PANEL + 4.0),
        right: len(space::PANEL - 4.0),
    }));
    let body = column(body)
        .spacing(len(settings::SECTION_GAP))
        .padding([len(space::PANEL + 2.0), len(space::PANEL + 4.0)])
        .width(Fill);
    column![head, divider::divider(), scroll::scroll(body).height(Fill)]
        .width(Fill)
        .height(Fill)
        .into()
}

/// The item's name (its own direction, `CARD_HEADING`), ellipsised in the middle past the
/// panel's room, with an optional rename button at the end.
pub fn name<'a, M: Clone + 'a>(name: &str, rename: Option<Action<'a, M>>) -> Element<'a, M> {
    let room = len(WIDTH - 2.0 * (space::PANEL + 4.0) - size::ICON_BUTTON - 8.0);
    let font = text::font(Role::CARD_HEADING);
    let shown = text::cut_middle(name, text::size(Role::CARD_HEADING), font, room);
    let mut items = vec![
        container(
            text::own(Role::CARD_HEADING, shown).wrapping(iced::widget::text::Wrapping::None),
        )
        .width(Fill)
        .align_x(dir::start())
        .into(),
    ];
    if let Some(r) = rename {
        items.push(action(r));
    }
    dir::row(items).align_y(Center).width(Fill).into()
}

/// A section: its caption (upper case, `text_sub`) and its rows.
pub fn section<'a, M: 'a>(caption: &'a str, rows: Vec<Element<'a, M>>) -> Element<'a, M> {
    let head = container(text::text(Role::SECTION, caption).color(c().text_sub))
        .width(Fill)
        .align_x(dir::start())
        .padding(iced::Padding::ZERO.bottom(len(4.0)));
    let mut list = column![head].width(Fill);
    for r in rows {
        list = list.push(r);
    }
    list.into()
}

/// A key / value row: the key (`META`, `text_sub`) in a 96 px column, the value after it.
pub fn row<'a, M: 'a>(key: &'a str, value: impl Into<Element<'a, M>>) -> Element<'a, M> {
    dir::row(vec![
        container(text::text(Role::META, key).color(c().text_sub))
            .width(len(v::KEY_W))
            .align_x(dir::start())
            .into(),
        container(value).width(Fill).align_x(dir::start()).into(),
    ])
    .spacing(len(8.0))
    .align_y(Center)
    .padding([len(v::ROW_PAD_Y), 0.0])
    .width(Fill)
    .into()
}

/// A value: `ROW_TITLE`, its own direction; `mono` for numbers, sizes, paths and codecs
/// (Western digits, never mirrored, spec §6.2).
pub fn value<'a, M: 'a>(s: impl Into<String>, mono: bool) -> Element<'a, M> {
    let mut t = text::own(Role::ROW_TITLE, s.into());
    if mono {
        t = t
            .font(text::mono(iced::font::Weight::Normal))
            .size(text::size(Role::ROW_TITLE) - half(0.5));
    }
    t.into()
}

/// A path cut in the middle to the value column (`D:/Photos/…/IMG_2041.HEIC`), mono, with its
/// copy button after it.
pub fn path<'a, M: Clone + 'a>(path: &str, copy: Action<'a, M>) -> Element<'a, M> {
    let px = text::size(Role::ROW_TITLE) - half(0.5);
    let font = text::mono(iced::font::Weight::Normal);
    let room = len(WIDTH - 2.0 * (space::PANEL + 4.0) - v::KEY_W - 8.0 - 28.0 - 6.0);
    let shown = text::cut_middle(path, px, font, room);
    dir::row(vec![
        container(text::own(Role::ROW_TITLE, shown).font(font).size(px))
            .width(Fill)
            .align_x(dir::start())
            .into(),
        small(copy),
    ])
    .spacing(len(6.0))
    .align_y(Center)
    .width(Fill)
    .into()
}

/// A 28 px quiet round button (copy, a tag's remove).
fn small<'a, M: Clone + 'a>(a: Action<'a, M>) -> Element<'a, M> {
    let edge = len(28.0);
    let live = a.on_press.is_some();
    let b = button(container(icon::icon(a.icon, size::ICON_SMALL)).center(Fill))
        .width(edge)
        .height(edge)
        .padding(0)
        .style(move |_, status| {
            super::icon_button::quiet_style(
                false,
                false,
                edge / 2.0,
                match live {
                    true => c().text_sub,
                    false => c().text_muted,
                },
                status,
            )
        });
    tooltip::hint_for(
        a.icon,
        focus::press(b, edge / 2.0, a.on_press),
        a.label,
        tooltip::Why::Icon,
        Position::Top,
    )
}

/// The rating (0–5 stars, a radio group: each star a stop) and the favourite toggle after it.
/// A set star and the favourite on are drawn filled in `accent` (`floating_toolbar::
/// glyph_filled`, spec §12 gap 3), the rest as outlines in `text_sub`.
pub fn rating<'a, M: Clone + 'a>(
    stars: u8,
    labels: [&'a str; 5],
    on_star: impl Fn(u8) -> Option<M>,
    favourite: Action<'a, M>,
) -> Element<'a, M> {
    let edge = len(28.0);
    let mut items: Vec<Element<'a, M>> = (1..=5u8)
        .map(|n| {
            let set = n <= stars;
            let press = on_star(n);
            let face: Element<'a, M> = match set {
                true => super::floating_toolbar::glyph_filled(Icon::Star, size::ICON),
                false => icon::icon(Icon::Star, size::ICON).into(),
            };
            let b = button(container(face).center(Fill))
                .width(edge)
                .height(edge)
                .padding(0)
                .style(move |_, status| {
                    super::icon_button::quiet_style(false, false, edge / 2.0, c().text_sub, status)
                });
            tooltip::hint(
                focus::press(b, edge / 2.0, press),
                labels[usize::from(n - 1)],
                tooltip::Why::Keys(["1", "2", "3", "4", "5"][usize::from(n - 1)]),
                Position::Top,
            )
        })
        .collect();
    items.push(Space::new().width(Fill).into());
    items.push(action(favourite));
    dir::row(items)
        .spacing(0)
        .align_y(Center)
        .width(Fill)
        .into()
}

/// A tag or an album on the item: a round pill (`hover` fill, `divider` edge) with its remove
/// button.
pub fn tag<'a, M: Clone + 'a>(label: &'a str, remove: Option<Action<'a, M>>) -> Element<'a, M> {
    let mut items: Vec<Element<'a, M>> = vec![
        text::own(Role::CONTROL, label)
            .wrapping(iced::widget::text::Wrapping::None)
            .into(),
    ];
    let pad = match remove {
        Some(r) => {
            let edge = len(20.0);
            let b = button(container(icon::icon(r.icon, 12.0)).center(Fill))
                .width(edge)
                .height(edge)
                .padding(0)
                .style(move |_, status| {
                    super::icon_button::quiet_style(false, false, edge / 2.0, c().text_sub, status)
                });
            items.push(tooltip::hint_for(
                r.icon,
                focus::press(b, edge / 2.0, r.on_press),
                r.label,
                tooltip::Why::Icon,
                Position::Top,
            ));
            dir::pad(iced::Padding {
                top: len(3.0),
                bottom: len(3.0),
                left: len(10.0),
                right: len(3.0),
            })
        }
        None => iced::Padding::from([len(5.0), len(10.0)]),
    };
    container(dir::row(items).spacing(len(4.0)).align_y(Center))
        .padding(pad)
        .style(|_| container::Style {
            background: Some(c().hover.into()),
            text_color: Some(c().text),
            border: Border::default()
                .rounded(half(radius::FULL))
                .width(len(1.0))
                .color(c().divider),
            ..container::Style::default()
        })
        .into()
}

/// The quiet "add" pill after the tags (`+ Tag`): no fill, a `divider` edge, `text_sub`.
pub fn add<'a, M: Clone + 'a>(
    label: &'a str,
    keys: &'a str,
    on_press: Option<M>,
) -> Element<'a, M> {
    let body = dir::row(vec![
        icon::icon(Icon::Plus, 12.0).into(),
        iced::widget::text(label)
            .size(text::size(Role::CONTROL))
            .font(text::font(Role::CONTROL))
            .wrapping(iced::widget::text::Wrapping::None)
            .into(),
    ])
    .spacing(len(4.0))
    .align_y(Center);
    let corner = len(26.0) / 2.0;
    let b = button(container(body).center_y(len(26.0)))
        .height(len(26.0))
        .padding([0.0, len(10.0)])
        .style(move |_, status| {
            let mut s = super::icon_button::quiet_style(false, false, corner, c().text_sub, status);
            s.border = s.border.width(len(1.0)).color(c().divider);
            s
        });
    let why = match keys.is_empty() {
        true => tooltip::Why::Icon,
        false => tooltip::Why::Keys(keys),
    };
    tooltip::hint(focus::press(b, corner, on_press), label, why, Position::Top)
}

/// Pills side by side (tags, albums), wrapping is the caller's (a row fits three or four).
pub fn pills<'a, M: 'a>(items: Vec<Element<'a, M>>) -> Element<'a, M> {
    dir::row(items).spacing(len(6.0)).align_y(Center).into()
}

/// An image's histogram: R, G and B (64 bins each, 0..1) and luminance.
#[derive(Debug, Clone, PartialEq)]
pub struct Histogram {
    pub r: Vec<f32>,
    pub g: Vec<f32>,
    pub b: Vec<f32>,
    pub luma: Vec<f32>,
}

impl Histogram {
    /// The bins of a histogram.
    pub const BINS: usize = 64;

    /// The histogram of RGBA pixels (alpha ignored; a fully transparent pixel is skipped),
    /// each channel scaled so the tallest bin of all four is 1, square-root compressed so a
    /// spike does not flatten the rest (what photo apps show).
    pub fn of_rgba(rgba: &[u8]) -> Histogram {
        let mut counts = [[0u32; Self::BINS]; 4];
        let bin = |v: u8| usize::from(v) * Self::BINS / 256;
        for p in rgba.as_chunks::<4>().0 {
            if p[3] == 0 {
                continue;
            }
            let l = (0.2126 * f32::from(p[0]) + 0.7152 * f32::from(p[1]) + 0.0722 * f32::from(p[2]))
                .round() as u8;
            for (ch, v) in [p[0], p[1], p[2], l].into_iter().enumerate() {
                counts[ch][bin(v)] += 1;
            }
        }
        let top = counts.iter().flatten().copied().max().unwrap_or(1).max(1) as f32;
        let scaled = |ch: usize| -> Vec<f32> {
            // a light 3-tap blur: a generated image's bins are spiky
            let raw: Vec<f32> = counts[ch]
                .iter()
                .map(|&n| (n as f32 / top).sqrt())
                .collect();
            (0..Self::BINS)
                .map(|i| {
                    let a = raw[i.saturating_sub(1)];
                    let b = raw[(i + 1).min(Self::BINS - 1)];
                    (a + 2.0 * raw[i] + b) / 4.0
                })
                .collect()
        };
        Histogram {
            r: scaled(0),
            g: scaled(1),
            b: scaled(2),
            luma: scaled(3),
        }
    }
}

/// The histogram card: 64 px high, full width, on `track`; R, G, B as filled areas at 35 %,
/// luminance as a line in `text_sub` at 60 %. `None`: the slow part is not ready, an empty
/// `track` block of the final size (no spinner).
pub fn histogram<'a, M: 'a>(h: Option<Histogram>) -> Element<'a, M> {
    let inner: Element<'a, M> = match h {
        Some(h) => canvas::Canvas::new(Bars(h)).width(Fill).height(Fill).into(),
        None => Space::new().width(Fill).height(Fill).into(),
    };
    // a measurement axis: the canvas draws left to right in both directions
    container(inner)
        .padding([len(6.0), len(8.0)])
        .width(Fill)
        .height(len(v::HISTOGRAM_H))
        .style(|_| container::Style {
            background: Some(c().track.into()),
            border: Border::default().rounded(half(radius::TRACK)),
            ..container::Style::default()
        })
        .into()
}

struct Bars(Histogram);

impl<M> canvas::Program<M> for Bars {
    type State = ();

    fn draw(
        &self,
        _: &(),
        renderer: &iced::Renderer,
        _: &iced::Theme,
        bounds: Rectangle,
        _: mouse::Cursor,
    ) -> Vec<Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        let (w, h) = (bounds.width, bounds.height);
        let at = |bins: &[f32], i: usize| {
            let x = w * i as f32 / (bins.len() - 1).max(1) as f32;
            Point::new(x, h - h * bins[i].clamp(0.0, 1.0))
        };
        let area = |bins: &[f32]| {
            Path::new(|p| {
                p.move_to(Point::new(0.0, h));
                for i in 0..bins.len() {
                    p.line_to(at(bins, i));
                }
                p.line_to(Point::new(w, h));
                p.close();
            })
        };
        let channels = [&self.0.r, &self.0.g, &self.0.b];
        for (bins, colour) in channels.into_iter().zip(v::HISTOGRAM_RGB) {
            frame.fill(&area(bins), colour.scale_alpha(v::HISTOGRAM_ALPHA));
        }
        let luma = &self.0.luma;
        let line = Path::new(|p| {
            p.move_to(at(luma, 0));
            for i in 1..luma.len() {
                p.line_to(at(luma, i));
            }
        });
        frame.stroke(
            &line,
            Stroke::default()
                .with_width(len(1.5))
                .with_color(c().text_sub.scale_alpha(v::HISTOGRAM_LUMA_ALPHA)),
        );
        vec![frame.into_geometry()]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_histogram_puts_each_channel_in_its_bins() {
        // half pure red, half mid grey
        let mut px = Vec::new();
        for i in 0..200 {
            px.extend_from_slice(if i % 2 == 0 {
                &[255, 0, 0, 255]
            } else {
                &[128, 128, 128, 255]
            });
        }
        let h = Histogram::of_rgba(&px);
        assert_eq!(h.r.len(), Histogram::BINS);
        assert!(h.r[63] > 0.3 && h.r[32] > 0.3, "{:?}", &h.r[30..]);
        assert!(h.g[0] > 0.3 && h.g[63] < 0.01);
        // transparent pixels are skipped
        let empty = Histogram::of_rgba(&[0, 0, 0, 0]);
        assert!(empty.r.iter().all(|&v| v == 0.0));
    }
}
