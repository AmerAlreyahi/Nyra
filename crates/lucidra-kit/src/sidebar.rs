// SPDX-License-Identifier: GPL-3.0-or-later
//! The library window's sidebar (sidebar G2, owner 2026-12-15, `design/canvas/Sidebar-Approved-G2.dc.html`):
//! one floating nav card, a Collapse row on top (a normal row: icon and label), then titled groups
//! of icon + label rows, each group folding under its title, and Trash and Settings at the bottom.
//! Collapsed it is a 64 px icon rail built from the SAME rows (`sidebar_with`: one view at every
//! width): one tile per row, and each group
//! title is a hairline of exactly the title's height, so every icon sits at the same y in both
//! modes (`TOP`, `ROW_H`, `ROW_SPACE` and `HEAD_H` are the one vertical grid).
//!
//! A pure view of data: the caller says what is open, active and counted; the sidebar does no IO
//! and keeps no state. The open row is a soft accent fill with its glyph in the accent and a 3 x 20
//! accent bar at the card's start edge (both modes). A group with no rows is not drawn. A folded
//! group shows no rows in either mode. Every row and title is a keyboard focus stop
//! (`focus::press`, Enter or Space presses it), in reading order. Right to left everything mirrors
//! and the folded chevron points left (`Icon::directed`); the caller puts the card on the right
//! (a `dir::row`).
use std::time::Instant;

use iced::widget::tooltip::Position;
use iced::widget::{Space, button, column, container, stack};
use iced::{Border, Center, Element, Fill, Padding};

use super::anim::{Expand, Look, Moving, between, over};
use super::divider::{self, divider};
use super::fade::{self, Shift};
use super::focus;
use super::icon::{self, Icon};
use super::scroll::scroll;
use super::text;
use super::themes::{self, c};
use super::tokens::{Role, radius};
use super::tooltip::{Why, hint_if};
use super::{dir, floating_card, motion};

/// The card's width, expanded and as the icon rail.
pub const WIDTH: f32 = 256.0;
pub const RAIL: f32 = 64.0;
/// The one vertical grid of both modes (the board's numbers): the card's room above the Collapse
/// row and below Settings, a row's height and the room after it, the room between the Collapse
/// row and the first title, and a group title's height (its hairline in the rail sits `RULE_AT`
/// down it). Rows, titles and the rail's tiles are built from these, so nothing can drift.
const TOP: f32 = 12.0;
const BOTTOM: f32 = 14.0;
const ROW_H: f32 = 36.0;
const ROW_SPACE: f32 = 2.0;
const TOGGLE_GAP: f32 = 12.0;
const HEAD_H: f32 = 28.0;
const RULE_AT: f32 = 13.0;
/// The room each side of a row's pill: the active bar lives in it, `BAR_X` in from the card's edge.
const SLOT: f32 = 8.0;
const BAR_X: f32 = 3.0;
const BAR: (f32, f32) = (3.0, 20.0);
/// A row: the pill's corners, the room before the icon's cell, the cell (the glyph centred in it,
/// so the rail's 48 px tile centres it at the same x), the cell -> label gap and the glyph.
const ROW_RADIUS: f32 = radius::TRACK;
const ROW_PAD: f32 = 6.0;
const CELL: f32 = 36.0;
const LABEL_GAP: f32 = 10.0;
const GLYPH: f32 = 20.0;
/// How far a row's icon sits from the card's start edge (slot, row padding, the cell's margin
/// round the glyph): the title bar's logo lines up with it.
pub const ICON_INSET: f32 = SLOT + ROW_PAD + (CELL - GLYPH) / 2.0;
/// The rail's tile (a row's pill at the rail's width) and its hairline.
const RAIL_TILE: f32 = RAIL - 2.0 * SLOT;
const RAIL_RULE: f32 = 32.0;
/// A row's label: 14 / 400, the open page's 14 / 600.
const LABEL: Role = Role {
    size: 14.0,
    weight: iced::font::Weight::Normal,
    mono: false,
};
const LABEL_ON: Role = Role {
    weight: iced::font::Weight::Semibold,
    ..LABEL
};
/// A group title: UPPERCASE, 11 / 500 in `text_sub` (`text_muted` fails AA, spec §12 gap 5); its
/// chevron (14) trails at the line's end.
const HEAD: Role = Role {
    size: 11.0,
    weight: iced::font::Weight::Medium,
    mono: false,
};
const HEAD_PAD: f32 = 8.0;
/// The meter row's height, its bar's and its label.
const METER_H: f32 = 46.0;
const BAR_H: f32 = 3.0;
const META_LABEL: Role = Role {
    size: 11.5,
    weight: iced::font::Weight::Medium,
    mono: false,
};
const CHEVRON: f32 = 14.0;

/// One destination.
pub struct Item<'a, M> {
    pub icon: Icon,
    pub label: &'a str,
    /// A count at the row's end ("12,480"), already formatted; none while unknown.
    pub count: Option<&'a str>,
    /// The page shown now.
    pub active: bool,
    /// How lit its mark is (0..=1) while an animation hands the mark from one row to the next
    /// (`GLIDE`); none = by `active`.
    pub lit: Option<f32>,
    pub on_press: M,
    /// Its focus id (`iced::widget::operation::focus` finds it: focus restored after a dialog).
    pub id: Option<&'static str>,
    /// Its right-click menu (a right-click, Shift+F10, the Menu key): where, in window px.
    pub on_menu: Option<Box<dyn Fn(iced::Point, bool) -> M + 'a>>,
}

/// The footer's meter row above Trash (the Storage row: its name and figure over a thin bar). In
/// the rail it is a bare glyph tile like the rows.
pub struct Meter<'a, M> {
    pub icon: Icon,
    pub label: &'a str,
    /// At the label's end ("412 GB library").
    pub figure: String,
    /// The bar's fill (0..=1).
    pub share: f32,
    /// Its card is open: the row keeps its pressed tone.
    pub open: bool,
    pub on_press: M,
    pub id: &'static str,
    /// The rail's tooltip and the screen-reader name.
    pub tip: String,
}

/// A titled group of rows. A group without rows is not drawn at all.
pub struct Group<'a, M> {
    pub label: &'a str,
    /// Its rows show (a folded group shows none, in the card and in the rail).
    pub open: bool,
    /// A press on the title.
    pub on_toggle: M,
    pub items: Vec<Item<'a, M>>,
}

/// What the sidebar shows.
pub struct Sidebar<'a, M> {
    pub groups: Vec<Group<'a, M>>,
    pub trash: Item<'a, M>,
    pub settings: Item<'a, M>,
    /// A meter row above Trash (none: no row).
    pub meter: Option<Meter<'a, M>>,
    /// The icon rail instead of the card.
    pub collapsed: bool,
    /// The top row's name ("Collapse" / "Expand": its label in the card, its tooltip in the
    /// rail), its keys ("Ctrl+B") and press.
    pub toggle_label: &'a str,
    pub toggle_keys: &'a str,
    pub on_toggle: M,
}

/// The sidebar, as tall as its room.
pub fn sidebar<'a, M: Clone + 'a>(s: Sidebar<'a, M>) -> Element<'a, M> {
    sidebar_with(s, None, &[])
}

/// A motion of the sidebar: its `Expand` (open = the card, closed = the rail) and the time.
pub type Motion = (Expand, Instant);

/// `sidebar` with its motions: `side` turns the card into the rail and back (the width follows
/// it, the layout beside it moves), `groups` (one per group, in order, drawn or not) fold and
/// unfold the rows of a group by their height and opacity. A motion that is not moving changes
/// nothing.
///
/// Card, rail and every frame between are ONE view, at `k` of its openness (0 = rail, 1 = card),
/// so the last moving frame is the resting one and nothing is swapped: the card is laid out at
/// its animated width (whole corners, whole pills, nothing clipped), words and counts fade
/// before the width reaches them (`motion::SIDE_*`), and no tooltip shows while it moves.
pub fn sidebar_with<'a, M: Clone + 'a>(
    s: Sidebar<'a, M>,
    side: Option<Motion>,
    groups: &[Option<Motion>],
) -> Element<'a, M> {
    let (k, moving) = match side.filter(|(e, now)| e.moving(*now)) {
        Some((e, now)) => (e.at(now).min(1.0), true),
        None => (f32::from(u8::from(!s.collapsed)), false),
    };
    let at = At {
        k,
        words: over(k, motion::SIDE_WORDS),
        counts: over(k, motion::SIDE_COUNTS),
        rail: 1.0 - over(k, motion::SIDE_RAIL),
        moving,
    };
    view(s, groups, at)
}

/// Where the sidebar is between rail and card, and how much of each part shows.
#[derive(Clone, Copy)]
struct At {
    k: f32,
    words: f32,
    counts: f32,
    rail: f32,
    moving: bool,
}

impl At {
    /// A rail tile's tooltip: the rail at rest (in the card the row says its name).
    fn tips(self) -> bool {
        self.k <= 0.0 && !self.moving
    }
}

/// `build` at `alpha`; nothing is built at 0.
fn part<'a, M: 'a>(alpha: f32, build: impl FnOnce() -> Element<'a, M>) -> Element<'a, M> {
    match alpha > 0.0 {
        true => fade::fade(alpha, Shift::NONE, build),
        false => Space::new().into(),
    }
}

/// The top row: the Collapse / Expand toggle as an `Item` (drawn as a row).
fn toggle_item<'a, M>(label: &'a str, on: M) -> Item<'a, M> {
    Item {
        icon: Icon::PanelLeft,
        label,
        count: None,
        active: false,
        lit: None,
        on_press: on,
        id: None,
        on_menu: None,
    }
}

fn view<'a, M: Clone + 'a>(
    s: Sidebar<'a, M>,
    motions: &[Option<Motion>],
    at: At,
) -> Element<'a, M> {
    let toggle = row(
        toggle_item(s.toggle_label, s.on_toggle),
        Why::Keys(s.toggle_keys),
        !at.moving,
        at,
    );
    let mut list = column![toggle, Space::new().height(TOGGLE_GAP)]
        .spacing(0)
        .width(Fill);
    for (i, g) in s.groups.into_iter().enumerate() {
        if g.items.is_empty() {
            continue;
        }
        let motion = motions.get(i).copied().flatten();
        let open = motion.map_or(g.open, |(e, _)| e.is_open());
        list = list.push(head(g.label, open, g.on_toggle, at));
        let full = g.items.len() as f32 * (ROW_H + ROW_SPACE);
        let rows = move |items: Vec<Item<'a, M>>| {
            let mut rows = column![].spacing(0);
            for it in items {
                rows = rows.push(row(it, Why::Icon, at.tips(), at));
                rows = rows.push(Space::new().height(ROW_SPACE));
            }
            Element::from(rows)
        };
        match motion {
            // (its rows grow and shrink by their height and fade with it; the groups below follow)
            Some((e, now)) if e.moving(now) => {
                let alpha = e.at(now).clamp(0.0, 1.0);
                let faded = fade::fade(alpha, Shift::NONE, || rows(g.items));
                list = list.push(e.height(now, full, faded));
            }
            _ if open => list = list.push(rows(g.items)),
            _ => {}
        }
    }
    let mut foot = column![];
    if let Some(m) = s.meter {
        foot = foot.push(meter(m, at)).push(Space::new().height(ROW_SPACE));
    }
    let foot = foot
        .push(row(s.trash, Why::Icon, at.tips(), at))
        .push(Space::new().height(ROW_SPACE))
        .push(row(s.settings, Why::Icon, at.tips(), at));
    floating_card::floating_card(column![scroll(list).height(Fill), foot])
        .padding(Padding {
            top: TOP,
            right: 0.0,
            bottom: BOTTOM,
            left: 0.0,
        })
        .width(between(RAIL, WIDTH, at.k))
        .height(Fill)
        .into()
}

/// A line of the card: the `tile` between the two side slots, `bar` in the start one.
fn lined<'a, M: 'a>(bar: Element<'a, M>, tile: Element<'a, M>) -> Element<'a, M> {
    dir::row([
        container(bar)
            .width(SLOT)
            .align_x(dir::start())
            .padding(dir::pad(Padding::ZERO.left(BAR_X)))
            .into(),
        tile,
        Space::new().width(SLOT).into(),
    ])
    .align_y(Center)
    .into()
}

/// A group's title line (28 high), which in the rail is a hairline of the same height.
fn head<'a, M: Clone + 'a>(label: &'a str, open: bool, on: M, at: At) -> Element<'a, M> {
    stack![
        container(part(at.words, || title(label, open, on)))
            .width(Fill)
            .height(HEAD_H),
        container(part(at.rail, rule))
            .width(Fill)
            .height(HEAD_H)
            .align_x(dir::start()),
    ]
    .width(Fill)
    .height(HEAD_H)
    .into()
}

/// A group title: the upper-case label and, at the line's end, the chevron (down while
/// open, toward the reading direction while folded). The whole line is the button.
fn title<'a, M: Clone + 'a>(label: &'a str, open: bool, on: M) -> Element<'a, M> {
    let chevron = match open {
        true => Icon::ChevronDown,
        false => Icon::ChevronRight.directed(),
    };
    let line = dir::row([
        text::line(HEAD, &label.to_uppercase(), c().text_sub),
        icon::icon(chevron, CHEVRON).color(c().text_sub).into(),
    ])
    .spacing(6)
    .align_y(Center)
    .height(Fill);
    let b = button(line)
        .width(Fill)
        .height(HEAD_H)
        .padding(dir::pad(Padding::ZERO.left(HEAD_PAD).right(HEAD_PAD)))
        .style(move |_, status| quiet_with(0.0, status));
    lined(
        Space::new().into(),
        focus::press(b, ROW_RADIUS, Some(on))
            .look(Look::STILL)
            .into(),
    )
}

/// A row (36 high): the glyph in its cell, the label, the count. In the rail only the glyph is
/// left, in a tile whose padding and cell put it where the card has it, with its name (`why`) as
/// a tooltip while `tip`.
fn row<'a, M: Clone + 'a>(it: Item<'a, M>, why: Why<'a>, tip: bool, at: At) -> Element<'a, M> {
    let lit = lit_of(&it);
    let active = lit >= 0.5;
    let (role, ink) = match active {
        true => (LABEL_ON, c().text),
        false => (LABEL, themes::nav_ink()),
    };
    // (the label takes the row's room and is cut with "…" before it reaches the count or the
    // card's edge: a long name, or a long Arabic one, never touches the edge)
    let mut parts: Vec<Element<'a, M>> = vec![glyph_cell(&it, active)];
    // (the words leave the row altogether once faded: in the rail's tile there is no room for
    // them or for the space before them)
    if at.words > 0.0 {
        let label = it.label;
        parts.push(
            container(part(at.words, || text::line(role, label, ink)))
                .width(Fill)
                .into(),
        );
        if let (Some(count), true) = (it.count, at.counts > 0.0) {
            parts.push(part(at.counts, || figure(count)));
        }
    }
    let b = button(
        dir::row(parts)
            .spacing(LABEL_GAP)
            .align_y(Center)
            .height(Fill),
    )
    .width(Fill)
    .height(ROW_H)
    .padding(dir::pad(Padding::ZERO.left(ROW_PAD).right(ROW_PAD)))
    .style(move |_, status| quiet_with(lit, status));
    let pill = with_menu(stop(b, it.on_press, it.id), it.on_menu, at.k > 0.0);
    lined(bar_lit(lit), hint_if(tip, pill, it.label, why, side()))
}

/// The meter row (the board's footer F2): name and figure on one line, a 3 px bar under them, in
/// a tinted box (46 high) that takes the row's hover and pressed tones. In the rail it is a glyph
/// tile like the rows', its tooltip the figure's words; between, the box's height and what is in
/// it cross over.
fn meter<'a, M: Clone + 'a>(m: Meter<'a, M>, at: At) -> Element<'a, M> {
    let lit = f32::from(u8::from(m.open));
    let (label, figure, share) = (m.label, m.figure, m.share.clamp(0.0, 1.0));
    let words = part(at.counts, || meter_words(label, figure, share));
    let glyph = m.icon;
    let tint = move || match lit > 0.5 {
        true => c().accent,
        false => c().text_sub,
    };
    let glyph = part(1.0 - over(at.k, motion::SIDE_GLYPH), move || {
        container(icon::icon(glyph, GLYPH).color(tint()))
            .center_x(RAIL_TILE)
            .center_y(ROW_H)
            .into()
    });
    let k = at.k;
    let b = button(
        stack![
            container(words).width(Fill).height(Fill),
            container(glyph)
                .width(Fill)
                .height(Fill)
                .align_x(dir::start()),
        ]
        .width(Fill)
        .height(Fill),
    )
    .width(Fill)
    .height(between(ROW_H, METER_H, k))
    .padding(0)
    .style(move |_, status| meter_style(lit, status, k));
    // (the open card's mark is the rail's; in the card the box's tint says it)
    lined(
        part(at.rail, || bar_lit(lit)),
        super::tooltip::pilled(
            stop(b, m.on_press, Some(m.id)),
            at.tips().then_some(m.tip),
            side(),
        ),
    )
}

/// What the meter's box says in the card.
fn meter_words<'a, M: 'a>(label: &'a str, figure: String, share: f32) -> Element<'a, M> {
    let line = dir::row([
        text::line(META_LABEL, label, themes::nav_ink()),
        text::own(Role::ROW_DESC, figure).color(c().text_sub).into(),
    ])
    .align_y(Center);
    let portion = |v: f32| iced::Length::FillPortion((v * 1000.0).round().max(1.0) as u16);
    let mut parts: Vec<Element<'a, M>> = Vec::new();
    if share > 0.001 {
        parts.push(
            container(Space::new().height(BAR_H))
                .width(portion(share))
                .style(|_| {
                    container::Style::default()
                        .background(c().accent)
                        .border(Border::default().rounded(radius::FULL))
                })
                .into(),
        );
    }
    if share < 0.999 {
        parts.push(Space::new().width(portion(1.0 - share)).into());
    }
    let bar = container(dir::row(parts).height(BAR_H))
        .width(Fill)
        .style(|_| {
            container::Style::default()
                .background(c().hover)
                .border(Border::default().rounded(radius::FULL))
        });
    container(
        column![line, Space::new().height(7), bar]
            .align_x(dir::start())
            .width(Fill),
    )
    .width(Fill)
    .padding(Padding {
        top: 9.0,
        right: 12.0,
        bottom: 0.0,
        left: 12.0,
    })
    .into()
}

/// The meter's box: a faint tint at rest (gone with the card, `k`), the row's tones under the
/// cursor and while open.
fn meter_style(lit: f32, status: button::Status, k: f32) -> button::Style {
    let hot = matches!(status, button::Status::Hovered | button::Status::Pressed);
    let tint = themes::selected();
    button::Style {
        background: Some(match (lit > 0.5, hot) {
            (true, _) => tint.into(),
            (false, true) => c().hover.into(),
            // (OLED: black on black, no fill at rest; AC-OLED-4)
            _ if themes::oled() => iced::Color::TRANSPARENT.into(),
            _ => iced::Color {
                a: c().hover.a * 0.5 * k,
                ..c().hover
            }
            .into(),
        }),
        border: Border::default().rounded(ROW_RADIUS),
        ..button::Style::default()
    }
}

/// The glyph, centred in its cell (the same cell in the card's row and the rail's tile).
fn glyph_cell<'a, M: 'a>(it: &Item<'a, M>, active: bool) -> Element<'a, M> {
    let tint = match active {
        true => c().accent,
        false => c().text_sub,
    };
    container(icon::icon(it.icon, GLYPH).color(tint))
        .center(Fill)
        .width(CELL)
        .height(ROW_H)
        .into()
}

/// `row` with its right-click menu, when it has one.
fn with_menu<'a, M: 'a>(
    row: Element<'a, M>,
    on_menu: Option<Box<dyn Fn(iced::Point, bool) -> M + 'a>>,
    list: bool,
) -> Element<'a, M> {
    match on_menu {
        Some(f) => super::context_menu::area(row, list, f),
        None => row,
    }
}

/// The open row's mark: a 3 x 20 accent pill (nothing while not `on`), at a row's or the rail's
/// start edge (polish 2026-12-07, the selection is a soft tint and this bar, no heavy fill).
pub fn bar<'a, M: 'a>(on: bool) -> Element<'a, M> {
    bar_lit(f32::from(u8::from(on)))
}

/// `bar` at `lit` (0..=1) of its colour: the mark of a row the open page is leaving or reaching.
pub fn bar_lit<'a, M: 'a>(lit: f32) -> Element<'a, M> {
    container(Space::new().width(BAR.0).height(BAR.1))
        .style(move |_| container::Style {
            background: (lit > 0.003).then(|| {
                let a = c().accent;
                iced::Color {
                    a: a.a * lit.clamp(0.0, 1.0),
                    ..a
                }
                .into()
            }),
            border: Border::default().rounded(radius::FULL),
            ..container::Style::default()
        })
        .into()
}

/// A count ("12,480"): `text_sub`, in its own (left to right) direction in both languages (spec
/// §6.2: numbers never mirror).
fn figure<'a, M: 'a>(s: &'a str) -> Element<'a, M> {
    text::own(Role::ROW_DESC, s).color(c().text_sub).into()
}

/// The rail's stand-in for a group title: a hairline `RULE_AT` down a block as tall as the title.
fn rule<'a, M: 'a>() -> Element<'a, M> {
    column![
        Space::new().height(RULE_AT),
        container(container(divider()).width(RAIL_RULE)),
        Space::new().height(HEAD_H - RULE_AT - divider::WIDTH),
    ]
    .align_x(Center)
    .width(RAIL)
    .into()
}

/// Tooltips open toward the content: right of the card, left of it in RTL.
fn side() -> Position {
    match dir::rtl() {
        true => Position::Left,
        false => Position::Right,
    }
}

fn stop<'a, M: Clone + 'a>(
    b: iced::widget::Button<'a, M>,
    on: M,
    id: Option<&'static str>,
) -> Element<'a, M> {
    let s = focus::press(b, ROW_RADIUS, Some(on)).look(Look::STILL);
    match id {
        Some(id) => s.id(id).into(),
        None => s.into(),
    }
}

/// How lit an item's mark is: what an animation says, else by `active`.
fn lit_of<M>(it: &Item<'_, M>) -> f32 {
    it.lit.unwrap_or(f32::from(u8::from(it.active)))
}

/// Rest: clear; under the cursor: `hover`; open: the soft `themes::selected` tint, at `lit`.
fn quiet_with(lit: f32, status: button::Status) -> button::Style {
    let hot = matches!(status, button::Status::Hovered | button::Status::Pressed);
    let tint = themes::selected();
    button::Style {
        background: match (lit > 0.003, hot) {
            (true, _) => Some(
                iced::Color {
                    a: tint.a * lit.clamp(0.0, 1.0),
                    ..tint
                }
                .into(),
            ),
            (false, true) => Some(c().hover.into()),
            _ => None,
        },
        border: Border::default().rounded(ROW_RADIUS),
        ..button::Style::default()
    }
}

#[cfg(test)]
#[path = "sidebar_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "sidebar_meter_tests.rs"]
mod meter_tests;

#[cfg(test)]
#[path = "sidebar_motion_tests.rs"]
mod motion_tests;
