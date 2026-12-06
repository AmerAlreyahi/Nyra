// SPDX-License-Identifier: GPL-3.0-or-later
//! The library window (`design/canvas/LibraryTimeline.dc.html`, design spec §10.1): the calm pane,
//! a 48 px bar of rounded controls (back, forward, search), the sidebar card and the content
//! card; Settings and the shortcut sheet float over it as dialogs.
//!
//! A pure function of `State`: no IO, no clock. The OS draws the title bar (native decorations),
//! so the 48 px bar sits inside the window, under it.
mod settings;
mod shortcuts;

use iced::widget::{Space, column, container};
use iced::{Border, Center, Element, Fill, Padding};
use lucidra_kit::empty_state::{self, EmptyState};
use lucidra_kit::icon::Icon;
use lucidra_kit::icon_button;
use lucidra_kit::sidebar::{self, Group as SideGroup, Item, Sidebar, Storage as Meter};
use lucidra_kit::text;
use lucidra_kit::themes::c;
use lucidra_kit::tokens::{Role, settings::CARD_RADIUS, settings::GUTTER, settings::HEADER};
use lucidra_kit::tooltip::{Why, hint};
use lucidra_kit::{dir, field, focus, modal};

use crate::app::{Group, Message, Modal, SEARCH_ID, State};
use crate::i18n::{self, Strings};
use crate::route::{Arrives, Route};

/// The search field at its widest (spec §10.1).
const SEARCH_W: f32 = lucidra_kit::tokens::settings::SEARCH_W;

/// The whole window.
pub fn view(state: &State) -> Element<'_, Message> {
    state.apply();
    let _dir = dir::scope(state.rtl());
    let s = i18n::s();
    let base = pane(
        column![top_bar(state, s), body(state, s)]
            .width(Fill)
            .height(Fill),
    );
    // a dialog traps the keyboard focus: only its own content is a focus scope then
    match state.modal {
        Modal::None => focus::scope(base),
        Modal::Settings(page) => over_dimmed(
            base,
            focus::scope(settings::view(state, page, s)),
            Message::CloseModal,
        ),
        Modal::Shortcuts => modal::over_sized(
            base,
            focus::scope(shortcuts::view(state, s)),
            Message::CloseModal,
        ),
    }
}

/// `base` darkened to almost nothing behind the Settings frame (ADR 0007: ~93 %, no media readable
/// through it), the frame over it; a press on the dim closes, as `modal::over_sized`.
fn over_dimmed<'a>(
    base: Element<'a, Message>,
    dialog: Element<'a, Message>,
    close: Message,
) -> Element<'a, Message> {
    use iced::widget::{mouse_area, stack};
    // the pane's own colour, deepened: dark themes nearly black, light ones a grey of the pane
    let pane = c().sidebar;
    let (shade, alpha) = match lucidra_kit::themes::current().light {
        true => (0.89, 0.94),
        false => (0.5, 0.93),
    };
    let scrim = iced::Color {
        r: pane.r * shade,
        g: pane.g * shade,
        b: pane.b * shade,
        a: alpha,
    };
    let dim = mouse_area(
        container(Space::new())
            .width(Fill)
            .height(Fill)
            .style(move |_| container::Style::default().background(scrim)),
    )
    .on_press(close); // mouse only: Esc is the host's
    stack![base, dim, dialog].into()
}

/// The window's calm pane (`sidebar`), the colour the cards float on.
fn pane<'a>(content: impl Into<Element<'a, Message>>) -> Element<'a, Message> {
    container(content)
        .width(Fill)
        .height(Fill)
        .style(|_| container::Style::default().background(c().sidebar))
        .into()
}

/// Back and forward at the start, the search field centred. Rounded controls on the pane, no
/// band of its own.
fn top_bar<'a>(state: &'a State, s: &'static Strings) -> Element<'a, Message> {
    let rtl = state.rtl();
    // the keys as seen: in RTL the back button is at the right, so Alt+→ goes back
    let (back_keys, forward_keys) = match rtl {
        false => ("Alt+←", "Alt+→"),
        true => ("Alt+→", "Alt+←"),
    };
    let back = nav_button(
        Icon::ChevronLeft.directed(),
        s.back,
        back_keys,
        state.history.can_back().then_some(Message::Back),
    );
    let forward = nav_button(
        Icon::ChevronRight.directed(),
        s.forward,
        forward_keys,
        state.history.can_forward().then_some(Message::Forward),
    );
    let search = field::search(s.search_placeholder, &state.search)
        .id(SEARCH_ID)
        .on_input(Message::Search)
        .width(Fill);
    let search = hint(search, s.search_label, Why::Keys("Ctrl+K"), tooltip_below());
    let buttons = dir::row([back, forward]).spacing(4).align_y(Center);
    // (the end side holds as much room as the buttons, so the field is centred on the window)
    let side = 2.0 * lucidra_kit::tokens::size::ICON_BUTTON + 4.0;
    dir::row([
        container(buttons).width(side).into(),
        container(container(search).max_width(SEARCH_W))
            .center_x(Fill)
            .padding([0.0, 16.0])
            .into(),
        Space::new().width(side).into(),
    ])
    .height(HEADER)
    .padding([0.0, GUTTER])
    .align_y(Center)
    .into()
}

fn tooltip_below() -> iced::widget::tooltip::Position {
    iced::widget::tooltip::Position::Bottom
}

fn nav_button<'a>(
    glyph: Icon,
    label: &'a str,
    keys: &'a str,
    on: Option<Message>,
) -> Element<'a, Message> {
    let b = icon_button::icon_button(glyph.glyph(), icon_button::State::default(), on);
    hint(b, label, Why::Keys(keys), tooltip_below())
}

/// The sidebar and the content card, side by side (the sidebar at the start: right in RTL).
fn body<'a>(state: &'a State, s: &'static Strings) -> Element<'a, Message> {
    dir::row([nav(state, s), content(state, s)])
        .spacing(GUTTER)
        .padding(Padding {
            top: 0.0,
            right: GUTTER,
            bottom: GUTTER,
            left: GUTTER,
        })
        .width(Fill)
        .height(Fill)
        .into()
}

fn item(route: Route, now: Route, s: &'static Strings) -> Item<'static, Message> {
    Item {
        icon: route.icon(),
        label: route.title(s),
        count: None,
        active: route == now,
        quiet: route == Route::NewSmartAlbum,
        on_press: Message::Go(route),
        id: Some(route.focus_id()),
    }
}

/// The sidebar's data: groups, their rows and what is open.
fn nav<'a>(state: &'a State, s: &'static Strings) -> Element<'a, Message> {
    use Route::*;
    let now = state.route();
    let group = |g: Group, label: &'static str, routes: &[Route]| SideGroup {
        label,
        open: state.group_open(g),
        on_toggle: Message::ToggleGroup(g),
        items: routes.iter().map(|r| item(*r, now, s)).collect(),
        rail: None,
    };
    let smart_now = matches!(now, SmartAlbums | Ultrawide | FourK | NewSmartAlbum);
    let smart = SideGroup {
        rail: Some(Item {
            active: smart_now,
            ..item(SmartAlbums, now, s)
        }),
        ..group(Group::Smart, s.g_smart, &[Ultrawide, FourK, NewSmartAlbum])
    };
    let collapsed = state.settings.sidebar.collapsed;
    sidebar::sidebar(Sidebar {
        groups: vec![
            group(
                Group::Library,
                s.g_library,
                &[Timeline, Folders, Albums, Favorites],
            ),
            smart,
            group(Group::Media, s.g_media, &[Music, Videos]),
            group(
                Group::Organise,
                s.g_organise,
                &[Duplicates, Wallpapers, Storage],
            ),
        ],
        // (sizes come from the library's cached stats; none yet)
        storage: Some(Meter {
            label: s.storage_meter,
            value: s.storage_unknown,
            share: 0.0,
        }),
        trash: item(Trash, now, s),
        settings: Item {
            icon: Icon::Settings,
            label: s.settings,
            count: None,
            active: matches!(state.modal, Modal::Settings(_)),
            quiet: false,
            on_press: Message::OpenSettings,
            id: Some("nav-settings"),
        },
        collapsed,
        toggle_label: match collapsed {
            false => s.collapse_sidebar,
            true => s.expand_sidebar,
        },
        toggle_keys: "Ctrl+B",
        on_toggle: Message::ToggleSidebar,
    })
}

/// The content card: the page's title and, until its feature lands, an honest placeholder.
fn content<'a>(state: &'a State, s: &'static Strings) -> Element<'a, Message> {
    let route = state.route();
    let headline = match route.arrives() {
        Arrives::Library => s.arrives_library,
        Arrives::Player => s.arrives_player,
        Arrives::Organise => s.arrives_organise,
    };
    let title = container(text::text(Role::PAGE_HEAD, route.title(s)))
        .width(Fill)
        .align_x(dir::start())
        .padding(Padding {
            top: 18.0,
            right: 24.0,
            bottom: 8.0,
            left: 24.0,
        });
    let empty = empty_state::placed(empty_state::empty_state(EmptyState {
        glyph: route.icon(),
        headline,
        body: s.placeholder_body,
        primary: None,
        secondary: None,
        keys: &[],
    }));
    container(column![title, empty])
        .width(Fill)
        .height(Fill)
        .style(|_| container::Style {
            background: Some(c().bg.into()),
            border: Border::default()
                .rounded(CARD_RADIUS)
                .width(1)
                .color(c().rim),
            ..container::Style::default()
        })
        .into()
}
