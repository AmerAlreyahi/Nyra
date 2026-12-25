// SPDX-License-Identifier: GPL-3.0-or-later
//! The Trash page (`design/canvas/Trash.dc.html`, docs/specs/trash.md AC-TRASH-3, -7): the head
//! (title, "12 items · 486 MB", Restore all, Empty Trash…), one quiet line about the 30 days, and the
//! library's square grid of what Nyra moved to the OS trash, newest first, each with how long ago
//! and how many days are left. Selecting uses the library's own model and marks.
use std::rc::Rc;

use iced::widget::{Space, button, column, container, responsive};
use iced::{Alignment, Center, Element, Fill, Padding};
use lucidra_kit::button::{self as kb, Kind};
use lucidra_kit::glass_words::{self as gw, Tone};
use lucidra_kit::icon::{Icon, icon};
use lucidra_kit::text::{self, text};
use lucidra_kit::themes::c;
use lucidra_kit::tokens::{Role, fixed, media as m};
use lucidra_kit::{chrome, dir, focus, media, modal};

use super::{Msg, Trash, now_ms};
use crate::app::{Message, State};
use crate::grid::{Grid, Kind as RowKind, Metrics};
use crate::i18n::{self, Strings};
use crate::library::Thumb;
use crate::view::library::{PAD_X, group, page};

fn tm(m: Msg) -> Message {
    Message::Trash(m)
}

/// The board's grid: 1.4 : 1 cells, 16 × 10 apart, two lines of words under each.
pub const METRICS: Metrics = Metrics {
    mode: lucidra_core::settings::GridLayout::Square,
    target: 150.0,
    gap: 12.0,
    header: 0.0,
    label: 40.0,
    cell: 1.4,
    fill_last: false,
};

impl State {
    /// The page's grid for the width last reported, cached per width and row count.
    pub(crate) fn trash_grid(&self) -> Option<Rc<Grid>> {
        let w = self.trash.scroll.2;
        (w > 0.0).then(|| self.trash_grid_at(w))
    }

    fn trash_grid_at(&self, width: f32) -> Rc<Grid> {
        let key = (width.floor() as u32, self.trash.rows.len());
        if let Some((k, g)) = self.trash.grid.borrow().as_ref()
            && *k == key
        {
            return g.clone();
        }
        let g = Rc::new(Grid::build(
            key.1,
            |_| 1.0,
            &[],
            width.floor().max(1.0),
            METRICS,
        ));
        *self.trash.grid.borrow_mut() = Some((key, g.clone()));
        g
    }
}

/// "12 items · 486 MB" (Arabic counts one, two, a few and many apart: `words::items`), numbers
/// isolated left to right.
fn summary(t: &Trash, s: &Strings) -> String {
    summary_of(t.summary, s)
}

/// [`summary`] of a record's size (the Storage card's Trash row says it too).
pub fn summary_of(sum: lucidra_library::trash::Summary, s: &Strings) -> String {
    format!(
        "\u{2066}{} · {}\u{2069}",
        crate::view::library::items(sum.count as usize, s),
        crate::view::library::bytes(sum.bytes, s)
    )
}

/// How long ago, and how many days are left (the warning colour at 3 or fewer).
pub(crate) fn words(
    row: &lucidra_library::trash::Row,
    now: i64,
    s: &Strings,
) -> (String, String, bool) {
    let ago = Trash::days_ago(row.key.1, now);
    let hours = (now - row.key.1).max(0) / 3_600_000;
    let ago = match (ago, hours) {
        (0, 0) => s.tr_ago_now.to_string(),
        (0, _) => s.tr_ago_today.to_string(),
        (1, _) => s.tr_ago_yesterday.to_string(),
        (2, _) => s.tr_ago_two.to_string(),
        (n @ 3..=10, _) => i18n::fmt(s.tr_ago_few, &[&n]),
        (n, _) => i18n::fmt(s.tr_ago_days, &[&n]),
    };
    let left = Trash::days_left(row.key.1, now);
    let line = match left {
        0 => s.tr_left_today.to_string(),
        1 => s.tr_left_tomorrow.to_string(),
        2 => s.tr_left_two.to_string(),
        n @ 3..=10 => i18n::fmt(s.tr_left_few, &[&n]),
        n => i18n::fmt(s.tr_left_days, &[&n]),
    };
    (ago, line, left <= 3)
}

/// The page.
pub fn page_view<'a>(state: &'a State, s: &'static Strings) -> Element<'a, Message> {
    let t = &state.trash;
    let title = s.trash;
    if state.library.loading() {
        return page(title, None, Space::new().width(Fill).height(Fill).into());
    }
    if t.rows.is_empty() {
        return page(title, None, empty(s));
    }
    let end: Element<'a, Message> = match t.sel.active() {
        true => {
            let w = kb::dialog_width(&[s.sel_all, s.sel_done]);
            dir::row([
                text::sub(Role::NOTE, s.sel_hint).into(),
                kb::dialog(s.sel_all, w, Kind::Elevated, tm(Msg::All)),
                kb::dialog(s.sel_done, w, Kind::Accent, tm(Msg::Done)),
            ])
            .spacing(8)
            .align_y(Center)
            .into()
        }
        false => {
            // (a press while a job runs is ignored: `busy`)
            let w = kb::dialog_width(&[s.tr_restore_all, s.tr_empty_btn]);
            dir::row([
                kb::dialog(s.tr_restore_all, w, Kind::Elevated, tm(Msg::RestoreAll)),
                kb::dialog(s.tr_empty_btn, w, Kind::Danger, tm(Msg::AskEmpty)),
            ])
            .spacing(8)
            .align_y(Center)
            .into()
        }
    };
    let head_line = container(text::own(Role::NOTE, summary(t, s)).color(c().text_sub))
        .width(Fill)
        .align_x(dir::start())
        .padding([0.0, PAD_X]);
    let note = container(
        dir::row([
            icon(Icon::Clock, 14.0).color(c().text_muted).into(),
            text(Role::NOTE, format!("{} {}", s.tr_note, s.tr_note_d))
                .color(c().text_muted)
                .into(),
        ])
        .spacing(8)
        .align_y(Center),
    )
    .width(Fill)
    .align_x(dir::start())
    .padding([6.0, PAD_X]);
    let grid = responsive(move |size| grid_view(state, s, size));
    page(
        title,
        Some(end),
        column![head_line, note, grid]
            .width(Fill)
            .height(Fill)
            .into(),
    )
}

fn empty<'a>(s: &'static Strings) -> Element<'a, Message> {
    container(
        column![
            icon(Icon::Trash, 28.0).color(c().text_muted),
            text::text(Role::CARD_HEADING, s.tr_empty_title),
            text::sub(Role::ROW_DESC, s.tr_empty_d),
        ]
        .spacing(8)
        .align_x(Center),
    )
    .center(Fill)
    .into()
}

/// The virtual grid: only the rows on screen and one screen around them are built.
fn grid_view<'a>(state: &'a State, s: &'static Strings, size: iced::Size) -> Element<'a, Message> {
    let t = &state.trash;
    let width = (size.width - 2.0 * PAD_X - 8.0).max(120.0);
    let grid = state.trash_grid_at(width);
    let (y, h) = (
        t.scroll.0.clamp(0.0, (grid.height - size.height).max(0.0)),
        size.height,
    );
    let now = now_ms();
    let mut col = column![].width(Fill).align_x(dir::start());
    let shown = grid.visible((y - h).max(0.0), y + 2.0 * h);
    let top = shown.clone().next().map_or(grid.height, |i| grid.rows[i].y);
    col = col.push(Space::new().height(top));
    let mut bottom = top;
    for i in shown {
        let r = grid.rows[i];
        if r.y > bottom {
            col = col.push(Space::new().height(r.y - bottom));
        }
        if let RowKind::Tiles { items } = r.kind {
            let tiles: Vec<Element<'a, Message>> = (items.0..items.1)
                .map(|k| tile(state, s, k as usize, grid.widths[k as usize], r.h, now))
                .collect();
            col = col.push(dir::row(tiles).spacing(METRICS.gap).height(r.h));
        }
        bottom = r.y + r.h;
    }
    col = col.push(Space::new().height((grid.height - bottom).max(0.0)));
    iced::widget::scrollable(container(col).padding(Padding {
        top: 0.0,
        right: PAD_X,
        bottom: 24.0,
        left: PAD_X,
    }))
    .direction(iced::widget::scrollable::Direction::Vertical(
        iced::widget::scrollable::Scrollbar::hidden(),
    ))
    .on_scroll(move |v| {
        tm(Msg::Scrolled(
            v.absolute_offset().y,
            v.bounds().height,
            (v.bounds().width - 2.0 * PAD_X - 8.0).max(120.0),
        ))
    })
    .width(Fill)
    .height(Fill)
    .into()
}

/// One tile: the picture at 82 %, its name, "Deleted … · N days left".
fn tile<'a>(
    state: &'a State,
    s: &'static Strings,
    i: usize,
    w: f32,
    h: f32,
    now: i64,
) -> Element<'a, Message> {
    let t = &state.trash;
    let row = &t.rows[i];
    let key = t.keys[i];
    let pic_h = h - METRICS.label;
    let offline = t.offline.contains(&row.key);
    let handle = row
        .content_id
        .and_then(|id| match state.library.thumbs.peek(&id) {
            Some(Thumb::Picture { handle, .. }) => Some(handle.clone()),
            _ => None,
        });
    let pic: Element<'a, Message> = match handle {
        Some(hd) => media::clip(
            media::picture(hd)
                .width(w)
                .height(pic_h)
                .border_radius(m::TILE_RADIUS)
                .content_fit(iced::ContentFit::Cover)
                .opacity(if offline { 0.4_f32 } else { 0.82_f32 }),
        ),
        None => crate::view::library::blank(w, pic_h, if offline { 0.4_f32 } else { 0.82_f32 }, {
            icon(Icon::Picture, 22.0).color(c().text_muted).into()
        }),
    };
    let selecting = t.sel.active();
    let pic = lucidra_kit::anim::Reactive::new(pic, lucidra_kit::anim::Look::MEDIA)
        .radius(m::TILE_RADIUS)
        .pick(lucidra_kit::anim::Pick {
            selecting,
            selected: t.sel.has(&key),
            ring: !offline,
            press: tm(Msg::Check(i)),
        });
    let press = (!offline).then(|| tm(Msg::Press(i)));
    let b = button(pic)
        .padding(0)
        .width(w)
        .height(pic_h)
        .style(|_, _| button::Style::default());
    let stop = focus::press(b, m::TILE_RADIUS, press)
        .keys(move |k, mods| crate::select::Act::of(k, mods).map(|a| tm(Msg::Key(i, a))));
    let name = row
        .key
        .0
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let (ago, left, warn) = words(row, now, s);
    let line2 = match offline {
        true => s.tr_offline.to_string(),
        false => format!("{ago} · {left}"),
    };
    let colour = if warn && !offline {
        fixed::WARN
    } else {
        c().text_muted
    };
    let words = column![
        text::own(Role::LABEL, format!("\u{2066}{name}\u{2069}"))
            .wrapping(iced::widget::text::Wrapping::None),
        text::own(Role::META, line2)
            .color(colour)
            .wrapping(iced::widget::text::Wrapping::None),
    ]
    .spacing(2);
    column![
        stop,
        container(words)
            .width(w)
            .height(METRICS.label)
            .clip(true)
            .align_x(dir::start())
            .padding(Padding::ZERO.top(6))
    ]
    .into()
}

/// The glass pill while rows are selected: "N selected · ↶ Restore · ✕".
pub fn pill<'a>(state: &'a State, s: &'static Strings) -> Element<'a, Message> {
    let t = &state.trash;
    if !t.sel.active() || !t.open {
        return Space::new().into();
    }
    let bar = chrome::bar(vec![
        vec![
            container(text(Role::CTA, t.sel.label()).color(c().text))
                .padding([0.0, 8.0])
                .into(),
        ],
        vec![
            gw::word(s.tr_restore, Tone::Strong, tm(Msg::Restore)),
            gw::close(tm(Msg::Done)),
        ],
    ]);
    container(iced::widget::opaque(bar))
        .width(Fill)
        .height(Fill)
        .center_x(Fill)
        .align_bottom(Fill)
        .padding(Padding::ZERO.bottom(20.0))
        .into()
}

/// A note line (what was restored or deleted), glass, over the bottom of the page.
pub fn note<'a>(state: &'a State) -> Element<'a, Message> {
    match state.trash.note.as_ref().filter(|_| state.trash.open) {
        None => Space::new().into(),
        Some((_, line)) => container(lucidra_kit::toast::toast(
            line.as_str(),
            lucidra_kit::toast::Tone::Neutral,
            lucidra_kit::tokens::radius::CARD,
        ))
        .width(Fill)
        .height(Fill)
        .center_x(Fill)
        .align_bottom(Fill)
        .padding(Padding::ZERO.bottom(76.0))
        .into(),
    }
}

/// The Empty Trash card: flat, no "Don't ask again" (it cannot be undone).
pub fn empty_card<'a>(state: &'a State, s: &'static Strings) -> Element<'a, Message> {
    let t = &state.trash;
    let n = t
        .rows
        .iter()
        .filter(|r| !t.offline.contains(&r.key))
        .count();
    let bytes: u64 = t.rows.iter().map(|r| r.size).sum();
    let body = i18n::fmt(
        s.tr_confirm_body,
        &[&group(n as u64), &crate::view::library::bytes(bytes, s)],
    );
    let row = focus::press(
        button(
            dir::row([
                icon(Icon::Trash, 16.0).color(fixed::DANGER).into(),
                column![
                    text(Role::CONTROL, s.tr_confirm_action).color(fixed::DANGER),
                    text::own(Role::ROW_DESC, body).color(c().text_sub),
                ]
                .into(),
            ])
            .spacing(12)
            .align_y(Alignment::Start),
        )
        .padding([8.0, 10.0])
        .width(Fill)
        .style(|_, status| button::Style {
            background: Some(match status {
                button::Status::Hovered | button::Status::Pressed => c().hover.into(),
                _ => iced::Color::TRANSPARENT.into(),
            }),
            border: iced::Border::default().rounded(10),
            ..button::Style::default()
        }),
        10.0,
        Some(tm(Msg::ConfirmEmpty)),
    );
    let foot = dir::row([
        text(Role::ROW_DESC, s.tr_confirm_foot)
            .color(c().text_muted)
            .into(),
        Space::new().width(Fill).into(),
        kb::cancel(kb::label(s.m_cancel), Kind::Quiet, tm(Msg::Cancel)),
    ])
    .align_y(Center);
    let body = column![
        container(text::own(
            Role::CARD_HEADING,
            s.tr_confirm_title.to_string()
        ))
        .width(Fill)
        .align_x(dir::start())
        .padding([0.0, 4.0]),
        row,
        lucidra_kit::divider::divider(),
        foot,
    ]
    .spacing(lucidra_kit::tokens::space::GAP);
    modal::card(container(body).padding(10), crate::select::view::CARD_W)
}
