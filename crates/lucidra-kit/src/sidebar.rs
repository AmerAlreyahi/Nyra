// SPDX-License-Identifier: GPL-3.0-or-later
//! The library window's sidebar (ADR 0003, sidebar A; `design/canvas/SidebarA*.dc.html`): one
//! floating nav card, icon + label rows under collapsible group headers, and a footer with the
//! storage meter, Trash and Settings. Collapsed it is a 64 px icon rail: one icon per item (or one
//! for a whole group, `Group::rail`), hairlines between groups, each icon's name as a tooltip.
//!
//! A pure view of data: the caller says what is open, active and counted; the sidebar does no IO
//! and keeps no state. The open row is a soft accent fill with its glyph in the accent (in the
//! rail also a 3 px accent bar at the card's start edge). Every row, header and toggle is a
//! keyboard focus stop (`focus::press`), in reading order. Right to left the rows mirror and the
//! closed-group chevron points left (`Icon::directed`); the caller puts the card on the right
//! (a `dir::row`).
use std::time::Instant;

use iced::widget::tooltip::Position;
use iced::widget::{Space, button, column, container};
use iced::{Border, Center, Element, Fill, Padding};

use super::anim::{Expand, Look, Moving};
use super::divider::divider;
use super::focus;
use super::icon::{self, Icon};
use super::scroll::scroll;
use super::text::{self, sub};
use super::themes::{self, c, control};
use super::tokens::{Role, radius, size};
use super::tooltip::{Why, hint};
use super::{dir, floating_card};

/// The card's width, expanded and as the icon rail.
pub const WIDTH: f32 = 256.0;
pub const RAIL: f32 = 64.0;
/// The card's inner padding (expanded; the rail pads 8 top and bottom only). Polish 2026-12-07
/// (owner: more room inside the cards): 10, the rows 10 px from the card's edge as the board draws.
const PAD: f32 = 10.0;
/// One vertical grid for the rail and the card, so every item's icon sits at the same y in both
/// (owner 2026-12-15: collapsing must not move the icons; the rail is the reference). The rail
/// stacks its 40 high tiles 2 apart and puts a hairline block (`RULE_H`) between groups; the card's
/// group heading takes exactly that room (`HEAD_H` = the gap and the hairline's block) and its rows
/// are the tiles' height and gap.
const RAIL_SPACE: f32 = 2.0;
const RULE_PAD: f32 = 6.0;
const RULE_H: f32 = 2.0 * RULE_PAD + super::divider::WIDTH;
/// A group header's height: the rail's gap and hairline block between two groups (the rows' own
/// leading `ROW_SPACE` is the rail's gap under it; the heading's 11 px text fits).
const HEAD_H: f32 = RAIL_SPACE + RULE_H;
/// A row: its height and the room between rows (the rail tile's), side padding, the icon -> label
/// gap, its corners (polish 2026-12-07: 12 / 12).
const ROW_H: f32 = RAIL_ITEM.1;
const ROW_SPACE: f32 = RAIL_SPACE;
const ROW_PAD_X: f32 = 12.0;
const ROW_GAP: f32 = 12.0;
const ROW_RADIUS: f32 = radius::CONTROL;
/// A row's glyph (18, was 16) and its label: 14 / 400, the open page's 14 / 600.
const GLYPH: f32 = 18.0;
const LABEL: Role = Role {
    size: 14.0,
    weight: iced::font::Weight::Normal,
    mono: false,
};
const LABEL_ON: Role = Role {
    weight: iced::font::Weight::Semibold,
    ..LABEL
};
/// A group heading: UPPERCASE (owner 2026-12-07: kept), 11 / 500 in `text_sub` so it stays
/// quieter than the rows (`themes::nav_ink`); its chevron trails at the line's end, 12 px.
const HEAD: Role = Role {
    size: 11.0,
    weight: iced::font::Weight::Medium,
    mono: false,
};
const CHEVRON: f32 = 12.0;
/// The collapse / expand toggle (a square icon button).
const TOGGLE: f32 = size::ICON_BUTTON;
/// The rail's items, their corners, the active bar and the hairline between groups.
const RAIL_ITEM: (f32, f32) = (44.0, 40.0);
const RAIL_RADIUS: f32 = radius::TRACK;
const BAR: (f32, f32) = (3.0, 16.0);
/// The open row's bar: 2 px in from the row's start edge, the icon 12 px in (`ROW_PAD_X`).
const BAR_INSET: f32 = 2.0;
const RAIL_RULE: f32 = 28.0;
/// The storage meter's bar.
const METER_H: f32 = 4.0;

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
    /// An action row in the quiet colour ("+ New smart album"); not shown in the rail.
    pub quiet: bool,
    pub on_press: M,
    /// Its focus id (`iced::widget::operation::focus` finds it: focus restored after a dialog).
    pub id: Option<&'static str>,
    /// Its right-click menu (a right-click, Shift+F10, the Menu key): where, in window px.
    pub on_menu: Option<Box<dyn Fn(iced::Point, bool) -> M + 'a>>,
}

/// A titled group of rows.
pub struct Group<'a, M> {
    pub label: &'a str,
    /// Its rows show (expanded card only: the rail always shows them).
    pub open: bool,
    /// A press on the header.
    pub on_toggle: M,
    pub items: Vec<Item<'a, M>>,
    /// In the rail, one icon standing for the whole group (Smart albums) instead of its rows.
    pub rail: Option<Item<'a, M>>,
}

/// The footer's storage meter: "Storage", "412 GB of 1 TB" and the share used (0..=1).
pub struct Storage<'a> {
    pub label: &'a str,
    pub value: &'a str,
    pub share: f32,
}

/// What the sidebar shows.
pub struct Sidebar<'a, M> {
    pub groups: Vec<Group<'a, M>>,
    pub storage: Option<Storage<'a>>,
    pub trash: Item<'a, M>,
    pub settings: Item<'a, M>,
    /// The icon rail instead of the card.
    pub collapsed: bool,
    /// The toggle's name ("Collapse sidebar" / "Expand sidebar"), its keys ("Ctrl+B") and press.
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
/// it, the layout beside it moves), `groups` (one per group, in order) open and close the rows
/// of a group by their height. A motion that is not moving changes nothing.
pub fn sidebar_with<'a, M: Clone + 'a>(
    s: Sidebar<'a, M>,
    side: Option<Motion>,
    groups: &[Option<Motion>],
) -> Element<'a, M> {
    match side.filter(|(e, now)| e.moving(*now)) {
        Some((e, now)) => {
            // the card while it is wider than the rail, the rail at its width
            let card = e.at(now) > 0.003;
            let inner = match card {
                true => expanded(s, groups),
                false => rail(s),
            };
            e.width_from(now, RAIL, WIDTH, inner)
        }
        None => match s.collapsed {
            false => expanded(s, groups),
            true => rail(s),
        },
    }
}

fn expanded<'a, M: Clone + 'a>(s: Sidebar<'a, M>, motions: &[Option<Motion>]) -> Element<'a, M> {
    let toggle = toggle(Icon::PanelLeft, s.toggle_label, s.toggle_keys, s.on_toggle);
    let mut list = column![].spacing(0);
    let mut toggle = Some(toggle);
    for (i, g) in s.groups.into_iter().enumerate() {
        let motion = motions.get(i).copied().flatten();
        let open = motion.map_or(g.open, |(e, _)| e.is_open());
        let head = header(g.label, open, g.on_toggle);
        // the first header shares its line with the toggle, at the line's end
        // (the toggle's line is as tall as the rail's toggle + hairline block: the rows start
        // where the rail's do)
        let line: Element<'a, M> = match toggle.take() {
            Some(t) => column![
                dir::row([head, t]).align_y(Center).height(TOGGLE),
                Space::new().height(HEAD_H)
            ]
            .into(),
            None => container(head).width(Fill).align_x(dir::start()).into(),
        };
        list = list.push(line);
        let full = g.items.len() as f32 * (ROW_H + ROW_SPACE);
        let mut rows = column![].spacing(0);
        for it in g.items {
            rows = rows.push(Space::new().height(ROW_SPACE));
            rows = rows.push(row(it));
        }
        match motion {
            // (its rows grow and shrink by their height; the groups below follow)
            Some((e, now)) => list = list.push(e.height(now, full, rows.into())),
            None if g.open => list = list.push(rows),
            None => {}
        }
    }
    let mut foot = column![container(divider()).padding([0.0, 2.0])].spacing(0);
    if let Some(st) = s.storage {
        foot = foot.push(meter(st));
    } else {
        foot = foot.push(Space::new().height(6.0));
    }
    let settings = rail_icon(s.settings, TOGGLE, TOGGLE, ROW_RADIUS);
    foot = foot.push(
        dir::row([
            container(row(s.trash)).width(Fill).into(),
            Space::new().width(4.0).into(),
            settings,
        ])
        .align_y(Center),
    );
    floating_card::floating_card(column![scroll(list).height(Fill), foot].spacing(4))
        .padding(PAD)
        .width(WIDTH)
        .height(Fill)
        .into()
}

fn rail<'a, M: Clone + 'a>(s: Sidebar<'a, M>) -> Element<'a, M> {
    let mut list = column![
        toggle(Icon::PanelLeft, s.toggle_label, s.toggle_keys, s.on_toggle),
        rule()
    ]
    .spacing(RAIL_SPACE)
    .align_x(Center)
    .width(Fill);
    let n = s.groups.len();
    for (i, g) in s.groups.into_iter().enumerate() {
        match g.rail {
            Some(one) => list = list.push(railed(one)),
            None => {
                for it in g.items.into_iter().filter(|it| !it.quiet) {
                    list = list.push(railed(it));
                }
            }
        }
        if i + 1 < n {
            list = list.push(rule());
        }
    }
    let foot = column![railed(s.trash), railed(s.settings)]
        .spacing(RAIL_SPACE)
        .align_x(Center)
        .width(Fill);
    floating_card::floating_card(column![scroll(list).height(Fill), foot].spacing(RAIL_SPACE))
        .padding([PAD, 0.0])
        .width(RAIL)
        .height(Fill)
        .into()
}

/// A group header: the upper-case label at the rows' icon edge, in `text_sub` (spec §12 gap 5:
/// `text_muted` fails AA), and the chevron at the line's end (down while open, toward the reading
/// direction while closed), as `PolishTimeline-*.dc.html` draws it.
fn header<'a, M: Clone + 'a>(label: &'a str, open: bool, on: M) -> Element<'a, M> {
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
        .padding(dir::pad(Padding::ZERO.left(ROW_PAD_X).right(ROW_PAD_X)))
        .style(move |_, status| quiet(false, status));
    focus::press(b, ROW_RADIUS, Some(on))
        .look(Look::STILL)
        .into()
}

/// An expanded row: glyph, label, count.
fn row<'a, M: Clone + 'a>(it: Item<'a, M>) -> Element<'a, M> {
    let lit = lit_of(&it);
    let it = Item {
        active: lit >= 0.5,
        ..it
    };
    let tint = match (it.active, it.quiet) {
        (true, _) => c().accent,
        _ => c().text_sub,
    };
    let glyph = match it.quiet {
        true => Icon::Plus,
        false => it.icon,
    };
    let (role, ink) = match (it.active, it.quiet) {
        (true, _) => (LABEL_ON, c().text),
        (false, true) => (LABEL, c().text_sub),
        (false, false) => (LABEL, themes::nav_ink()),
    };
    // (the label takes the row's room and is cut with "…" before it reaches the count or the
    // card's edge: a long name, or a long Arabic one, never touches the edge)
    let mut parts: Vec<Element<'a, M>> = vec![
        icon::icon(glyph, GLYPH).color(tint).into(),
        text::line(role, it.label, ink),
    ];
    if let Some(count) = it.count {
        parts.push(figure(count));
    }
    // (the bar's slot leads the row: inset 2 + slot 10 = the icon 12 px in, mirrored in RTL)
    let lead = container(bar_lit(lit))
        .width(ROW_PAD_X - BAR_INSET)
        .align_x(dir::start());
    let b = button(
        dir::row([
            lead.into(),
            dir::row(parts)
                .spacing(ROW_GAP)
                .align_y(Center)
                .height(Fill)
                .into(),
        ])
        .align_y(Center)
        .height(Fill),
    )
    .width(Fill)
    .height(ROW_H)
    .padding(dir::pad(Padding {
        top: 0.0,
        right: ROW_PAD_X,
        bottom: 0.0,
        left: BAR_INSET,
    }))
    .style(move |_, status| quiet_with(lit, ROW_RADIUS, status));
    with_menu(stop(b, ROW_RADIUS, it.on_press, it.id), it.on_menu, true)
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

/// The open row's mark: a 3 x 16 accent pill (nothing while not `on`), at a row's or the rail's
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

/// A rail item: its glyph centred on a 44 x 40 tile, the active bar at the card's start edge,
/// its name as a tooltip.
fn railed<'a, M: Clone + 'a>(it: Item<'a, M>) -> Element<'a, M> {
    let lit = lit_of(&it);
    let tile = rail_icon(it, RAIL_ITEM.0, RAIL_ITEM.1, RAIL_RADIUS);
    // (64 = bar slot 10 + tile 44 + 10; the bar hugs the card's start edge)
    dir::row([
        container(bar_lit(lit)).width(10.0).into(),
        tile,
        Space::new().width(10.0).into(),
    ])
    .align_y(Center)
    .into()
}

/// A glyph-only button (`w` x `h`, `corner`) with its label as the tooltip.
fn rail_icon<'a, M: Clone + 'a>(it: Item<'a, M>, w: f32, h: f32, corner: f32) -> Element<'a, M> {
    let lit = lit_of(&it);
    let tint = match lit >= 0.5 {
        true => c().accent,
        false => c().text_sub,
    };
    let b = button(container(icon::icon(it.icon, size::ICON).color(tint)).center(Fill))
        .width(w)
        .height(h)
        .padding(0)
        .style(move |_, status| quiet_with(lit, corner, status));
    let label = it.label;
    hint(
        with_menu(stop(b, corner, it.on_press, it.id), it.on_menu, false),
        label,
        Why::Icon,
        side(),
    )
}

/// The collapse / expand toggle: its name and keys as the tooltip.
fn toggle<'a, M: Clone + 'a>(glyph: Icon, label: &'a str, keys: &'a str, on: M) -> Element<'a, M> {
    let b = button(container(icon::icon(glyph, size::ICON).color(c().text_sub)).center(Fill))
        .width(TOGGLE)
        .height(TOGGLE)
        .padding(0)
        .style(move |_, status| quiet(false, status));
    hint(
        focus::press(b, ROW_RADIUS, Some(on)).look(Look::STILL),
        label,
        Why::Keys(keys),
        side(),
    )
}

/// The storage meter: label and value on one line, a 4 px pill bar under it.
fn meter<'a, M: 'a>(st: Storage<'a>) -> Element<'a, M> {
    let share = st.share.clamp(0.0, 1.0);
    let line = dir::row([
        sub(Role::ROW_DESC, st.label).into(),
        Space::new().width(Fill).into(),
        figure(st.value),
    ])
    .align_y(Center);
    let pill = |colour: fn() -> iced::Color| {
        move |_: &iced::Theme| container::Style {
            background: Some(colour().into()),
            border: Border::default().rounded(radius::FULL),
            ..container::Style::default()
        }
    };
    let (used, rest) = (
        (share * 1000.0).round() as u16,
        ((1.0 - share) * 1000.0).round() as u16,
    );
    // (a portion of 0 would still take room: an empty part is left out)
    let mut parts: Vec<Element<'a, M>> = Vec::new();
    if used > 0 {
        parts.push(
            container(Space::new())
                .width(iced::Length::FillPortion(used))
                .height(METER_H)
                .style(pill(|| c().accent))
                .into(),
        );
    }
    if rest > 0 {
        parts.push(
            Space::new()
                .width(iced::Length::FillPortion(rest))
                .height(METER_H)
                .into(),
        );
    }
    let bar = container(dir::row(parts))
        .width(Fill)
        .height(METER_H)
        .style(pill(control));
    container(column![line, bar].spacing(6))
        .padding(Padding {
            top: 8.0,
            right: ROW_PAD_X,
            bottom: 10.0,
            left: ROW_PAD_X,
        })
        .into()
}

/// A count or a size ("12,480", "412 GB / 1 TB"): `text_sub`, in its own (left to right)
/// direction in both languages (spec §6.2: numbers never mirror).
fn figure<'a, M: 'a>(s: &'a str) -> Element<'a, M> {
    text::own(Role::ROW_DESC, s).color(c().text_sub).into()
}

/// The rail's hairline between groups.
fn rule<'a, M: 'a>() -> Element<'a, M> {
    container(container(divider()).width(RAIL_RULE))
        .padding([RULE_PAD, 0.0])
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
    corner: f32,
    on: M,
    id: Option<&'static str>,
) -> Element<'a, M> {
    let s = focus::press(b, corner, Some(on)).look(Look::STILL);
    match id {
        Some(id) => s.id(id).into(),
        None => s.into(),
    }
}

fn quiet(active: bool, status: button::Status) -> button::Style {
    quiet_with(f32::from(u8::from(active)), ROW_RADIUS, status)
}

/// How lit an item's mark is: what an animation says, else by `active`.
fn lit_of<M>(it: &Item<'_, M>) -> f32 {
    it.lit.unwrap_or(f32::from(u8::from(it.active)))
}

/// Rest: clear; under the cursor: `hover`; open: the soft `themes::selected` tint, at `lit`.
fn quiet_with(lit: f32, corner: f32, status: button::Status) -> button::Style {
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
        border: Border::default().rounded(corner),
        ..button::Style::default()
    }
}

#[cfg(test)]
#[path = "sidebar_tests.rs"]
mod tests;
