// SPDX-License-Identifier: GPL-3.0-or-later
//! The window's sections, top to bottom (the board's order): quick filters; recent searches
//! beside the typed-filter help; the actions. And the results that take their place once the
//! field holds text.
use iced::font::Weight;
use iced::widget::{Space, column, container};
use iced::{Center, Element, Fill, Length};
use lucidra_kit::icon::Icon;
use lucidra_kit::themes::c;
use lucidra_kit::tokens::Role;
use lucidra_kit::{dir, text};

use super::PAD_X;
use super::rows::{Look, glyph, head, press, role};
use crate::app::{Message, State};
use crate::i18n::Strings;
use crate::search_window::{self as sw, ACTS, CHIPS, Pick};

/// What the window holds while the field is empty.
pub(super) fn empty<'a>(state: &'a State, s: &'static Strings) -> Element<'a, Message> {
    let recents = state.settings.general.recent_searches.len();
    let lit = |p: Pick| state.search_sel == Some(sw::place_of(p, recents));
    column![
        quick(s, &lit),
        dir::row([
            container(recent(state, s, &lit)).width(Fill).into(),
            container(help(s)).width(Fill).into(),
        ])
        .spacing(40)
        .padding(iced::Padding {
            top: 18.0,
            right: PAD_X,
            bottom: 24.0,
            left: PAD_X,
        }),
        actions(state, s, &lit),
    ]
    .into()
}

/// The results: the Search page's own grid, count and layout switch, in the card.
pub(super) fn results<'a>(state: &'a State, s: &'static Strings) -> Element<'a, Message> {
    crate::view::search::page(state, s)
}

fn quick<'a>(s: &'static Strings, lit: &dyn Fn(Pick) -> bool) -> Element<'a, Message> {
    let chips = CHIPS.iter().enumerate().map(|(i, chip)| {
        let face = dir::row([
            glyph(chip.icon, 15.0, c().text_sub),
            text::text(role(13.0, Weight::Normal), (chip.label)(s)).into(),
        ])
        .spacing(6)
        .align_y(Center);
        press(
            face,
            Look {
                width: Length::Shrink,
                height: Length::Shrink,
                padding: [7.0, 14.0],
                radius: 999.0,
                chip: true,
            },
            lit(Pick::Chip(i)),
            Message::SearchPick(Pick::Chip(i)),
        )
    });
    // ponytail: one line (six chips fit 900 px); wrap them when the window can be narrower.
    container(column![
        head(s.sa_quick),
        Space::new().height(10),
        dir::row(chips).spacing(8),
    ])
    .padding(iced::Padding {
        top: 24.0,
        right: PAD_X,
        bottom: 8.0,
        left: PAD_X,
    })
    .into()
}

fn recent<'a>(
    state: &'a State,
    s: &'static Strings,
    lit: &dyn Fn(Pick) -> bool,
) -> Element<'a, Message> {
    let recents = &state.settings.general.recent_searches;
    let clear: Element<'a, Message> = match recents.is_empty() {
        true => Space::new().into(),
        false => press(
            text::text(role(13.0, Weight::Normal), s.l_clear).color(c().text_muted),
            Look {
                width: Length::Shrink,
                height: Length::Shrink,
                padding: [0.0, 6.0],
                radius: 6.0,
                chip: false,
            },
            false,
            Message::SearchForgetAll,
        ),
    };
    let top = dir::row([container(head(s.sa_recent)).width(Fill).into(), clear]).align_y(Center);
    let list: Element<'a, Message> = match recents.is_empty() {
        true => text::sub(role(13.0, Weight::Normal), s.sa_recent_none)
            .color(c().text_muted)
            .into(),
        false => column(recents.iter().enumerate().map(|(i, q)| {
            let face = dir::row([
                glyph(Icon::Clock, 16.0, c().text_muted),
                container(text::own(role(14.0, Weight::Normal), q.as_str()))
                    .width(Fill)
                    .into(),
            ])
            .spacing(12)
            .align_y(Center);
            let forget = press(
                glyph(Icon::Close, 14.0, c().text_muted),
                Look {
                    width: Length::Shrink,
                    height: Length::Shrink,
                    padding: [6.0, 6.0],
                    radius: 6.0,
                    chip: false,
                },
                false,
                Message::SearchForget(i),
            );
            dir::row([
                container(press(
                    face,
                    Look {
                        width: Fill,
                        height: Length::Fixed(36.0),
                        padding: [0.0, 6.0],
                        radius: 8.0,
                        chip: false,
                    },
                    lit(Pick::Recent(i)),
                    Message::SearchPick(Pick::Recent(i)),
                ))
                .width(Fill)
                .into(),
                forget,
            ])
            .align_y(Center)
            .into()
        }))
        .into(),
    };
    column![top, Space::new().height(10), list].into()
}

/// "Type to filter": the filters the search understands (`lucidra_library::search`), each with an
/// example; the words are the parser's own (AC-SA2-5).
fn help<'a>(s: &'static Strings) -> Element<'a, Message> {
    let code = Role {
        mono: true,
        ..role(13.0, Weight::Normal)
    };
    let line = |key: &'static str, example: &'static str| -> Element<'a, Message> {
        dir::row([
            container(text::text(code, key).color(c().accent))
                .width(90)
                .into(),
            text::own(role(13.0, Weight::Normal), example)
                .color(c().text_sub)
                .into(),
        ])
        .spacing(12)
        .height(30)
        .align_y(Center)
        .into()
    };
    column![
        head(s.sa_help),
        Space::new().height(10),
        line("type:", "photo · video · music"),
        line("artist:", "artist:\"Leo Rojas\""),
        line("year:", s.sa_h_year),
        line("folder:", "folder:Japanese"),
        line("is:", "is:favorite · is:screenshot"),
    ]
    .into()
}

fn actions<'a>(
    state: &'a State,
    s: &'static Strings,
    lit: &dyn Fn(Pick) -> bool,
) -> Element<'a, Message> {
    let rows = ACTS.iter().map(|(act, icon, label, keys)| {
        let keys = keys.and_then(|k| sw::keys_of(k, state.rtl(), s));
        let mut face = vec![
            glyph(*icon, 16.0, c().text_sub),
            container(text::text(role(14.0, Weight::Normal), label(s)))
                .width(Fill)
                .into(),
        ];
        if let Some(keys) = keys {
            face.push(
                text::own(role(12.0, Weight::Normal), keys)
                    .color(c().text_muted)
                    .into(),
            );
        }
        press(
            dir::row(face).spacing(12).align_y(Center),
            Look {
                width: Fill,
                height: Length::Fixed(34.0),
                padding: [0.0, 6.0],
                radius: 8.0,
                chip: false,
            },
            lit(Pick::Do(*act)),
            Message::SearchPick(Pick::Do(*act)),
        )
    });
    column![
        container(Space::new().width(Fill).height(1)).style(|_| container::Style {
            background: Some(c().divider.into()),
            ..container::Style::default()
        }),
        container(column![
            head(s.sa_do),
            Space::new().height(10),
            column(rows)
        ])
        .padding(iced::Padding {
            top: 18.0,
            right: PAD_X,
            bottom: 22.0,
            left: PAD_X,
        }),
    ]
    .into()
}
