// SPDX-License-Identifier: GPL-3.0-or-later
//! The compare view (`docs/design/components/compare_view.md`): two or four images side by side
//! on the Viewer's stage, each pane with its `GLASS` label (letter, file name, resolution, size;
//! values that differ from pane A underlined in `accent`), the focused pane in `SELECT_RING`
//! (inset 4 px), and in Duplicates mode a Best chip. The panes split equally with a 2 px
//! divider (`media::card_edge`). Pane order mirrors in RTL (A on the right); the images and the
//! synced pan never do.
//!
//! The toolbar is a `floating_toolbar` body: `toolbar` builds the compare one (layout, sync,
//! zoom, swap; keep actions in Duplicates mode).
use iced::widget::image::Handle;
use iced::widget::{Space, column, container, stack};
use iced::{Border, Center, Element, Fill};

use super::floating_toolbar::{self as bar, Action};
use super::icon::{self, Icon};
use super::scale::{half, len};
use super::themes::{self, c};
use super::tokens::{Role, media as m, radius, viewer as v};
use super::{dir, media, text};

/// 2-up or 4-up.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Layout {
    Two,
    Four,
}

/// One pane: its image and label.
pub struct Pane<'a> {
    pub image: Handle,
    /// A–D.
    pub letter: char,
    pub name: &'a str,
    /// `4032 × 3024` and `3.1 MB` (mono, never translated).
    pub dimensions: &'a str,
    pub size: &'a str,
    /// The dimensions / the size differ from pane A's.
    pub differs: (bool, bool),
    pub focused: bool,
    /// Duplicates mode: the auto-picked best one (its chip's word, translated).
    pub best: Option<&'a str>,
    /// The pane's stage (`media::Stage::Theme` unless the user chose another).
    pub stage: media::Stage,
}

/// The panes in `layout` (2-up takes the first two, 4-up the first four), filling the window.
/// `top`: the room the window's top bar takes over the top panes (their labels sit below it).
pub fn panes<'a, M: 'a>(layout: Layout, top: f32, panes: Vec<Pane<'a>>) -> Element<'a, M> {
    let mut panes: Vec<Element<'a, M>> = (panes.into_iter().enumerate())
        .map(|(i, p)| {
            let above = match (layout, i) {
                (Layout::Four, 2..) => 0.0,
                _ => top,
            };
            pane(p, above)
        })
        .collect();
    match layout {
        Layout::Two => {
            panes.truncate(2);
            split(panes)
        }
        Layout::Four => {
            panes.truncate(4);
            let bottom = panes.split_off(2.min(panes.len()));
            column![split(panes), line(false), split(bottom)]
                .width(Fill)
                .height(Fill)
                .into()
        }
    }
}

/// Panes side by side with the divider between them (reading order: A first, so on the right
/// in RTL).
fn split<'a, M: 'a>(panes: Vec<Element<'a, M>>) -> Element<'a, M> {
    let mut items = Vec::new();
    for (i, p) in panes.into_iter().enumerate() {
        if i > 0 {
            items.push(line(true));
        }
        items.push(p);
    }
    dir::row(items).width(Fill).height(Fill).into()
}

/// The 2 px divider between panes.
fn line<'a, M: 'a>(vertical: bool) -> Element<'a, M> {
    let w = len(v::PANE_DIVIDER);
    let s = container(Space::new())
        .style(|_| container::Style::default().background(media::card_edge()));
    match vertical {
        true => s.width(w).height(Fill).into(),
        false => s.width(Fill).height(w).into(),
    }
}

fn pane<'a, M: 'a>(p: Pane<'a>, top: f32) -> Element<'a, M> {
    let image = media::stage(p.stage, media::clip(media::contain(p.image.clone())));
    let mut tags = column![label(&p)].spacing(len(6.0)).align_x(dir::start());
    if let Some(word) = p.best {
        tags = tags.push(best(word));
    }
    let inset = len(v::PANE_LABEL_INSET);
    let labels = container(tags)
        .padding(iced::Padding::new(inset).top(inset + len(top)))
        .width(Fill)
        .height(Fill)
        .align_x(dir::start());
    let mut layers = stack![image, labels].width(Fill).height(Fill);
    if p.focused {
        layers = layers.push(ring());
    }
    // a narrow pane cuts its label rather than spill over its neighbour
    media::clip(layers)
}

/// The pane's `GLASS` label: letter, name, dimensions, size; a differing value underlined.
fn label<'a, M: 'a>(p: &Pane<'a>) -> Element<'a, M> {
    let dim = m::ON_GLASS.scale_alpha(0.78);
    let letter =
        container(text::own(Role::BADGE, p.letter.to_string()).color(themes::on(c().accent)))
            .center(len(18.0))
            .style(|_| {
                container::Style::default()
                    .background(c().accent)
                    .border(Border::default().rounded(half(radius::FULL)))
            });
    // a long name is cut in the middle (the hovered pane shows it whole)
    let shown = text::cut_middle(
        p.name,
        text::size(Role::ROW_TITLE),
        text::font(Role::ROW_TITLE),
        len(200.0),
    );
    let name = text::own(Role::ROW_TITLE, shown)
        .color(m::ON_GLASS)
        .wrapping(iced::widget::text::Wrapping::None);
    let figure = |s: &'a str, differs: bool| -> Element<'a, M> {
        let t = text::own(Role::FIGURE, s)
            .color(if differs { m::ON_GLASS } else { dim })
            .wrapping(iced::widget::text::Wrapping::None);
        match differs {
            false => t.into(),
            true => column![
                t,
                container(Space::new())
                    .width(Fill)
                    .height(len(v::DIFF_LINE))
                    .style(|_| container::Style::default().background(c().accent))
            ]
            .spacing(len(1.0))
            .width(iced::Shrink)
            .into(),
        }
    };
    let dot = || text::own(Role::FIGURE, "·").color(dim).into();
    // numbers and names keep their own direction; the label's parts follow the reading order
    media::glass_pill(
        dir::row(vec![
            letter.into(),
            name.into(),
            dot(),
            figure(p.dimensions, p.differs.0),
            dot(),
            figure(p.size, p.differs.1),
        ])
        .spacing(len(7.0))
        .align_y(Center),
    )
}

/// The Best chip (Duplicates): `accent` fill, `themes::on` text, a star.
fn best<'a, M: 'a>(word: &'a str) -> Element<'a, M> {
    let on = themes::on(c().accent);
    container(
        dir::row(vec![
            icon::icon(Icon::Star, 12.0).color(on).into(),
            text::text(Role::CONTROL, word).color(on).into(),
        ])
        .spacing(len(5.0))
        .align_y(Center),
    )
    .padding([len(5.0), len(10.0)])
    .style(|_| {
        container::Style::default()
            .background(c().accent)
            .border(Border::default().rounded(half(radius::CARD)))
    })
    .into()
}

/// `SELECT_RING` inset 4 px into the pane: 2 px `accent` outside a 2 px `widget` gap.
fn ring<'a, M: 'a>() -> Element<'a, M> {
    let r = half(radius::CARD);
    let gap = container(Space::new().width(Fill).height(Fill))
        .padding(len(m::SELECT_GAP))
        .style(move |_| {
            container::Style::default().border(Border {
                color: c().widget,
                width: len(m::SELECT_GAP),
                radius: r.into(),
            })
        });
    let ring = container(gap).padding(len(m::SELECT_RING)).style(move |_| {
        container::Style::default().border(Border {
            color: c().accent,
            width: len(m::SELECT_RING),
            radius: (r + len(m::SELECT_GAP)).into(),
        })
    });
    container(ring)
        .padding(len(v::PANE_RING_INSET))
        .width(Fill)
        .height(Fill)
        .into()
}

/// The compare toolbar's words, in the app's language.
pub struct Words<'a> {
    pub two: &'a str,
    pub four: &'a str,
    pub sync: &'a str,
    pub zoom_out: &'a str,
    pub zoom: &'a str,
    pub zoom_in: &'a str,
    pub swap: &'a str,
}

/// What the compare toolbar sends (`None`: dimmed).
pub struct Sends<M> {
    pub layout: [Option<M>; 2],
    pub sync: Option<M>,
    pub zoom_out: Option<M>,
    pub zoom: Option<M>,
    pub zoom_in: Option<M>,
    pub swap: Option<M>,
}

/// The compare body of the floating toolbar: [2-up | 4-up] [sync] [− zoom +] [swap] and, in
/// Duplicates mode, `keep` (its actions) as the last segment.
pub fn toolbar<'a, M: Clone + 'a>(
    layout: Layout,
    synced: bool,
    zoom: String,
    words: Words<'a>,
    sends: Sends<M>,
    keep: Option<Vec<Element<'a, M>>>,
) -> Element<'a, M> {
    let [two, four] = sends.layout;
    let mut segments = vec![
        bar::segment(vec![
            bar::action(
                Action::new(Icon::Columns2, words.two, "", two).chosen(layout == Layout::Two),
            ),
            bar::action(
                Action::new(Icon::Grid2x2, words.four, "", four).chosen(layout == Layout::Four),
            ),
        ]),
        bar::segment(vec![
            bar::action(Action::new(Icon::Link, words.sync, "L", sends.sync).on(synced)),
            bar::action(Action::new(
                Icon::Repeat,
                words.swap,
                "X",
                match layout {
                    Layout::Two => sends.swap,
                    Layout::Four => None,
                },
            )),
        ]),
        bar::segment(vec![
            bar::action(Action::new(
                Icon::ZoomOut,
                words.zoom_out,
                "−",
                sends.zoom_out,
            )),
            bar::readout(zoom, words.zoom, sends.zoom),
            bar::action(Action::new(Icon::ZoomIn, words.zoom_in, "+", sends.zoom_in)),
        ]),
    ];
    if let Some(keep) = keep {
        segments.push(bar::segment(keep));
    }
    bar::toolbar(segments)
}
