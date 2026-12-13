// Composition ported from OpenCircle (https://github.com/AmerAlreyahi/OpenCircle), src/features/settings/window.rs and pages/appearance.rs. MIT License, Copyright (c) 2026 Amer Zuher Alreyahi — see LICENSES/MIT-OpenCircle.txt. Lucidra modifications: GPL-3.0-or-later.
//! The Settings dialog (ADR 0007, `design/canvas/SettingsIdea2-TwinCards*.dc.html`): one rounded
//! frame centred over the dimmed window, two cards in it. The left card: the "Settings" title, the
//! search field under it, the grouped page list, About and the version at its foot. The right
//! card: the chosen page (title, one line, sections parted by spacing and one hairline), the close
//! button in its corner. While the field holds a query its results take the page list's place in
//! the left card, never over the page (owner, 2026-12-06:
//! `design/canvas/SettingsIdea2-Search-InCard.dc.html`). One selection language throughout: an
//! accent outline and a small check.
//!
//! Tab walks the tree in order: the search field, the page list, the page, the close button (it is
//! the last layer of the right card).
use iced::font::Weight;
use std::borrow::Cow;

pub use super::settings_mode::{MODE_ORDER, lists_colour_themes, mode_words};
use iced::widget::{Space, button, column, container, opaque, stack, text_input};
use iced::{Border, Center, Color, Element, Fill, Padding};
use lucidra_core::settings::{Density, GlassStyle, ReplayGain, ThemeMode};
use lucidra_kit::button::Kind;
use lucidra_kit::card::grid_spaced;
use lucidra_kit::icon::{self, Icon};
use lucidra_kit::icon_button;
use lucidra_kit::scroll::scroll;
use lucidra_kit::segmented;
use lucidra_kit::setting_row;
use lucidra_kit::text::{self, sub};
use lucidra_kit::theme_preview::mini_window;
use lucidra_kit::themes::{self, THEMES, Theme, c, on};
use lucidra_kit::tokens::Role;
use lucidra_kit::tooltip::Why;
use lucidra_kit::{dir, empty_state, focus};

use crate::app::{Message, SETTINGS_PAGE_ID, SETTINGS_SEARCH_ID, SettingsPage, State};
use crate::i18n::{self, Strings};
use crate::player::Msg as PlayerMsg;
use crate::settings_search::{self, Entry, SERVERS, Spot};

/// The frame at its largest (it shrinks with the window), its corners and padding, the gap
/// between its cards, and the room kept round it.
const FRAME: (f32, f32) = (1044.0, 780.0);
const FRAME_RADIUS: f32 = 24.0;
const FRAME_PAD: f32 = 12.0;
const GAP: f32 = 12.0;
const MARGIN: f32 = 24.0;
/// The cards: the page list's width, their corners and the list card's padding.
const NAV_W: f32 = 240.0;
const CARD_RADIUS: f32 = 18.0;
const NAV_PAD: f32 = 8.0;
/// The search field's height, the title's.
const FIELD_H: f32 = 36.0;
const TITLE_H: f32 = 44.0;
/// A result row: its icon tile, its padding across, the gap after the tile, and the most lines
/// its title takes (then "…").
const TILE: f32 = 32.0;
const HIT_PAD_X: f32 = 10.0;
const HIT_GAP: f32 = 10.0;
const HIT_LINES: usize = 2;
/// The room a result's title wraps in: the card's inside less the row's padding and tile.
const HIT_TEXT_W: f32 = NAV_W - 2.0 * NAV_PAD - 2.0 * HIT_PAD_X - TILE - HIT_GAP;
/// The page's side padding and a section's room above and below (a section's own 8 px
/// highlight padding inside it).
const PAGE_X: f32 = 36.0;
const MARK_PAD: f32 = 8.0;
const SECTION_Y: f32 = 32.0;
/// A section's raised box: its padding (+ the mark's 8 = 20 to the text), corners, the gap
/// between boxes and the room between the page's head and the first box.
const BOX_PAD: f32 = 12.0;
const BOX_RADIUS: f32 = 16.0;
const BOX_GAP: f32 = 16.0;
const BOX_TOP: f32 = 24.0;
/// The theme cards' columns and preview heights, the gap between cards.
const MODE_COLUMNS: usize = 4;
/// A preview card's label with a quiet line: the name's line and room for two lines under it.
const PREVIEW_LABEL_H_WITH_LINE: f32 = 24.0 + 2.0 + 2.0 * 16.0 + 2.0 + 4.0;
const THEME_COLUMNS: usize = 5;
const MODE_PREVIEW_H: f32 = 104.0;
const THEME_PREVIEW_H: f32 = 68.0;
const CARD_GAP: f32 = 16.0;

const fn role(size: f32, weight: Weight) -> Role {
    Role {
        size,
        weight,
        mono: false,
    }
}

/// The design's type (`.an`, `.pg h1`, `.lead`, `.sec h2`, `.sd`, `.op`, `.lr`, the results).
const DIALOG_TITLE: Role = role(16.0, Weight::Semibold);
const NAV: Role = role(14.0, Weight::Normal);
const NAV_ON: Role = role(14.0, Weight::Semibold);
const GROUP: Role = role(11.0, Weight::Medium);
/// Polish 2026-12-07 (proposal §3.3): the Settings page head 24 / 600 over a 14 px line.
const PAGE_TITLE: Role = role(24.0, Weight::Semibold);
const LEAD: Role = role(14.0, Weight::Normal);
const H2: Role = role(15.0, Weight::Semibold);
const DESC: Role = role(13.0, Weight::Normal);
const OPTION: Role = role(13.0, Weight::Medium);
const CHOICE: Role = role(14.0, Weight::Medium);
const FIELD: Role = role(14.0, Weight::Normal);
const SMALL: Role = role(12.0, Weight::Normal);

/// The page list's groups (ADR 0007): App · Library · Playback · System; About sits at the foot.
fn groups(s: &'static Strings) -> [(&'static str, [SettingsPage; 2]); 4] {
    use SettingsPage::*;
    [
        (s.grp_app, [General, Appearance]),
        (s.grp_library, [Library, Sources]),
        (s.grp_playback, [Viewer, Player]),
        (s.grp_system, [Shortcuts, Network]),
    ]
}

fn group_of(page: SettingsPage, s: &'static Strings) -> &'static str {
    use SettingsPage::*;
    match page {
        General | Appearance | About => s.grp_app,
        Library | Sources => s.grp_library,
        Viewer | Player => s.grp_playback,
        Shortcuts | Network => s.grp_system,
    }
}

fn glyph_of(page: SettingsPage) -> Icon {
    match page {
        SettingsPage::General => Icon::SlidersHorizontal,
        SettingsPage::Appearance => Icon::Palette,
        SettingsPage::Library => Icon::Folder,
        SettingsPage::Sources => Icon::Server,
        SettingsPage::Viewer => Icon::Picture,
        SettingsPage::Player => Icon::Play,
        SettingsPage::Shortcuts => Icon::Keyboard,
        SettingsPage::Network => Icon::Shield,
        SettingsPage::About => Icon::Info,
    }
}

fn lead_of(page: SettingsPage, s: &'static Strings) -> &'static str {
    match page {
        SettingsPage::General => s.page_general,
        SettingsPage::Appearance => s.page_appearance,
        SettingsPage::Library => s.page_library,
        SettingsPage::Sources => s.page_sources,
        SettingsPage::Viewer => s.page_viewer,
        SettingsPage::Player => s.page_player,
        SettingsPage::Shortcuts => s.page_shortcuts,
        SettingsPage::Network => s.page_network,
        SettingsPage::About => s.page_about,
    }
}

/// The page list's colour for a page that is not open: the text at 80 %, as the library's sidebar
/// (`themes::nav_ink`, polish 2026-12-07).
fn nav_ink() -> Color {
    themes::nav_ink()
}

/// A card in the frame: `widget`, no edge (polish 2026-12-07: cards part by tone; the OLED edge
/// as every floating card, `themes::card_edge`).
fn card(radius: f32) -> container::Style {
    lucidra_kit::floating_card::card_style(radius)
}

/// The frame: the window's tone, no edge (AC-UXF-10).
fn frame_style() -> container::Style {
    let border = Border::default().rounded(FRAME_RADIUS);
    container::Style {
        background: Some(themes::window().into()),
        border,
        ..container::Style::default()
    }
}

/// The dialog: the frame (centred, at most `FRAME`) and its two cards.
pub fn view<'a>(state: &'a State, page: SettingsPage, s: &'static Strings) -> Element<'a, Message> {
    let cards = dir::row([nav(state, page, s), body(state, page, s)])
        .spacing(GAP)
        .height(Fill);
    let frame = container(cards)
        .padding(FRAME_PAD)
        .width(Fill)
        .height(Fill)
        .max_width(FRAME.0)
        .max_height(FRAME.1)
        .style(|_| frame_style());
    // (only the frame takes presses: one on the dim round it closes the dialog)
    container(opaque(frame)).padding(MARGIN).center(Fill).into()
}

/// The left card: title, search, the grouped page list (or, while a query is typed, its
/// results), About at the foot.
fn nav<'a>(state: &'a State, page: SettingsPage, s: &'static Strings) -> Element<'a, Message> {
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
fn group_head<'a>(label: &str) -> Element<'a, Message> {
    container(text::text(GROUP, label.to_uppercase()).color(c().text_sub))
        .height(28)
        .width(Fill)
        .padding([0.0, 10.0])
        .align_x(dir::start())
        .align_y(Center)
        .into()
}

/// The grouped page list.
fn pages<'a>(page: SettingsPage, s: &'static Strings) -> Element<'a, Message> {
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

fn page_item<'a>(p: SettingsPage, open: SettingsPage, s: &'static Strings) -> Element<'a, Message> {
    let name = (settings_search::page_name(p))(s);
    nav_item(glyph_of(p), name, p == open, None, Message::SettingsPage(p))
}

/// A row of the page list: icon, name (and a quiet tail: the version); the open one on the
/// accent's soft fill, its icon in the accent.
fn nav_item<'a>(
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

/// The search field: the glyph, the query, and at its end the key that reaches it (Ctrl+,) or,
/// once something is typed, the clear button; the rim turns to the accent while results show.
fn search_field<'a>(state: &'a State, s: &'static Strings) -> Element<'a, Message> {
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
fn results<'a>(state: &'a State, s: &'static Strings) -> Element<'a, Message> {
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
fn hit<'a>(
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
fn clamp_lines(title: &str, room: f32) -> Cow<'_, str> {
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

/// The right card: the page scrolling under its title, the close button in the top end corner
/// (the card's last layer: the last Tab stop).
fn body<'a>(state: &'a State, page: SettingsPage, s: &'static Strings) -> Element<'a, Message> {
    // (the page slides into the next one; a state the last update has not seen yet is drawn as is)
    let content = match *state.settings_pages.key() == page {
        true => state
            .settings_pages
            .view(state.now, |p| page_content(state, *p, s)),
        false => page_content(state, page, s),
    };
    let close = lucidra_kit::tooltip::hint_for(
        Icon::Close,
        icon_button::icon_button(
            Icon::Close.glyph(),
            icon_button::State::default(),
            Some(Message::CloseModal),
        ),
        s.close,
        Why::Keys("Esc"),
        iced::widget::tooltip::Position::Bottom,
    );
    let close = container(close).padding(12).width(Fill).align_x(dir::end());
    container(stack![content, close].width(Fill).height(Fill))
        .width(Fill)
        .height(Fill)
        .style(|_| card(CARD_RADIUS))
        .into()
}

/// One page of the dialog: its head and its sections, scrolled.
fn page_content<'a>(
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
    let sections = match page {
        SettingsPage::Appearance => appearance(state, mark, s),
        SettingsPage::Library => library(state, mark, s),
        SettingsPage::Sources => sources(mark, s),
        SettingsPage::Player => player(state, mark, s),
        SettingsPage::Viewer => viewer(state, mark, s),
        _ => vec![
            container(empty_state::small(glyph_of(page), s.arrives_later, None))
                .padding([8.0, 0.0])
                .into(),
        ],
    };
    let page_body = column![head, parted(sections)].padding(Padding::ZERO.bottom(SECTION_Y));
    scroll(page_body).id(SETTINGS_PAGE_ID).height(Fill).into()
}

/// The page's sections, each in its own raised box (polish 2026-12-07, `PolishSettings-*.dc.html`:
/// white 3 % / navy 2.5 %, no border, `BOX_RADIUS`), `BOX_GAP` apart; the text sits `BOX_PAD` + the
/// mark's 8 px in from the box's edge.
fn parted<'a>(sections: Vec<Element<'a, Message>>) -> Element<'a, Message> {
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
fn lines<'a>(line: iced::widget::Text<'a>) -> Element<'a, Message> {
    container(line).width(Fill).align_x(dir::start()).into()
}

/// The 1 px divider line.
fn hairline<'a>() -> Element<'a, Message> {
    container(Space::new().width(Fill).height(1))
        .style(|_| container::Style::default().background(c().divider))
        .into()
}

/// A block a search hit may mark: its 8 px of room, the soft accent behind it while marked.
/// How marked `spot` is: the mark's strength when it is the marked one, else 0.
fn marked_by(mark: Option<(Spot, f32)>, spot: Spot) -> f32 {
    mark.filter(|m| m.0 == spot).map_or(0.0, |m| m.1)
}

fn markable<'a>(content: impl Into<Element<'a, Message>>, marked: f32) -> Element<'a, Message> {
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
fn section<'a>(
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
fn check<'a>() -> Element<'a, Message> {
    container(icon::icon(Icon::Check, 11.0).color(on(c().accent)))
        .center(16)
        .style(|_| container::Style {
            background: Some(c().accent.into()),
            border: Border::default().rounded(8),
            ..container::Style::default()
        })
        .into()
}

/// The outlined choice every picker uses: the accent outline round the chosen one, a soft fill
/// under the cursor.
fn chooser<'a>(
    content: impl Into<Element<'a, Message>>,
    padding: Padding,
    radius: f32,
    chosen: bool,
    on_press: Message,
) -> Element<'a, Message> {
    focus::press(
        button(content)
            .width(Fill)
            .padding(padding)
            .style(move |_, status| {
                let hot = matches!(status, button::Status::Hovered | button::Status::Pressed);
                // (OLED has no outline: the chosen one is a faint white fill, AC-OLED-4 / -5)
                let oled = themes::oled();
                button::Style {
                    background: match (chosen, hot) {
                        (true, _) if oled => Some(themes::selected().into()),
                        (false, true) => Some(c().hover.into()),
                        _ => None,
                    },
                    border: Border::default().rounded(radius).width(1.5).color(
                        match chosen && !oled {
                            true => c().accent,
                            false => Color::TRANSPARENT,
                        },
                    ),
                    ..button::Style::default()
                }
            }),
        radius,
        Some(on_press),
    )
    .into()
}

/// A preview card (`.op`): the tiny window, then its name (and a quiet line), the check.
fn preview_card<'a>(
    preview: Element<'a, Message>,
    name: &'a str,
    desc: Option<&'a str>,
    chosen: bool,
    on_press: Message,
) -> Element<'a, Message> {
    // the name, then the check at the end of the same line; a quiet line goes UNDER them (four mode
    // cards in a row are narrow: beside the name it squeezed the check into an oval and, in Arabic,
    // wrapped out of the card), room kept for two lines so every card of a row is as tall
    let mut head: Vec<Element<'a, Message>> = vec![text::text(OPTION, name).into()];
    head.push(Space::new().width(Fill).into());
    if chosen {
        head.push(check());
    }
    let head = container(dir::row(head).spacing(6).align_y(Center)).height(24);
    let label = match desc {
        Some(desc) => container(column![head, lines(sub(DESC, desc))].spacing(2))
            .height(PREVIEW_LABEL_H_WITH_LINE)
            .padding(Padding {
                top: 2.0,
                right: 6.0,
                bottom: 4.0,
                left: 6.0,
            }),
        None => container(head.height(28).align_y(Center)).padding(Padding {
            top: 0.0,
            right: 6.0,
            bottom: 4.0,
            left: 6.0,
        }),
    };
    chooser(
        column![preview, label].spacing(6),
        Padding {
            top: 4.0,
            right: 4.0,
            bottom: 0.0,
            left: 4.0,
        },
        14.0,
        chosen,
        on_press,
    )
}

/// A choice row (`.lr`): its name, a quiet second name, the check.
fn choice_row<'a>(
    name: &'a str,
    second: Option<&'a str>,
    chosen: bool,
    on_press: Message,
) -> Element<'a, Message> {
    let mut parts: Vec<Element<'a, Message>> = vec![text::own(CHOICE, name).into()];
    if let Some(second) = second {
        parts.push(sub(DESC, second).into());
    }
    parts.push(Space::new().width(Fill).into());
    if chosen {
        parts.push(check());
    }
    chooser(
        container(dir::row(parts).spacing(10).align_y(Center))
            .height(40)
            .align_y(Center),
        Padding::from([0.0, 12.0]),
        12.0,
        chosen,
        on_press,
    )
}

/// `p` % as the interface size rows write it (Auto's 90–150 in 5 % steps: static text).
fn percent_label(p: u32) -> &'static str {
    const LABELS: [&str; 13] = [
        "90%", "95%", "100%", "105%", "110%", "115%", "120%", "125%", "130%", "135%", "140%",
        "145%", "150%",
    ];
    let i = (p.clamp(90, 150) - 90) / 5;
    LABELS[i as usize]
}

/// Choice rows two to a line.
fn pairs<'a>(rows: Vec<Element<'a, Message>>) -> Element<'a, Message> {
    let mut out = column![].spacing(8);
    let mut rows = rows.into_iter().peekable();
    while rows.peek().is_some() {
        let mut line: Vec<Element<'a, Message>> = rows.by_ref().take(2).collect();
        if line.len() < 2 {
            line.push(Space::new().width(Fill).into());
        }
        out = out.push(dir::row(line).spacing(16));
    }
    out.into()
}

/// Settings › Appearance › Glass (spec glass-styles.md AC-GS-1): the design has no row for it (a
/// listed difference). Shows the style in use, so the OLED look's own default is selected (AC-GS-9).
pub fn glass_section<'a>(
    state: &'a State,
    mark: Option<(Spot, f32)>,
    s: &'static Strings,
) -> Element<'a, Message> {
    section(
        s.glass,
        Some(s.glass_d),
        segmented::segmented(
            &[
                (GlassStyle::Tinted, s.glass_tinted),
                (GlassStyle::Liquid, s.glass_liquid),
                (GlassStyle::Smoked, s.glass_smoked),
            ],
            state.glass_style(),
            state.glass_style(),
            1.0,
            Message::Glass,
        ),
        marked_by(mark, Spot::Glass),
    )
}

/// Appearance (OpenCircle `pages/appearance.rs`, ADR 0007): Mode, Colour theme (one for light,
/// one for dark), Language, Motion, Layout. No Accent section: the accent belongs to the colour
/// theme (`kit::themes::accent`), there is no accent of its own to pick.
fn appearance<'a>(
    state: &'a State,
    mark: Option<(Spot, f32)>,
    s: &'static Strings,
) -> Vec<Element<'a, Message>> {
    let a = &state.settings.appearance;
    let mode = section(
        s.mode,
        Some(s.mode_d),
        mode_cards(state, s),
        marked_by(mark, Spot::Mode),
    );
    // (AC-OLED-2: OLED ignores the colour themes; one muted line says so instead of the lists)
    let (themes_note, themes_body): (_, Element<'a, Message>) = match lists_colour_themes(a.mode) {
        false => (None, lines(sub(DESC, s.colour_theme_oled))),
        true => (
            Some(s.colour_theme_d),
            column![
                themes_group(&a.light_theme, true, s.when_light, s),
                themes_group(&a.dark_theme, false, s.when_dark, s),
            ]
            .spacing(24)
            .into(),
        ),
    };
    let themes = section(
        s.colour_theme,
        themes_note,
        themes_body,
        marked_by(mark, Spot::Themes),
    );
    let now = state.lang();
    let languages = i18n::CHOICES
        .iter()
        .map(|l| {
            let own = l.language().endonym;
            let named = match l.code() {
                "ar" => s.lang_arabic,
                _ => s.lang_english,
            };
            let second = (named != own).then_some(named);
            choice_row(own, second, *l == now, Message::Language(*l))
        })
        .collect();
    let language = section(
        s.sec_language,
        Some(s.app_language_d),
        pairs(languages),
        marked_by(mark, Spot::Language),
    );
    let motion_row = dir::row([
        column![
            text::text(CHOICE, s.reduce_motion),
            lines(sub(DESC, s.reduce_motion_d))
        ]
        .spacing(2)
        .width(Fill)
        .align_x(dir::start())
        .into(),
        container(segmented::boolean(
            s.reduce_motion,
            [s.off, s.on],
            a.reduce_motion,
            Message::ReduceMotion,
        ))
        .width(56)
        .into(),
    ])
    .spacing(16)
    .align_y(Center);
    // (Reduce transparency: the chrome over media keeps its flat fill, no Liquid Glass)
    let transparency_row = dir::row([
        column![
            text::text(CHOICE, s.reduce_transparency),
            lines(sub(DESC, s.reduce_transparency_d))
        ]
        .spacing(2)
        .width(Fill)
        .align_x(dir::start())
        .into(),
        container(segmented::boolean(
            s.reduce_transparency,
            [s.off, s.on],
            a.reduce_transparency,
            Message::ReduceTransparency,
        ))
        .width(56)
        .into(),
    ])
    .spacing(16)
    .align_y(Center);
    let motion = section(
        s.sec_motion,
        None,
        column![motion_row, transparency_row].spacing(16).into(),
        marked_by(mark, Spot::Motion),
    );
    let glass = glass_section(state, mark, s);
    // Density is stored; the kit has no density scope yet (spec §7), so nothing changes size.
    let density = pairs(
        [
            (Density::Comfortable, s.comfortable),
            (Density::Compact, s.compact),
        ]
        .into_iter()
        .map(|(d, name)| choice_row(name, None, a.density == d, Message::Density(d)))
        .collect(),
    );
    let layout = section(
        s.sec_layout,
        Some(s.density_d),
        density,
        marked_by(mark, Spot::Density),
    );
    // Interface size (owner 2026-12-07): Auto (the percent it gives on this screen as its second
    // line), or a fixed percent. The design has no row for it: a listed difference.
    use lucidra_core::scale::InterfaceSize;
    let auto = a.interface_size == InterfaceSize::Auto;
    let mut sizes = vec![choice_row(
        s.size_auto,
        auto.then(|| percent_label(state.ui_percent())),
        auto,
        Message::InterfaceSize(InterfaceSize::Auto),
    )];
    for p in InterfaceSize::CHOICES {
        sizes.push(choice_row(
            percent_label(p),
            None,
            a.interface_size == InterfaceSize::Percent(p),
            Message::InterfaceSize(InterfaceSize::Percent(p)),
        ));
    }
    let size = section(
        s.interface_size,
        Some(s.interface_size_d),
        pairs(sizes),
        marked_by(mark, Spot::InterfaceSize),
    );
    vec![mode, themes, language, motion, glass, layout, size]
}

/// Player (AC-AUDIO-8, AC-VIDEO-12): the canvas `SettingsModal-Player`'s Video group (hardware
/// decoding) and its Audio group (gapless, ReplayGain, the volume, the skip interval), a row
/// each.
fn player<'a>(
    state: &'a State,
    mark: Option<(Spot, f32)>,
    s: &'static Strings,
) -> Vec<Element<'a, Message>> {
    let p = &state.settings.player;
    let pm = |m: PlayerMsg| Message::Player(m);
    let line = |name: &'a str, desc: &'a str, control: Element<'a, Message>, spot: Spot| {
        markable(
            dir::row([
                column![text::text(CHOICE, name), lines(sub(DESC, desc))]
                    .spacing(2)
                    .width(Fill)
                    .align_x(dir::start())
                    .into(),
                control,
            ])
            .spacing(16)
            .align_y(Center),
            marked_by(mark, spot),
        )
    };
    let gapless = line(
        s.gapless,
        s.gapless_d,
        container(segmented::boolean(
            s.gapless,
            [s.off, s.on],
            p.gapless,
            move |on| pm(PlayerMsg::Gapless(on)),
        ))
        .width(56)
        .into(),
        Spot::Gapless,
    );
    let gain = line(
        s.replaygain,
        s.replaygain_d,
        crate::lively::spread(
            state,
            crate::lively::Pick::ReplayGain,
            &[
                (ReplayGain::Off, s.off),
                (ReplayGain::Track, s.rg_track),
                (ReplayGain::Album, s.rg_album),
            ],
            p.replaygain,
            move |rg| pm(PlayerMsg::ReplayGain(rg)),
        ),
        Spot::ReplayGain,
    );
    let volume = line(
        s.default_volume,
        s.default_volume_d,
        lucidra_kit::slider::slider(0..=100, p.volume(), "%", move |v| pm(PlayerMsg::Volume(v))),
        Spot::Volume,
    );
    let skip = line(
        s.skip_interval,
        s.skip_interval_d,
        crate::lively::spread(
            state,
            crate::lively::Pick::Skip,
            &[(5u8, s.secs_5), (10u8, s.secs_10)],
            p.skip(),
            move |v| pm(PlayerMsg::Skip(v)),
        ),
        Spot::Skip,
    );
    let heading = |words: &'a str| {
        container(text::text(H2, words))
            .width(Fill)
            .align_x(dir::start())
            .padding(MARK_PAD)
    };
    // Video (AC-VIDEO-12): hardware decoding, Auto (recommended) or Off, as the canvas's
    // dropdown; resume, skip and keep-awake options of the canvas arrive with later PRs
    let hwdec = line(
        s.hwdec,
        s.hwdec_d,
        container(lucidra_kit::dropdown::dropdown(
            &HWDEC,
            Some(match p.hwdec {
                true => Hwdec::Auto,
                false => Hwdec::Off,
            }),
            "",
            |h| Message::Hwdec(h == Hwdec::Auto),
        ))
        .width(lucidra_kit::tokens::size::CONTROL_COLUMN)
        .into(),
        Spot::Hwdec,
    );
    vec![
        column![heading(s.sec_video), hwdec].spacing(4).into(),
        column![heading(s.sec_audio), gapless, gain, volume, skip]
            .spacing(4)
            .into(),
    ]
}

/// Settings › Viewer (AC-UXF-4): Loop at folder ends.
fn viewer<'a>(
    state: &'a State,
    mark: Option<(Spot, f32)>,
    s: &'static Strings,
) -> Vec<Element<'a, Message>> {
    let on = state.settings.viewer.loop_ends;
    vec![markable(
        dir::row([
            column![
                text::text(CHOICE, s.loop_ends),
                lines(sub(DESC, s.loop_ends_d))
            ]
            .spacing(2)
            .width(Fill)
            .align_x(dir::start())
            .into(),
            container(segmented::boolean(
                s.loop_ends,
                [s.off, s.on],
                on,
                Message::ViewerLoop,
            ))
            .width(56)
            .into(),
        ])
        .spacing(16)
        .align_y(Center),
        marked_by(mark, Spot::LoopEnds),
    )]
}

/// Settings › Player › Hardware decoding's choices (the canvas's dropdown).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Hwdec {
    Auto,
    Off,
}

const HWDEC: [Hwdec; 2] = [Hwdec::Auto, Hwdec::Off];

impl std::fmt::Display for Hwdec {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let s = crate::i18n::s();
        f.write_str(match self {
            Hwdec::Auto => s.hwdec_auto,
            Hwdec::Off => s.off,
        })
    }
}

/// The kit theme a mode shows with the current picks.
fn pick(state: &State, mode: themes::Mode, os_dark: bool) -> &'static Theme {
    let a = &state.settings.appearance;
    themes::resolve(mode, &a.dark_theme, &a.light_theme, os_dark)
}

/// Light / Dark / OLED / Auto as tiny windows (Auto: light and dark cut diagonally).
fn mode_cards<'a>(state: &'a State, s: &'static Strings) -> Element<'a, Message> {
    let now = state.settings.appearance.mode;
    let light = pick(state, themes::Mode::Light, false);
    let dark = pick(state, themes::Mode::Dark, true);
    let cards = MODE_ORDER.into_iter().map(|mode| {
        let (a, b) = match mode {
            ThemeMode::Light => (light, light),
            ThemeMode::Dark => (dark, dark),
            ThemeMode::Oled => (&themes::OLED, &themes::OLED),
            ThemeMode::Auto => (light, dark),
        };
        let (name, desc) = mode_words(mode, s);
        preview_card(
            mini_window(a, b, MODE_PREVIEW_H),
            name,
            Some(desc),
            now == mode,
            Message::Mode(mode),
        )
    });
    grid_spaced(MODE_COLUMNS, CARD_GAP, cards)
}

/// The colour themes of one mode under its heading and count; the chosen one is the mode's pick.
fn themes_group<'a>(
    chosen: &str,
    light: bool,
    heading: &'a str,
    s: &'static Strings,
) -> Element<'a, Message> {
    // the mode's own default first (the design's order: Daylight, then the other light themes)
    let mut items: Vec<&'static Theme> = THEMES.into_iter().filter(|t| t.light == light).collect();
    items.sort_by_key(|t| t.id != themes::DAYLIGHT.id && t.id != themes::SAPPHIRE.id);
    // an unknown pick shows the theme it falls back to as chosen
    let mode = match light {
        true => themes::Mode::Light,
        false => themes::Mode::Dark,
    };
    let shown = themes::resolve(mode, chosen, chosen, !light).id;
    let count = i18n::fmt(s.themes_n, &[&items.len()]);
    let cards = items.into_iter().map(|t| {
        let pick = match light {
            true => Message::LightTheme(t.id),
            false => Message::DarkTheme(t.id),
        };
        preview_card(
            mini_window(t, t, THEME_PREVIEW_H),
            theme_name(t.id, s),
            None,
            t.id == shown,
            pick,
        )
    });
    let head = dir::row([text::text(OPTION, heading).into(), sub(DESC, count).into()])
        .spacing(6)
        .align_y(Center);
    column![head, grid_spaced(THEME_COLUMNS, CARD_GAP, cards)]
        .spacing(8)
        .into()
}

/// A theme's name in the app's language (kit theme ids).
fn theme_name(id: &str, s: &'static Strings) -> &'static str {
    match id {
        "sapphire" => s.th_sapphire,
        "titanium" => s.th_titanium,
        "amethyst" => s.th_amethyst,
        "emerald" => s.th_emerald,
        "rose" => s.th_rose,
        "graphite" => s.th_graphite,
        "daylight" => s.th_daylight,
        "sandstone" => s.th_sandstone,
        _ => s.th_sapphire,
    }
}

/// Settings › Library's Remove on a root: asks first, naming the folder, as the menu's "Remove
/// folder from library…" (owner 2026-12-12); its files stay on disk.
pub(crate) fn remove_root(id: i64) -> Message {
    Message::AskRemoveFolder(id)
}

/// Library (AC-LIB-1, AC-LIB-3, AC-LIB-6; canvas `SettingsModal-Library.dc.html` in this dialog's
/// layout): LIBRARY FOLDERS (each root: its tile, name, path, status line, Rescan and Remove; Add
/// folder… at the heading's end), Scanning (skip hidden and system folders), Storage (the
/// thumbnail cache's size and Clear).
fn library<'a>(
    state: &'a State,
    mark: Option<(Spot, f32)>,
    s: &'static Strings,
) -> Vec<Element<'a, Message>> {
    use crate::library::Msg as LibMsg;
    use crate::view::library::{group, items};
    use lucidra_kit::tokens::fixed;
    use lucidra_library::RootState;
    let lib = &state.library;
    let lm = Message::Library;
    let heading = |words: &'a str| {
        container(text::text(H2, words))
            .width(Fill)
            .align_x(dir::start())
            .padding(MARK_PAD)
    };
    // the folders: one row each
    let add = container(setting_row::action(
        s.l_add_folder,
        Kind::Accent,
        Some(lm(LibMsg::PickFolder)),
    ))
    .width(150);
    let mut folders = column![
        dir::row([
            container(text::text(H2, s.sec_library_folders))
                .width(Fill)
                .align_x(dir::start())
                .into(),
            add.into()
        ])
        .align_y(Center)
        .padding(MARK_PAD)
    ]
    .spacing(4);
    let cat = lib.catalog.as_deref();
    let roots = cat.map_or(&[][..], |c| &c.roots[..]);
    if roots.is_empty() {
        folders = folders.push(lines(sub(DESC, s.l_no_folders)));
    }
    for (i, root) in roots.iter().enumerate() {
        let n = cat.map_or(0, |c| c.dirs[c.root_dirs[i] as usize].total as usize);
        let st = lib
            .states
            .get(&root.id)
            .copied()
            .unwrap_or(RootState::Online);
        let (dot, line) = match st {
            RootState::Scanning => {
                let p = lib.progress.as_ref().filter(|p| p.root == root.id);
                let (pct, done, found) = p.map_or((0, 0, 0), |p| {
                    ((p.share() * 100.0).round() as u32, p.done, p.found)
                });
                (
                    c().accent,
                    i18n::fmt(s.l_status_indexing, &[&pct, &group(done), &group(found)]),
                )
            }
            RootState::Queued => (c().text_muted, s.l_status_queued.to_string()),
            RootState::Offline => (fixed::WARN, i18n::fmt(s.l_status_offline, &[&items(n, s)])),
            RootState::Online if root.last_scan_at.is_none() => {
                (c().text_muted, s.l_status_new.to_string())
            }
            RootState::Online => (fixed::SUCCESS, i18n::fmt(s.l_status_ok, &[&items(n, s)])),
        };
        let name = root
            .path
            .file_name()
            .map_or_else(|| root.path.to_string_lossy(), |n| n.to_string_lossy())
            .into_owned();
        let tile = container(icon::icon(Icon::Folder, 16.0).color(c().accent))
            .center(36)
            .style(|_| container::Style {
                background: Some(c().accent_soft.into()),
                border: Border::default().rounded(10),
                ..container::Style::default()
            });
        let words = column![
            dir::row([
                text::own(CHOICE, name).into(),
                text::own(DESC, root.path.to_string_lossy().into_owned())
                    .color(c().text_sub)
                    .into(),
            ])
            .spacing(6)
            .align_y(Center),
            dir::row([lucidra_kit::chip::dot(dot), sub(DESC, line).into(),])
                .spacing(6)
                .align_y(Center),
        ]
        .spacing(2)
        .width(Fill)
        .align_x(dir::start());
        let offline = st == RootState::Offline;
        let rescan = container(setting_row::action(
            s.l_rescan,
            Kind::Elevated,
            (!offline).then(|| lm(LibMsg::Rescan(root.id))),
        ))
        .width(90);
        let remove = container(setting_row::action(
            s.l_remove,
            Kind::Elevated,
            Some(remove_root(root.id)),
        ))
        .width(90);
        let row = dir::row([tile.into(), words.into(), rescan.into(), remove.into()])
            .spacing(12)
            .align_y(Center);
        if i > 0 {
            folders = folders.push(container(hairline()).padding([0.0, MARK_PAD]));
        }
        folders = folders.push(markable(
            row,
            if i == 0 {
                marked_by(mark, Spot::LibraryFolders)
            } else {
                0.0
            },
        ));
    }
    if let Some(r) = &lib.refusal {
        folders = folders.push(
            container(
                dir::row([
                    icon::icon(Icon::TriangleAlert, 13.0)
                        .color(fixed::WARN)
                        .into(),
                    sub(DESC, crate::view::library::refusal(r, s)).into(),
                ])
                .spacing(8)
                .align_y(Center),
            )
            .padding(MARK_PAD),
        );
    }
    let line = |name: &'a str, desc: String, control: Element<'a, Message>, spot: Spot| {
        markable(
            dir::row([
                column![text::text(CHOICE, name), lines(sub(DESC, desc))]
                    .spacing(2)
                    .width(Fill)
                    .align_x(dir::start())
                    .into(),
                control,
            ])
            .spacing(16)
            .align_y(Center),
            marked_by(mark, spot),
        )
    };
    let l = &state.settings.library;
    let skip = line(
        s.skip_hidden,
        s.skip_hidden_d.to_string(),
        container(segmented::boolean(
            s.skip_hidden,
            [s.off, s.on],
            l.skip_hidden,
            move |on| Message::Library(LibMsg::SkipHidden(on)),
        ))
        .width(56)
        .into(),
        Spot::SkipHidden,
    );
    let used = lib
        .cache_used
        .map_or_else(|| "…".to_string(), |n| crate::view::library::bytes(n, s));
    let cap = i18n::fmt(s.gb_n, &[&l.thumb_cache_gb]);
    let sizes: Vec<(u8, &'static str)> = lucidra_core::settings::Library::CACHE_GB
        .iter()
        .map(|&g| (g, GB_LABELS[g.trailing_zeros() as usize]))
        .collect();
    let cache_desc = dir::row([
        sub(DESC, i18n::fmt(s.thumb_cache_d, &[&used, &cap])).into(),
        sub(DESC, "\u{a0}·\u{a0}").into(),
        // (the canvas's underlined "Clear": a quiet text button, as wide as its word)
        focus::press(
            button(text::text(DESC, s.l_clear).color(c().accent))
                .padding(0)
                .style(|_, _| button::Style::default()),
            4.0,
            Some(lm(LibMsg::ClearCache)),
        )
        .into(),
    ])
    .align_y(Center);
    let cache = markable(
        dir::row([
            column![
                text::text(CHOICE, s.thumb_cache),
                container(cache_desc).width(Fill).align_x(dir::start())
            ]
            .spacing(2)
            .width(Fill)
            .align_x(dir::start())
            .into(),
            container(crate::lively::inline(
                state,
                crate::lively::Pick::CacheSize,
                &sizes,
                l.thumb_cache_gb,
                move |g| Message::Library(LibMsg::CacheSize(g)),
            ))
            .into(),
        ])
        .spacing(16)
        .align_y(Center),
        marked_by(mark, Spot::ThumbCache),
    );
    vec![
        folders.into(),
        column![heading(s.sec_scanning), skip].spacing(4).into(),
        column![heading(s.sec_lib_storage), cache].spacing(4).into(),
    ]
}

/// The cache sizes' labels (GB counts are figures: the same in both languages).
const GB_LABELS: [&str; 5] = ["1 GB", "2 GB", "4 GB", "8 GB", "16 GB"];

/// Sources (owner, 2026-12-06): server connections live here, not in the sidebar. Placeholders
/// until Phase 5: each server "Not connected", its Connect disabled.
fn sources<'a>(mark: Option<(Spot, f32)>, s: &'static Strings) -> Vec<Element<'a, Message>> {
    let mut rows = column![
        container(text::text(H2, s.sec_servers))
            .width(Fill)
            .align_x(dir::start())
            .padding(MARK_PAD)
    ];
    for (i, name) in SERVERS.into_iter().enumerate() {
        let row = dir::row([
            column![text::own(CHOICE, name), sub(DESC, s.not_connected)]
                .spacing(2)
                .width(Fill)
                .align_x(dir::start())
                .into(),
            // (the kit's action fills its room: a button's width here)
            container(setting_row::action(s.connect, Kind::Elevated, None))
                .width(120)
                .into(),
        ])
        .spacing(16)
        .align_y(Center);
        rows = rows.push(markable(row, marked_by(mark, Spot::Server(i as u8))));
    }
    let note = container(lines(sub(DESC, s.sources_note)))
        .width(Fill)
        .padding(MARK_PAD);
    vec![rows.push(note).into()]
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A long title takes two lines at most, then "…"; a short one is drawn as it is (no copy).
    #[test]
    fn a_hit_title_takes_two_lines_at_most() {
        let short = "App language";
        assert!(matches!(clamp_lines(short, HIT_TEXT_W), Cow::Borrowed(t) if t == short));
        let long =
            "Use the hardware decoder for every video stream when the graphics card offers one";
        let cut = clamp_lines(long, HIT_TEXT_W);
        assert!(cut.ends_with('…') && long.starts_with(cut.trim_end_matches('…')));
        let bold = text::weight(Weight::Bold);
        let lines = |t: &str| text::lines(t, text::size(FIELD), bold, HIT_TEXT_W);
        assert_eq!(lines(&cut), HIT_LINES);
        let arabic = "استخدم مفكك الترميز في بطاقة الرسوميات لكل مقطع فيديو حين تتيحه البطاقة ويعمل بلا أخطاء";
        assert!(lines(&clamp_lines(arabic, HIT_TEXT_W)) <= HIT_LINES);
        // one word wider than the room: still cut, never past the two lines
        let word = "Supercalifragilisticexpialidocious".repeat(4);
        assert!(lines(&clamp_lines(&word, HIT_TEXT_W)) <= HIT_LINES);
    }

    /// Owner 2026-12-12: Settings › Library's Remove asks first (the same confirm as the menu
    /// row, naming the folder); Cancel goes back to Settings › Library and removes nothing;
    /// Remove removes and goes back there too.
    #[test]
    fn owner_2026_12_12_settings_library_remove_asks_first() {
        use crate::app::{Modal, SettingsPage, State};
        let mut st = State::new(lucidra_core::settings::Settings::default());
        let _ = st.update(Message::OpenSettings);
        let _ = st.update(Message::SettingsPage(SettingsPage::Library));
        let _ = st.update(remove_root(7));
        assert_eq!(
            st.modal,
            Modal::RemoveFolder(7, Some(SettingsPage::Library)),
            "it asks first"
        );
        let _ = st.update(Message::CloseModal);
        assert_eq!(st.modal, Modal::Settings(SettingsPage::Library));
        let _ = st.update(remove_root(7));
        let _ = st.update(Message::Escape);
        assert_eq!(
            st.modal,
            Modal::Settings(SettingsPage::Library),
            "Esc cancels"
        );
        let _ = st.update(remove_root(7));
        let _ = st.update(Message::RemoveFolderConfirmed(7));
        assert_eq!(st.modal, Modal::Settings(SettingsPage::Library));
        // (the menu row's confirm, asked from the page, closes to the page)
        let _ = st.update(Message::CloseModal);
        let _ = st.update(Message::AskRemoveFolder(7));
        assert_eq!(st.modal, Modal::RemoveFolder(7, None));
        let _ = st.update(Message::CloseModal);
        assert_eq!(st.modal, Modal::None);
    }
}
