// Composition ported from OpenCircle (https://github.com/AmerAlreyahi/OpenCircle), src/features/settings/window.rs and pages/appearance.rs. MIT License, Copyright (c) 2026 Amer Zuher Alreyahi — see LICENSES/MIT-OpenCircle.txt. Lucidra modifications: GPL-3.0-or-later.
//! The Appearance page: modes, themes and the glass section.

use super::*;
use iced::widget::column;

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
pub(super) fn appearance<'a>(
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

/// Light / Dark / OLED / Auto as tiny windows (Auto: light and dark cut diagonally).
pub(super) fn mode_cards<'a>(state: &'a State, s: &'static Strings) -> Element<'a, Message> {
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
pub(super) fn themes_group<'a>(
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
pub(super) fn theme_name(id: &str, s: &'static Strings) -> &'static str {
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
