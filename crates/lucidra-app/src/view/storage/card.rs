// SPDX-License-Identifier: GPL-3.0-or-later
//! The Storage card (AC-ACT-6c): the library's weight over the drives that hold it, split by
//! kind; Nyra's own data (thumbnail cache with Clear cache…, the catalog); and where the library
//! lives. Hung from the content card's bottom-start corner by `popover::snapped`.
// seam: TRASH-1 adds "Trash 130 MB · 30 days, then deleted · Empty Trash…" under the database
// row; the confirm for it follows `confirm` below. Hidden until it exists (spec ACT, AC-ACT-6g).
use iced::widget::{Space, column, container};
use iced::{Border, Center, Element, Fill, Length, Rectangle};
use lucidra_kit::button::{self as kbutton, Kind};
use lucidra_kit::icon::Icon;
use lucidra_kit::themes::c;
use lucidra_kit::tokens::{Role, fixed, radius};
use lucidra_kit::{dir, divider, text};

use super::drives;
use crate::activity::Msg as ActMsg;
use crate::app::{Message, State};
use crate::i18n::Strings;
use crate::storage::{Local, Msg, PlaceDetail, places};
use crate::view::activity::card::{WIDTH_STORAGE, frame};
use crate::view::activity::words::fmt_raw;
use crate::view::library::bytes;

fn smsg(m: Msg) -> Message {
    Message::Storage(m)
}

/// One segment of the kind bar and its legend entry.
struct Slice {
    name: &'static str,
    bytes: u64,
    ink: iced::Color,
}

fn slices(l: &Local, s: &'static Strings) -> Vec<Slice> {
    // (v0.2 indexes photos, videos and music only: "Other" appears only when something is in it)
    vec![
        Slice {
            name: s.l_photos,
            bytes: l.kinds[0],
            ink: fixed::STORAGE_PHOTOS,
        },
        Slice {
            name: s.videos,
            bytes: l.kinds[1],
            ink: c().accent,
        },
        Slice {
            name: s.music,
            bytes: l.kinds[2],
            ink: fixed::SUCCESS,
        },
        Slice {
            name: s.sto_other,
            bytes: 0,
            ink: c().text_muted,
        },
    ]
    .into_iter()
    .filter(|x| x.bytes > 0 || x.name != s.sto_other)
    .collect()
}

fn kind_bar<'a>(sl: &[Slice]) -> Element<'a, Message> {
    let total: u64 = sl.iter().map(|x| x.bytes).sum();
    let parts: Vec<Element<'a, Message>> = sl
        .iter()
        .filter(|x| x.bytes > 0 && total > 0)
        .map(|x| {
            let portion = ((x.bytes as f64 / total as f64) * 1000.0).round().max(1.0) as u16;
            let ink = x.ink;
            container(Space::new().height(8))
                .width(Length::FillPortion(portion))
                .style(move |_| container::Style {
                    background: Some(ink.into()),
                    ..container::Style::default()
                })
                .into()
        })
        .collect();
    container(dir::row(parts).spacing(2).height(8))
        .width(Fill)
        .clip(true)
        .style(|_| container::Style {
            background: Some(c().divider.into()),
            border: Border::default().rounded(radius::FULL),
            ..container::Style::default()
        })
        .into()
}

fn legend<'a>(sl: &[Slice], s: &'static Strings) -> Element<'a, Message> {
    let items: Vec<Element<'a, Message>> = sl
        .iter()
        .map(|x| {
            let ink = x.ink;
            let dot = container(Space::new().width(7).height(7)).style(move |_| container::Style {
                background: Some(ink.into()),
                border: Border::default().rounded(radius::FULL),
                ..container::Style::default()
            });
            dir::row([
                dot.into(),
                text::text(Role::META, x.name).color(c().text_sub).into(),
                text::own(Role::META_STRONG, bytes(x.bytes, s))
                    .color(c().text)
                    .into(),
            ])
            .spacing(6)
            .align_y(Center)
            .into()
        })
        .collect();
    iced::widget::row(dir::order(items))
        .spacing(14)
        .wrap()
        .vertical_spacing(6)
        .align_x(dir::start())
        .into()
}

/// "Nyra's own data": a figure at the end; a button after it where there is one.
fn own_row<'a>(
    name: &'a str,
    figure: String,
    button: Option<Element<'a, Message>>,
) -> Element<'a, Message> {
    let mut parts: Vec<Element<'a, Message>> = vec![
        text::text(Role::ROW_TITLE, name)
            .color(c().text)
            .width(Fill)
            .into(),
        text::own(Role::META, figure).color(c().text_sub).into(),
    ];
    if let Some(b) = button {
        parts.push(b);
    }
    dir::row(parts).spacing(12).align_y(Center).into()
}

fn dash(v: Option<u64>, s: &'static Strings) -> String {
    v.map_or_else(|| "—".to_string(), |n| bytes(n, s))
}

pub fn view<'a>(state: &'a State, s: &'static Strings, content: Rectangle) -> Element<'a, Message> {
    let empty = lucidra_library::Catalog::default();
    let cat = state.library.catalog.as_deref().unwrap_or(&empty);
    let ps = places(
        cat,
        &state.library.states,
        &state.storage,
        state.library.cache_used,
    );
    let Some(PlaceDetail::Local(l)) = ps.into_iter().next().map(|p| p.detail) else {
        return Space::new().into();
    };
    let sl = slices(&l, s);
    // "412 GB of 1 TB": the figure large, " of 1 TB" lighter (the template's own middle words)
    let mid = s.sto_of.split("{}").nth(1).unwrap_or(" / ");
    let mut head: Vec<Element<'a, Message>> = vec![
        text::own(
            Role {
                size: 20.0,
                weight: iced::font::Weight::Semibold,
                mono: false,
            },
            bytes(l.library(), s),
        )
        .color(c().text)
        .into(),
    ];
    if let Some(cap) = l.capacity {
        head.push(
            text::own(Role::CARD_HEADING, format!("{mid}{}", bytes(cap, s)))
                .color(c().text_sub)
                .into(),
        );
    }
    head.push(Space::new().width(Fill).into());
    head.push(
        text::text(Role::META, s.sto_yours)
            .color(c().text_sub)
            .into(),
    );
    let clear = kbutton::button(
        container(text::text(Role::CONTROL, s.sto_clear).color(c().text)).padding([5.0, 12.0]),
        Kind::Elevated,
        Some(smsg(Msg::AskClear)),
    );
    let mut col = column![
        dir::row(head)
            .spacing(8)
            .align_y(iced::alignment::Vertical::Bottom),
        kind_bar(&sl),
        legend(&sl, s),
        divider::divider(),
        text::text(Role::META_STRONG, s.sto_own).color(c().text_sub),
        own_row(s.sto_cache, dash(l.own.cache, s), Some(clear)),
        own_row(s.sto_db, dash(l.own.db, s), None),
    ]
    .spacing(12)
    .width(Fill)
    .align_x(dir::start());
    // Nyra's own Trash (30 days): what it holds, and Empty Trash… (asks first), from the record
    let sum = state.library.trash_summary;
    if sum.count > 0 {
        let empty = kbutton::button(
            container(text::text(Role::CONTROL, s.tr_empty_btn).color(c().text))
                .padding([5.0, 12.0]),
            Kind::Elevated,
            Some(Message::Trash(crate::trash::Msg::AskEmpty)),
        );
        col = col.push(own_row(
            s.trash,
            crate::trash::view::summary_of(sum, s),
            Some(empty),
        ));
    }
    col = col.push(divider::divider());
    col = col.push(text::text(Role::META_STRONG, s.sto_where).color(c().text_sub));
    for d in &l.drives {
        col = col.push(drives::row(d, s));
    }
    for d in &l.drives {
        if let Some(n) = drives::note(d, s) {
            col = col.push(n);
        }
    }
    col = col.push(kbutton::button(
        text::text(Role::CONTROL, s.sto_manage).color(c().accent),
        Kind::Quiet,
        Some(smsg(Msg::Manage)),
    ));
    let _ = (fmt_raw, ActMsg::Close);
    frame(Icon::Layers, s.storage, col.into(), WIDTH_STORAGE, content)
}
