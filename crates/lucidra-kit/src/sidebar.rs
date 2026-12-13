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
/// A group header's height, and the room above every header but the first (polish 2026-12-07,
/// proposal §3.3: 26 high, 16 above).
const HEAD_H: f32 = 26.0;
const HEAD_GAP: f32 = 16.0;
/// A row: its height, the room between rows (pitch 38), side padding, the icon -> label gap, its
/// corners (polish 2026-12-07: 36 / 2 / 12 / 12, was 34 / 0 / 10 / 10).
const ROW_H: f32 = 36.0;
const ROW_SPACE: f32 = 2.0;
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
        let line: Element<'a, M> = match toggle.take() {
            Some(t) => dir::row([head, t]).align_y(Center).into(),
            None => column![
                Space::new().height(HEAD_GAP),
                container(head).width(Fill).align_x(dir::start())
            ]
            .into(),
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
    .spacing(2)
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
        .spacing(2)
        .align_x(Center)
        .width(Fill);
    floating_card::floating_card(column![scroll(list).height(Fill), foot].spacing(2))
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
        .padding([6.0, 0.0])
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
mod tests {
    use std::time::Duration;

    use super::*;
    use crate::testing::shot;
    use iced::Size;

    #[derive(Debug, Clone, PartialEq)]
    enum Msg {
        Go(&'static str),
        Group(usize),
        Toggle,
    }

    fn item(label: &'static str, active: bool) -> Item<'static, Msg> {
        Item {
            icon: Icon::Folder,
            label,
            count: Some("3"),
            active,
            lit: None,
            quiet: false,
            on_press: Msg::Go(label),
            on_menu: None,
            id: None,
        }
    }

    fn data(collapsed: bool, open: bool) -> Sidebar<'static, Msg> {
        Sidebar {
            groups: vec![
                Group {
                    label: "Library",
                    open: true,
                    on_toggle: Msg::Group(0),
                    items: vec![item("Timeline", true), item("Folders", false)],
                    rail: None,
                },
                Group {
                    label: "Organise",
                    open,
                    on_toggle: Msg::Group(1),
                    items: vec![item("Duplicates", false)],
                    rail: None,
                },
            ],
            storage: None,
            trash: item("Trash", false),
            settings: item("Settings", false),
            collapsed,
            toggle_label: "Collapse sidebar",
            toggle_keys: "Ctrl+B",
            on_toggle: Msg::Toggle,
        }
    }

    /// Where a text is, in a view laid out in 400 x 600.
    fn at(view: Element<'_, Msg>, word: &str) -> iced::Rectangle {
        let texts = shot::texts_at(view, Size::new(400.0, 600.0));
        texts.iter().find(|(_, t)| t == word).expect(word).0
    }

    fn gpu() {
        crate::fade::set_cpu(false);
        crate::motion::set_reduced(false);
    }

    /// AC-ML-3 (EXPAND): the sidebar's width is animated for real: what is beside it moves with
    /// it, between the rail's and the card's, and at rest it is the card.
    #[test]
    fn ac_ml_3_the_sidebar_width_animates_and_the_layout_follows() {
        use iced::widget::{row, text};
        gpu();
        let t0 = Instant::now();
        let mut e = Expand::new(false, t0);
        e.set(true, t0);
        let beside = |now: Instant| -> f32 {
            gpu();
            let v = row![
                sidebar_with(data(false, true), Some((e, now)), &[]),
                text("MARK")
            ];
            at(v.into(), "MARK").x
        };
        let mid = beside(t0 + Duration::from_millis(60));
        assert!(mid > RAIL && mid < WIDTH, "{mid}");
        assert!((beside(t0 + Duration::from_secs(1)) - WIDTH).abs() < 1.0);
        // closing: back to the rail
        let t1 = t0 + Duration::from_secs(2);
        e.set(false, t1);
        let mid = {
            gpu();
            let v = row![
                sidebar_with(
                    data(true, true),
                    Some((e, t1 + Duration::from_millis(40))),
                    &[]
                ),
                text("MARK")
            ];
            at(v.into(), "MARK").x
        };
        assert!(mid > RAIL && mid < WIDTH, "closing: {mid}");
    }

    /// AC-ML-3 (EXPAND): a group's rows open by height: what is under the group (the next header) moves
    /// with them, between its closed and its open places.
    #[test]
    fn ac_ml_3_a_group_opens_by_height_and_the_footer_follows() {
        gpu();
        let t0 = Instant::now();
        let mut e = Expand::new(false, t0);
        e.set(true, t0);
        let trash = |now: Instant| {
            gpu();
            let groups = [Some((e, now)), None];
            at(sidebar_with(data(false, true), None, &groups), "ORGANISE").y
        };
        let (closed, open) = (
            trash(t0), // (just begun: closed)
            trash(t0 + Duration::from_secs(1)),
        );
        let mid = trash(t0 + Duration::from_millis(70));
        assert!(open > closed + 20.0, "{closed} {open}");
        assert!(
            mid > closed + 2.0 && mid < open + 1.0,
            "{closed} {mid} {open}"
        );
    }

    /// AC-ML-3 (GLIDE): a row's mark is as lit as it is told (the tint and the bar fade in and out
    /// as the open page changes): a half-lit row is between the unlit and the lit one.
    #[test]
    fn ac_ml_3_a_rows_mark_is_as_lit_as_it_is_told() {
        use crate::themes::{self, SAPPHIRE};
        themes::set(&SAPPHIRE);
        let at = |lit: f32| -> [u8; 3] {
            let mut d = data(false, true);
            d.groups[0].items[1].lit = Some(lit);
            let px = shot::render(sidebar(d), WIDTH as u32, 300);
            // the second row's middle, between its label and its count
            let (x, y) = (
                WIDTH as usize / 2,
                (PAD + 34.0 + 2.0 * ROW_SPACE + ROW_H * 1.5) as usize,
            );
            let i = (y * WIDTH as usize + x) * 4;
            [px[i], px[i + 1], px[i + 2]]
        };
        let (off, half, on) = (at(0.0), at(0.5), at(1.0));
        let d = |a: [u8; 3], b: [u8; 3]| {
            a.iter()
                .zip(b)
                .map(|(a, b)| (*a as i32 - b as i32).abs())
                .sum::<i32>()
        };
        assert!(d(off, on) > 6, "{off:?} {on:?}");
        assert!(
            d(off, half) > 2 && d(half, on) > 2,
            "{off:?} {half:?} {on:?}"
        );
    }

    #[test]
    fn a_closed_group_hides_its_rows_but_the_rail_shows_them() {
        let open = shot::texts(sidebar(data(false, true)));
        let closed = shot::texts(sidebar(data(false, false)));
        assert!(open.iter().any(|t| t == "Duplicates"), "{open:?}");
        assert!(!closed.iter().any(|t| t == "Duplicates"), "{closed:?}");
        assert!(closed.iter().any(|t| t == "ORGANISE"), "{closed:?}");
    }

    /// AC-POLISH-4: a long label (English or Arabic) is cut with "…" before it reaches the count
    /// or the card's edge: no text is drawn past its own box, and the box is inside the card.
    #[test]
    fn ac_polish_4_long_labels_stop_short_of_the_card_edge() {
        const EN: &str = "A very long smart album name that never fits in the sidebar";
        const AR: &str = "ألبوم ذكي باسم طويل جدًا لا يتسع له الشريط الجانبي أبدًا";
        let size = Size::new(400.0, 600.0);
        for (label, rtl) in [(EN, false), (AR, true)] {
            let _dir = crate::dir::scope(rtl);
            let view = || {
                let mut d = data(false, true);
                d.groups[0].items[1].label = label;
                d.groups[0].items[0].label = label;
                sidebar(d)
            };
            let past = shot::drawn_past_their_box(view(), size);
            assert!(past.is_empty(), "{past:?}");
            let texts = shot::texts_at(view(), size);
            let cut: Vec<_> = texts.iter().filter(|(_, t)| t.ends_with('…')).collect();
            assert_eq!(cut.len(), 2, "{texts:?}");
            for (b, t) in cut {
                // inside the card's padding, clear of the count
                assert!(b.x >= PAD && b.x + b.width <= WIDTH - PAD, "{t}: {b:?}");
            }
        }
    }

    /// AC-POLISH-5: nav rows 36 high and 38 apart, 14 px labels (the open one 600), 18 px icons;
    /// group headings stay UPPERCASE (owner) in `text_sub`, quieter than the rows' 80 % text.
    #[test]
    fn ac_polish_5_rows_are_38_apart_and_headings_upper_case() {
        use iced::font::Weight;
        assert_eq!((ROW_H, ROW_H + ROW_SPACE, GLYPH), (36.0, 38.0, 18.0));
        assert_eq!((LABEL.size, LABEL.weight), (14.0, Weight::Normal));
        assert_eq!((LABEL_ON.size, LABEL_ON.weight), (14.0, Weight::Semibold));
        assert_eq!(Role::PAGE.size, 28.0);
        let texts = shot::texts_at(sidebar(data(false, true)), Size::new(400.0, 600.0));
        let y = |t: &str| texts.iter().find(|(_, s)| s == t).unwrap().0.center_y();
        assert!(
            (y("Folders") - y("Timeline") - 38.0).abs() < 0.5,
            "{texts:?}"
        );
        assert!(texts.iter().any(|(_, t)| t == "LIBRARY"), "{texts:?}");
        // the heading is quieter than an idle row: text_sub's alpha under nav_ink's
        crate::themes::set(&crate::themes::SAPPHIRE);
        assert!(c().text_sub.a < themes::nav_ink().a);
    }

    /// AC-POLISH-6: the open row is a soft accent tint (16 % dark, 10 % light) with a 3 x 16
    /// accent bar at its start edge, mirrored right to left; the others have neither.
    #[test]
    fn ac_polish_6_the_open_row_is_a_tint_and_a_start_bar() {
        use crate::themes::{self, DAYLIGHT, SAPPHIRE};
        themes::set(&SAPPHIRE);
        assert_eq!(themes::selected().a, 0.16);
        assert_eq!(themes::selected().r, SAPPHIRE.c.accent.r);
        themes::set(&DAYLIGHT);
        assert_eq!(themes::selected().a, 0.10);
        themes::set(&SAPPHIRE);
        assert_eq!(BAR, (3.0, 16.0));
        let size = Size::new(WIDTH, 300.0);
        let accent = SAPPHIRE.c.accent.into_rgba8();
        for rtl in [false, true] {
            let _dir = crate::dir::scope(rtl);
            let px = shot::render(sidebar(data(false, true)), size.width as u32, 300);
            let w = size.width as usize;
            // the accent's pixels: only on the open row (Timeline, the first), at its start edge
            let hits: Vec<(usize, usize)> = (0..300 * w)
                .filter(|i| px[i * 4..i * 4 + 3] == accent[..3])
                .map(|i| (i % w, i / w))
                .collect();
            let (xs, ys): (Vec<_>, Vec<_>) = hits.iter().copied().unzip();
            assert!(!hits.is_empty(), "rtl {rtl}: no bar");
            let edge = PAD + BAR_INSET;
            let (lo, hi) = match rtl {
                false => (edge, edge + BAR.0 + 1.0),
                true => (WIDTH - edge - BAR.0 - 1.0, WIDTH - edge),
            };
            // (the open row's glyph is in the accent too: only count the bar's column)
            let bar_px: Vec<_> = hits
                .iter()
                .filter(|(x, _)| (*x as f32) >= lo - 1.0 && (*x as f32) <= hi)
                .collect();
            assert!(bar_px.len() >= 3 * 14, "rtl {rtl}: {} bar px", bar_px.len());
            let first_row =
                (PAD + 34.0 + ROW_SPACE) as usize..(PAD + 34.0 + ROW_SPACE + ROW_H) as usize;
            assert!(
                ys.iter().all(|y| first_row.contains(y)),
                "rtl {rtl}: {ys:?}"
            );
            let _ = xs;
        }
    }

    #[test]
    fn rows_send_their_message_and_the_card_is_its_width() {
        let size = Size::new(400.0, 600.0);
        // the second Library row: header 34 (toggle line) + one row 34, in its middle
        let got = shot::click(
            sidebar(data(false, true)),
            size,
            iced::Point::new(60.0, 8.0 + 34.0 + 34.0 + 17.0),
        );
        assert_eq!(got, vec![Msg::Go("Folders")]);
        let right = shot::right_edge(sidebar(data(false, true)), size);
        assert_eq!(right, WIDTH);
        assert_eq!(shot::right_edge(sidebar(data(true, true)), size), RAIL);
    }
}
