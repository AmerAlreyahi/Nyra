// Composition ported from OpenCircle (https://github.com/AmerAlreyahi/OpenCircle), src/features/settings/window.rs and pages/appearance.rs. MIT License, Copyright (c) 2026 Amer Zuher Alreyahi — see LICENSES/MIT-OpenCircle.txt. Lucidra modifications: GPL-3.0-or-later.
//! The Settings search field and its results.

use super::*;
use iced::widget::column;

/// The search field: the glyph, the query, and at its end the key that reaches it (Ctrl+,) or,
/// once something is typed, the clear button; the rim turns to the accent while results show.
pub(super) fn search_field<'a>(state: &'a State, s: &'static Strings) -> Element<'a, Message> {
    let query = state.find.query.as_str();
    let typed = state.find.open();
    let input = text_input(s.settings_search, query)
        .id(SETTINGS_SEARCH_ID)
        .on_input(Message::SettingsSearch)
        .on_submit(Message::SettingsSearchGo)
        .font(text::font(FIELD))
        .size(text::size(FIELD))
        .line_height(text::LINE)
        .padding(0)
        // the glyph inside the field (as `kit::field::search`): an Arabic placeholder's first
        // letter may ink past the text's box into the glyph's gap instead of being cut
        .icon(text_input::Icon {
            font: icon::FONT,
            code_point: Icon::Search.glyph(),
            size: Some(16.0.into()),
            spacing: 8.0,
            side: match dir::rtl() {
                true => text_input::Side::Right,
                false => text_input::Side::Left,
            },
        })
        .align_x(dir::start())
        .style(|_, _| text_input::Style {
            background: Color::TRANSPARENT.into(),
            border: Border::default(),
            icon: c().text_sub,
            placeholder: c().text_sub,
            value: c().text,
            selection: c().accent_soft,
        });
    // (flow 7 §3.13: the edit menu)
    let input = lucidra_kit::context_menu::text_area(input, |at, sel, key| {
        Message::Ctx(crate::context::Msg::Open(
            crate::context::Place::Text(crate::context::Field::SettingsSearch, sel),
            at,
            key,
        ))
    });
    let end: Element<'a, Message> = match query.is_empty() {
        true => container(text::own(SMALL, "Ctrl ,").color(c().text_sub))
            .padding([1.0, 6.0])
            .style(|_| container::Style {
                border: Border::default().rounded(6).width(1).color(c().rim),
                ..container::Style::default()
            })
            .into(),
        false => lucidra_kit::tooltip::hint_for(
            Icon::Close,
            focus::press(
                button(icon::icon(Icon::Close, 16.0).color(c().text_sub))
                    .padding(0)
                    .style(|_, _| button::Style::default()),
                6.0,
                Some(Message::SettingsSearch(String::new())),
            ),
            s.search_clear,
            Why::Keys("Esc"),
            iced::widget::tooltip::Position::Bottom,
        ),
    };
    container(
        dir::row([container(input).width(Fill).into(), end])
            .spacing(8)
            .align_y(Center),
    )
    .height(FIELD_H)
    .width(Fill)
    .padding([0.0, 12.0])
    .align_y(Center)
    // (filled, no border, as the title bar's search; the accent edge while results show)
    .style(move |_| {
        let border = Border::default().rounded(lucidra_kit::field::PILL_RADIUS);
        container::Style {
            background: Some(lucidra_kit::field::pill_fill().into()),
            border: match typed {
                true => border.width(1).color(c().accent),
                false => border,
            },
            ..container::Style::default()
        }
    })
    .into()
}

/// The results in the page list's place: the "Results" head, the hits (or the empty line), a
/// hairline, then the keys and the count. Rows keep their height; the card's scroll takes any
/// overflow.
pub(super) fn results<'a>(state: &'a State, s: &'static Strings) -> Element<'a, Message> {
    let find = &state.find;
    let total = find.total();
    let mut list = column![].spacing(2);
    if total == 0 {
        let none = i18n::fmt(s.search_none, &[&find.query.trim()]);
        list = list.push(
            container(lines(sub(DESC, none)))
                .width(Fill)
                .padding([8.0, 10.0]),
        );
    }
    for (i, e) in find.shown().enumerate() {
        list = list.push(hit(i, e, i == find.at, &find.query, s));
    }
    let mut foot = vec![
        sub(SMALL, s.search_keys).into(),
        Space::new().width(Fill).into(),
    ];
    if total > 0 {
        foot.push(sub(SMALL, settings_search::results(total, s)).into());
    }
    let foot = container(dir::row(foot).spacing(6).align_y(Center)).padding(Padding {
        top: 10.0,
        right: 10.0,
        bottom: 4.0,
        left: 10.0,
    });
    column![
        container(group_head(s.search_results)).padding(Padding::ZERO.top(4.0)),
        list,
        container(hairline()).padding(Padding::ZERO.top(4.0)),
        foot
    ]
    .into()
}

/// One hit: the page's icon in a tile, the title with the matched words in the accent (two lines
/// at most, then "…"), where it lives below (a setting: its page; a page: its group); the chosen
/// one on the soft accent, its icon in the accent.
pub(super) fn hit<'a>(
    i: usize,
    e: &'static Entry,
    chosen: bool,
    query: &str,
    s: &'static Strings,
) -> Element<'a, Message> {
    let tile = container(icon::icon(glyph_of(e.page), 16.0).color(match chosen {
        true => c().accent,
        false => c().text_sub,
    }))
    .center(TILE)
    .style(|_| container::Style {
        background: Some(c().bg.into()),
        border: Border::default()
            .rounded(8)
            .width(1)
            .color(lucidra_kit::themes::edge()),
        ..container::Style::default()
    });
    let full = (e.title)(s);
    let title = clamp_lines(full, HIT_TEXT_W);
    let mut marks = settings_search::marks(full, query);
    // (a cut title keeps the marks that start before the cut, ended at it)
    let kept = title.len()
        - if title.len() < full.len() {
            '…'.len_utf8()
        } else {
            0
        };
    marks.retain_mut(|m| {
        m.1 = m.1.min(kept);
        m.0 < m.1
    });
    let crumb = match e.spot {
        Spot::Page => group_of(e.page, s),
        _ => (settings_search::page_name(e.page))(s),
    };
    let words = column![text::marked(FIELD, &title, &marks), sub(SMALL, crumb)]
        .spacing(2)
        .width(Fill)
        .align_x(dir::start());
    let row = dir::row([tile.into(), words.into()])
        .spacing(HIT_GAP)
        .align_y(Center);
    focus::press(
        button(row)
            .width(Fill)
            .padding([8.0, HIT_PAD_X])
            .style(move |_, status| {
                let hot = matches!(status, button::Status::Hovered | button::Status::Pressed);
                button::Style {
                    background: match (chosen, hot) {
                        (true, _) => Some(c().accent_soft.into()),
                        (false, true) => Some(c().hover.into()),
                        _ => None,
                    },
                    border: Border::default().rounded(10),
                    ..button::Style::default()
                }
            }),
        10.0,
        Some(Message::SettingsSearchPick(i)),
    )
    .into()
}

/// `title` as it fits in `HIT_LINES` lines `room` px wide (measured in the marks' bold, so a
/// marked title never takes a line more): as it is, or its longest start that does with "…".
pub(super) fn clamp_lines(title: &str, room: f32) -> Cow<'_, str> {
    let bold = text::weight(Weight::Bold);
    let size = text::size(FIELD);
    let fits = |t: &str| text::lines(t, size, bold, room) <= HIT_LINES;
    if fits(title) {
        return Cow::Borrowed(title);
    }
    let ends: Vec<usize> = title.char_indices().map(|(at, _)| at).collect();
    let with = |n: usize| format!("{}…", title[..ends[n]].trim_end());
    // the longest start that fits, by halving (shaping is the cost)
    let (mut lo, mut hi) = (0, ends.len() - 1);
    while lo < hi {
        let mid = (lo + hi).div_ceil(2);
        if fits(&with(mid)) {
            lo = mid
        } else {
            hi = mid - 1
        }
    }
    Cow::Owned(with(lo))
}
