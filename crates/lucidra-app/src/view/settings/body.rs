// Composition ported from OpenCircle (https://github.com/AmerAlreyahi/OpenCircle), src/features/settings/window.rs and pages/appearance.rs. MIT License, Copyright (c) 2026 Amer Zuher Alreyahi — see LICENSES/MIT-OpenCircle.txt. Lucidra modifications: GPL-3.0-or-later.
//! The right card: the page's body, its sections and the marks that point at a result.

use super::*;
use iced::widget::column;

/// The right card: the page scrolling under its title.
pub(super) fn body<'a>(
    state: &'a State,
    page: SettingsPage,
    s: &'static Strings,
) -> Element<'a, Message> {
    // (the page slides into the next one; a state the last update has not seen yet is drawn as is)
    let content = match *state.settings_pages.key() == page {
        true => state
            .settings_pages
            .view(state.now, |p| page_content(state, *p, s)),
        false => page_content(state, page, s),
    };
    container(content)
        .width(Fill)
        .height(Fill)
        .style(|_| card(CARD_RADIUS))
        .into()
}

/// The dialog's close button (owner 2026-12-22: on the frame's top end corner, outside the
/// scrolling page, so a section never sits under it; the dialog's last Tab stop).
pub(super) fn close_button<'a>(s: &'static Strings) -> Element<'a, Message> {
    lucidra_kit::tooltip::hint_for(
        Icon::Close,
        icon_button::icon_button(
            Icon::Close.glyph(),
            icon_button::State::default(),
            Some(Message::CloseModal),
        ),
        s.close,
        Why::Keys("Esc"),
        iced::widget::tooltip::Position::Bottom,
    )
}

/// One page of the dialog: its head and its sections, scrolled.
pub(super) fn page_content<'a>(
    state: &'a State,
    page: SettingsPage,
    s: &'static Strings,
) -> Element<'a, Message> {
    let name = (settings_search::page_name(page))(s);
    let head = container(
        column![
            text::text(PAGE_TITLE, name),
            lines(sub(LEAD, lead_of(page, s)))
        ]
        .spacing(4)
        .align_x(dir::start()),
    )
    .width(Fill)
    .padding(Padding {
        top: 24.0,
        right: PAGE_X,
        bottom: 0.0,
        left: PAGE_X,
    });
    let mark = state
        .mark
        .map(|(spot, _)| (spot, state.mark_fade.alpha(state.now)));
    let sections: Element<'a, Message> = match page {
        SettingsPage::Appearance => parted(appearance(state, mark, s)),
        SettingsPage::Library => parted(library(state, mark, s)),
        SettingsPage::Sources => parted(sources(mark, s)),
        SettingsPage::Player => parted(player(state, mark, s)),
        SettingsPage::Viewer => parted(viewer(state, mark, s)),
        SettingsPage::General => parted(general(state, mark, s)),
        SettingsPage::Shortcuts => parted(shortcuts(state, mark, s)),
        SettingsPage::Network => parted(network(state, mark, s)),
        SettingsPage::About => about(state, mark, s),
    };
    let page_body = column![head, sections].padding(Padding::ZERO.bottom(SECTION_Y));
    scroll(page_body).id(SETTINGS_PAGE_ID).height(Fill).into()
}

/// The page's sections, each in its own raised box (polish 2026-12-07, `PolishSettings-*.dc.html`:
/// white 3 % / navy 2.5 %, no border, `BOX_RADIUS`), `BOX_GAP` apart; the text sits `BOX_PAD` + the
/// mark's 8 px in from the box's edge.
pub(super) fn parted<'a>(sections: Vec<Element<'a, Message>>) -> Element<'a, Message> {
    let boxes = sections.into_iter().map(|section| {
        container(section)
            .width(Fill)
            .padding(BOX_PAD)
            .style(|_| container::Style {
                background: Some(themes::raised().into()),
                border: Border::default().rounded(BOX_RADIUS),
                ..container::Style::default()
            })
            .into()
    });
    column(boxes)
        .spacing(BOX_GAP)
        .padding(Padding {
            top: BOX_TOP,
            right: PAGE_X,
            bottom: 0.0,
            left: PAGE_X,
        })
        .into()
}

/// Wrapped lines at the reading start (right to left: at the right edge, each line in its own
/// direction). Not `kit::text::paragraph` here: inside the page's scroll area its right alignment
/// was applied twice and pushed the lines off the card.
pub(super) fn lines<'a>(line: iced::widget::Text<'a>) -> Element<'a, Message> {
    container(line).width(Fill).align_x(dir::start()).into()
}

/// The 1 px divider line.
pub(super) fn hairline<'a>() -> Element<'a, Message> {
    container(Space::new().width(Fill).height(1))
        .style(|_| container::Style::default().background(c().divider))
        .into()
}

/// A block a search hit may mark: its 8 px of room, the soft accent behind it while marked.
/// How marked `spot` is: the mark's strength when it is the marked one, else 0.
pub(super) fn marked_by(mark: Option<(Spot, f32)>, spot: Spot) -> f32 {
    mark.filter(|m| m.0 == spot).map_or(0.0, |m| m.1)
}

pub(super) fn markable<'a>(
    content: impl Into<Element<'a, Message>>,
    marked: f32,
) -> Element<'a, Message> {
    container(content)
        .width(Fill)
        .padding(MARK_PAD)
        .style(move |_| container::Style {
            background: (marked > 0.003).then(|| {
                let a = c().accent_soft;
                iced::Color {
                    a: a.a * marked.clamp(0.0, 1.0),
                    ..a
                }
                .into()
            }),
            border: Border::default().rounded(12),
            ..container::Style::default()
        })
        .into()
}

/// A section: its heading, its line, then what it holds.
pub(super) fn section<'a>(
    title: &'a str,
    desc: Option<&'a str>,
    content: Element<'a, Message>,
    marked: f32,
) -> Element<'a, Message> {
    let mut words = column![text::text(H2, title)]
        .spacing(4)
        .align_x(dir::start())
        .width(Fill);
    if let Some(desc) = desc {
        words = words.push(lines(sub(DESC, desc)));
    }
    markable(column![words, content].spacing(16), marked)
}

/// The small check of the one chosen (accent disc, check in the colour on it).
pub(super) fn check<'a>() -> Element<'a, Message> {
    container(icon::icon(Icon::Check, 11.0).color(on(c().accent)))
        .center(16)
        .style(|_| container::Style {
            background: Some(c().accent.into()),
            border: Border::default().rounded(8),
            ..container::Style::default()
        })
        .into()
}
