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
use iced::widget::{Space, button, container, opaque, stack, text_input};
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
use lucidra_kit::{dir, focus};

use crate::app::{Message, SETTINGS_PAGE_ID, SETTINGS_SEARCH_ID, SettingsPage, State};
use crate::i18n::{self, Strings};
use crate::player::Msg as PlayerMsg;
use crate::settings_search::{self, Entry, SERVERS, Spot};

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
    // (the close button sits on the frame's top end corner, its centre on the corner: the frame
    // is inset by half the button so the button stays inside the dialog's own box)
    let half = CLOSE_HALF;
    let framed = stack![
        container(frame).padding(dir::pad(Padding {
            top: half,
            right: half,
            bottom: 0.0,
            left: 0.0,
        })),
        container(close_button(s)).width(Fill).align_x(dir::end()),
    ];
    let framed = container(framed)
        .width(Fill)
        .height(Fill)
        .max_width(FRAME.0 + half)
        .max_height(FRAME.1 + half);
    // (only the frame takes presses: one on the dim round it closes the dialog)
    container(opaque(framed))
        .padding(MARGIN)
        .center(Fill)
        .into()
}

// One page of the dialog per file (ADR 0019); the children see this file's items and imports.
mod about_page;
mod appearance;
mod body;
mod general_page;
mod library_page;
mod metrics;
mod nav;
mod network_page;
mod player_page;
mod search;
mod shortcuts_page;
mod smart_page;
mod widgets;

use self::about_page::*;
pub use self::appearance::glass_section;
use self::appearance::*;
use self::body::*;
use self::general_page::*;
use self::library_page::*;
use self::metrics::*;
use self::nav::*;
use self::network_page::*;
use self::player_page::*;
use self::search::*;
use self::shortcuts_page::*;
pub use self::smart_page::{people_confirm, smart_section};
use self::widgets::*;

#[cfg(test)]
#[path = "settings_pages_tests.rs"]
mod pages_tests;
#[cfg(test)]
#[path = "settings_tests.rs"]
mod tests;
#[cfg(test)]
#[path = "settings_v02_tests.rs"]
mod v02_tests;
