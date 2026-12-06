// Composition ported from OpenCircle (https://github.com/AmerAlreyahi/OpenCircle), src/features/settings/window.rs and pages/appearance.rs. MIT License, Copyright (c) 2026 Amer Zuher Alreyahi — see LICENSES/MIT-OpenCircle.txt. Lucidra modifications: GPL-3.0-or-later.
//! The Settings dialog (owner, 2026-12-06): a floating card centred over the window, the window
//! dimmed behind it. Its inner nav at the start side, the chosen page beside it: OpenCircle's page
//! header (accent tile, title, one line) over section cards of setting rows. Appearance works
//! (OpenCircle's model: a mode, and a colour theme for light and one for dark); Language, Motion
//! and Density sit on it too. The other pages are placeholders.
use iced::widget::{Space, column, container};
use iced::{Border, Center, Element, Fill, Length, Padding};
use lucidra_core::settings::{Density, ThemeMode};
use lucidra_kit::button::Kind;
use lucidra_kit::card::grid_spaced;
use lucidra_kit::icon::Icon;
use lucidra_kit::icon_button;
use lucidra_kit::nav_card::{self, Entry};
use lucidra_kit::page_head::page_head;
use lucidra_kit::scroll::scroll;
use lucidra_kit::section::section;
use lucidra_kit::segmented;
use lucidra_kit::setting_row::{self, title};
use lucidra_kit::text::{self, sub};
use lucidra_kit::theme_preview::{mode_card, theme_mini_card};
use lucidra_kit::themes::{self, THEMES, Theme, c};
use lucidra_kit::tokens::settings::{CARD_GAP, SECTION_GAP};
use lucidra_kit::tokens::{Role, space};
use lucidra_kit::tooltip::{Why, hint};
use lucidra_kit::{dir, dropdown, empty_state};

use crate::app::{Message, SettingsPage, State};
use crate::i18n::{self, Strings};

/// The dialog's size (it shrinks with a smaller window), corners and inner nav width.
pub const SIZE: (f32, f32) = (920.0, 660.0);
const RADIUS: f32 = 20.0;
const NAV_W: f32 = 212.0;
/// Room kept round the dialog inside the window.
const MARGIN: f32 = 24.0;
/// The theme cards' columns (OpenCircle: 3 modes, 5 colour themes a row).
const MODE_COLUMNS: usize = 3;
const MINI_COLUMNS: usize = 5;

pub fn view<'a>(state: &'a State, page: SettingsPage, s: &'static Strings) -> Element<'a, Message> {
    let card = container(
        dir::row([
            nav(page, s),
            container(Space::new().width(1).height(Fill))
                .style(|_| container::Style::default().background(c().divider))
                .into(),
            body(state, page, s),
        ])
        .height(Fill),
    )
    .width(SIZE.0)
    .height(SIZE.1)
    .style(|_| container::Style {
        background: Some(c().widget.into()),
        border: Border::default().rounded(RADIUS).width(1).color(c().rim),
        ..container::Style::default()
    });
    container(card).padding(MARGIN).into()
}

fn entry(page: SettingsPage, s: &'static Strings) -> Entry<'static> {
    let (label, glyph, group) = match page {
        SettingsPage::General => (s.settings_general, Icon::Settings, 0),
        SettingsPage::Appearance => (s.settings_appearance, Icon::Palette, 0),
        SettingsPage::Library => (s.settings_library, Icon::Library, 1),
        SettingsPage::Sources => (s.settings_sources, Icon::Server, 1),
        SettingsPage::Viewer => (s.settings_viewer, Icon::Picture, 1),
        SettingsPage::Player => (s.settings_player, Icon::Play, 1),
        SettingsPage::Shortcuts => (s.settings_shortcuts, Icon::Keyboard, 2),
        SettingsPage::Network => (s.settings_network, Icon::Shield, 2),
        SettingsPage::About => (s.settings_about, Icon::Info, 2),
    };
    Entry {
        label,
        glyph: glyph.glyph(),
        tail: None,
        group,
    }
}

/// The inner nav: OpenCircle's page list (groups between hairlines, the open one marked).
fn nav<'a>(page: SettingsPage, s: &'static Strings) -> Element<'a, Message> {
    let entries: Vec<Entry<'static>> = SettingsPage::ALL.iter().map(|p| entry(*p, s)).collect();
    let active = SettingsPage::ALL
        .iter()
        .position(|p| *p == page)
        .unwrap_or(0);
    let list = nav_card::entry_list(&entries, active, false, |i| {
        Message::SettingsPage(SettingsPage::ALL[i])
    });
    container(scroll(list).height(Fill))
        .width(NAV_W)
        .height(Fill)
        .padding([14.0, 8.0])
        .into()
}

/// The page: its header (and the dialog's close button at the end) fixed, its sections scrolling.
fn body<'a>(state: &'a State, page: SettingsPage, s: &'static Strings) -> Element<'a, Message> {
    let e = entry(page, s);
    let line = match page {
        SettingsPage::General => s.page_general,
        SettingsPage::Appearance => s.page_appearance,
        SettingsPage::Library => s.page_library,
        SettingsPage::Sources => s.page_sources,
        SettingsPage::Viewer => s.page_viewer,
        SettingsPage::Player => s.page_player,
        SettingsPage::Shortcuts => s.page_shortcuts,
        SettingsPage::Network => s.page_network,
        SettingsPage::About => s.page_about,
    };
    let close = hint(
        icon_button::icon_button(
            Icon::Close.glyph(),
            icon_button::State::default(),
            Some(Message::CloseModal),
        ),
        s.close,
        Why::Keys("Esc"),
        iced::widget::tooltip::Position::Bottom,
    );
    let head = dir::row([
        container(page_head(e.glyph, e.label, line, None))
            .width(Fill)
            .into(),
        close,
    ])
    .align_y(iced::Alignment::Start)
    .padding([20.0, 24.0]);
    let sections: Element<'a, Message> = match page {
        SettingsPage::Appearance => appearance(state, s),
        SettingsPage::Sources => sources(s),
        _ => section(None, None, || {
            vec![
                container(empty_state::small(e_icon(page), s.arrives_later, None))
                    .padding([14.0, 0.0])
                    .into(),
            ]
        }),
    };
    let scrolled = scroll(container(sections).padding(Padding {
        top: 0.0,
        right: 24.0,
        bottom: 28.0,
        left: 24.0,
    }))
    .height(Fill);
    column![head, scrolled].width(Fill).height(Fill).into()
}

fn e_icon(page: SettingsPage) -> Icon {
    match page {
        SettingsPage::General => Icon::Settings,
        SettingsPage::Library => Icon::Library,
        SettingsPage::Viewer => Icon::Picture,
        SettingsPage::Player => Icon::Play,
        SettingsPage::Shortcuts => Icon::Keyboard,
        SettingsPage::Network => Icon::Shield,
        SettingsPage::About => Icon::Info,
        SettingsPage::Appearance => Icon::Palette,
        SettingsPage::Sources => Icon::Server,
    }
}

/// Appearance (OpenCircle `pages/appearance.rs`): Theme (mode cards, then the colour theme of
/// each mode), Language, Motion, Layout.
fn appearance<'a>(state: &'a State, s: &'static Strings) -> Element<'a, Message> {
    let a = &state.settings.appearance;
    let theme = section(Some(s.sec_theme), None, || {
        vec![
            mode_row(state, s),
            setting_row::block(
                title(s.colour_theme),
                s.colour_theme_d,
                column![
                    themes_group(&a.light_theme, true, s.when_light, s),
                    themes_group(&a.dark_theme, false, s.when_dark, s),
                ]
                .spacing(space::PAGE[1]),
            ),
        ]
    });
    let language = section(Some(s.sec_language), None, || {
        vec![setting_row::row(
            title(s.app_language),
            s.app_language_d,
            dropdown::dropdown(&i18n::CHOICES, Some(state.lang()), "", Message::Language),
        )]
    });
    let motion = section(Some(s.sec_motion), None, || {
        vec![setting_row::row(
            title(s.reduce_motion),
            s.reduce_motion_d,
            segmented::boolean(
                s.reduce_motion,
                [s.off, s.on],
                a.reduce_motion,
                Message::ReduceMotion,
            ),
        )]
    });
    // Density is stored; the kit has no density scope yet (spec §7), so nothing changes size.
    let layout = section(Some(s.sec_layout), None, || {
        vec![setting_row::row(
            title(s.density),
            s.density_d,
            segmented::segmented(
                &[
                    (Density::Comfortable, s.comfortable),
                    (Density::Compact, s.compact),
                ],
                a.density,
                a.density,
                1.0,
                Message::Density,
            ),
        )]
    });
    column![theme, language, motion, layout]
        .spacing(SECTION_GAP)
        .into()
}

/// The kit theme a mode shows with the current picks.
fn pick(state: &State, mode: themes::Mode, os_dark: bool) -> &'static Theme {
    let a = &state.settings.appearance;
    themes::resolve(mode, &a.dark_theme, &a.light_theme, os_dark)
}

/// Mode: Light / Dark / System as tiny-window cards (System: light and dark cut diagonally).
fn mode_row<'a>(state: &'a State, s: &'static Strings) -> Element<'a, Message> {
    let now = state.settings.appearance.mode;
    let light = pick(state, themes::Mode::Light, false);
    let dark = pick(state, themes::Mode::Dark, true);
    let cards = [
        (
            ThemeMode::Light,
            (light, light),
            s.mode_light,
            s.mode_light_d,
        ),
        (ThemeMode::Dark, (dark, dark), s.mode_dark, s.mode_dark_d),
        (
            ThemeMode::System,
            (light, dark),
            s.mode_system,
            s.mode_system_d,
        ),
    ]
    .into_iter()
    .map(|(mode, minis, name, desc)| {
        mode_card(minis, name, desc, now == mode, Message::Mode(mode))
    });
    setting_row::block(
        title(s.mode),
        s.mode_d,
        grid_spaced(MODE_COLUMNS, CARD_GAP, cards),
    )
}

/// The colour themes of one mode under its heading and count; the chosen one is the mode's pick.
fn themes_group<'a>(
    chosen: &str,
    light: bool,
    heading: &'a str,
    s: &'static Strings,
) -> Element<'a, Message> {
    let items: Vec<&'static Theme> = THEMES.into_iter().filter(|t| t.light == light).collect();
    // an unknown pick shows the theme it falls back to as chosen
    let shown = themes::resolve(
        if light {
            themes::Mode::Light
        } else {
            themes::Mode::Dark
        },
        chosen,
        chosen,
        !light,
    )
    .id;
    let count = i18n::fmt(s.themes_n, &[&items.len()]);
    let cards = items.into_iter().map(|t| {
        let pick = match light {
            true => Message::LightTheme(t.id),
            false => Message::DarkTheme(t.id),
        };
        theme_mini_card(t, theme_name(t.id, s), t.id == shown, pick)
    });
    let head = dir::row([title(heading), sub(Role::ROW_DESC, count).into()])
        .spacing(space::ROW_Y)
        .align_y(iced::Alignment::End);
    column![head, grid_spaced(MINI_COLUMNS, CARD_GAP, cards)]
        .spacing(space::ROW_Y)
        .into()
}

/// A theme's name in the app's language (kit theme ids).
fn theme_name(id: &str, s: &'static Strings) -> &'static str {
    match id {
        "sapphire" => s.th_sapphire,
        "obsidian" => s.th_obsidian,
        "mica" => s.th_mica,
        "titanium" => s.th_titanium,
        "amethyst" => s.th_amethyst,
        "emerald" => s.th_emerald,
        "rose" => s.th_rose,
        "graphite" => s.th_graphite,
        "midnight" => s.th_midnight,
        "frost" => s.th_frost,
        "daylight" => s.th_daylight,
        "sandstone" => s.th_sandstone,
        _ => s.th_sapphire,
    }
}

/// Sources (owner, 2026-12-06): server connections live here, not in the sidebar. Placeholders
/// until Phase 5: each server "Not connected", its Connect disabled.
fn sources<'a>(s: &'static Strings) -> Element<'a, Message> {
    let servers = section(Some(s.sec_servers), None, || {
        ["Immich", "Navidrome · OpenSubsonic", "Jellyfin"]
            .into_iter()
            .map(|name| {
                setting_row::row(
                    title(name),
                    s.not_connected,
                    setting_row::action(s.connect, Kind::Elevated, None),
                )
            })
            .collect()
    });
    let note = container(text::paragraph(sub(Role::ROW_DESC, s.sources_note)))
        .width(Fill)
        .align_x(dir::start())
        .padding([0.0, 4.0]);
    column![servers, note]
        .spacing(10)
        .width(Length::Fill)
        .align_x(Center)
        .into()
}
