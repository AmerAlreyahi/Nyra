// Composition ported from OpenCircle (https://github.com/AmerAlreyahi/OpenCircle), src/features/settings/window.rs and pages/appearance.rs. MIT License, Copyright (c) 2026 Amer Zuher Alreyahi — see LICENSES/MIT-OpenCircle.txt. Lucidra modifications: GPL-3.0-or-later.
//! The left card's page list.

use super::*;
use iced::widget::column;

/// The left card: title, search, the grouped page list (or, while a query is typed, its
/// results), About at the foot.
pub(super) fn nav<'a>(
    state: &'a State,
    page: SettingsPage,
    s: &'static Strings,
) -> Element<'a, Message> {
    let title = container(text::text(DIALOG_TITLE, s.settings))
        .height(TITLE_H)
        .width(Fill)
        .padding([0.0, 12.0])
        .align_x(dir::start())
        .align_y(Center);
    let field = container(search_field(state, s)).padding(Padding {
        top: 4.0,
        right: 4.0,
        bottom: 8.0,
        left: 4.0,
    });
    // (the page list and the results slide into each other)
    let list_of = |find: &bool| -> Element<'a, Message> {
        let list = match find {
            true => results(state, s),
            false => pages(page, s),
        };
        scroll(list).height(Fill).into()
    };
    let list = match *state.settings_find.key() == state.find.open() {
        true => state.settings_find.view(state.now, list_of),
        false => list_of(&state.find.open()),
    };
    let about = nav_item(
        glyph_of(SettingsPage::About),
        s.settings_about,
        page == SettingsPage::About,
        Some(concat!(env!("CARGO_PKG_VERSION"))),
        Message::SettingsPage(SettingsPage::About),
    );
    let foot = column![hairline(), container(about).padding(Padding::ZERO.top(8.0))];
    container(column![title, field, list, foot])
        .width(NAV_W)
        .height(Fill)
        .padding(NAV_PAD)
        .style(|_| card(CARD_RADIUS))
        .into()
}

/// A group's head: its name in small capitals, in the secondary colour.
pub(super) fn group_head<'a>(label: &str) -> Element<'a, Message> {
    container(text::text(GROUP, label.to_uppercase()).color(c().text_sub))
        .height(28)
        .width(Fill)
        .padding([0.0, 10.0])
        .align_x(dir::start())
        .align_y(Center)
        .into()
}

/// The grouped page list.
pub(super) fn pages<'a>(page: SettingsPage, s: &'static Strings) -> Element<'a, Message> {
    let mut list = column![].spacing(2);
    for (i, (label, pages)) in groups(s).into_iter().enumerate() {
        list = list.push(group_head(label));
        for p in pages {
            list = list.push(page_item(p, page, s));
        }
        if i + 1 < 4 {
            list = list.push(Space::new().height(12));
        }
    }
    list.into()
}

pub(super) fn page_item<'a>(
    p: SettingsPage,
    open: SettingsPage,
    s: &'static Strings,
) -> Element<'a, Message> {
    let name = (settings_search::page_name(p))(s);
    nav_item(glyph_of(p), name, p == open, None, Message::SettingsPage(p))
}

/// A row of the page list: icon, name (and a quiet tail: the version); the open one on the
/// accent's soft fill, its icon in the accent.
pub(super) fn nav_item<'a>(
    glyph: Icon,
    label: &'a str,
    active: bool,
    tail: Option<&'a str>,
    on_press: Message,
) -> Element<'a, Message> {
    let mut parts: Vec<Element<'a, Message>> = vec![
        icon::icon(glyph, 18.0)
            .color(if active { c().accent } else { c().text_sub })
            .into(),
        // (cut with "…" before the tail or the card's edge)
        text::line(
            if active { NAV_ON } else { NAV },
            label,
            match active {
                true => c().text,
                false => nav_ink(),
            },
        ),
    ];
    if let Some(tail) = tail {
        parts.push(text::own(SMALL, tail).color(c().text_sub).into());
    }
    // (the open page: the soft tint and the 3 x 16 bar at the row's start, as the sidebar)
    let lead = container(lucidra_kit::sidebar::bar(active))
        .width(8)
        .align_x(dir::start());
    let line = container(
        dir::row([
            lead.into(),
            dir::row(parts).spacing(10).align_y(Center).into(),
        ])
        .align_y(Center),
    )
    .height(36)
    .align_y(Center);
    focus::press(
        button(line)
            .width(Fill)
            .padding(dir::pad(Padding {
                top: 0.0,
                right: 10.0,
                bottom: 0.0,
                left: 2.0,
            }))
            .style(move |_, status| {
                let hot = matches!(status, button::Status::Hovered | button::Status::Pressed);
                button::Style {
                    background: match (active, hot) {
                        (true, _) => Some(themes::selected().into()),
                        (false, true) => Some(c().hover.into()),
                        _ => None,
                    },
                    border: Border::default().rounded(8),
                    ..button::Style::default()
                }
            }),
        8.0,
        Some(on_press),
    )
    .into()
}
