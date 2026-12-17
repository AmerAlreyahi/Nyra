// SPDX-License-Identifier: GPL-3.0-or-later
//! The General page (`SettingsGeneral-v02`, docs/specs/settings-v02.md AC-SET2-1): Start-up &
//! windows, Language, Files, Updates, Help and Reset, built from `settings_order::GENERAL`.
//! ponytail: Battery (Saver mode) and Help's "Show the welcome guide again" are not drawn until
//! SAVER and ONBOARD merge.

use super::*;
use crate::prefs::Msg as Prefs;
use crate::prefs::updates_row::{Act, UpdateRow};
use iced::widget::column;
use lucidra_core::settings::SaverMode;
use lucidra_core::settings_v02::{Close, OpenIn};

/// General (AC-SET-1, AC-SET-2, AC-SET2-1).
pub(super) fn general<'a>(
    state: &'a State,
    mark: Option<(Spot, f32)>,
    s: &'static Strings,
) -> Vec<Element<'a, Message>> {
    let g = &state.settings.general;
    let line = |name: &'a str, desc: &'a str, control: Element<'a, Message>, spot: Spot| {
        setting_row(name, desc, control, spot, mark)
    };
    let pm = |m: Prefs| Message::Prefs(m);
    sections(crate::settings_order::GENERAL, s, |spot| match spot {
        Spot::StartPage => line(
            s.start_page,
            s.start_page_d,
            crate::lively::spread(
                state,
                crate::lively::Pick::StartPage,
                &[(false, s.timeline), (true, s.start_last)],
                g.start_last,
                Message::StartLast,
            ),
            spot,
        ),
        Spot::OpenAtLogin => line(
            s.login,
            s.login_d,
            switch(s.login, g.open_at_login, s, move |on| {
                pm(Prefs::OpenAtLogin(on))
            }),
            spot,
        ),
        Spot::CloseWindow => line(
            s.close_choice,
            s.close_choice_d,
            crate::lively::spread(
                state,
                crate::lively::Pick::CloseChoice,
                &[(Close::Tray, s.close_tray), (Close::Quit, s.close_quit)],
                g.close(),
                move |c| pm(Prefs::Close(c)),
            ),
            spot,
        ),
        // The language is a dropdown of the kit's (owner 2026-12-16): each name in itself, the
        // current one marked, the list scrolls and mirrors in a right-to-left view.
        Spot::Language => line(
            s.app_language,
            s.app_language_d,
            control(lucidra_kit::dropdown::dropdown(
                &i18n::CHOICES,
                Some(state.lang()),
                "",
                Message::Language,
            )),
            spot,
        ),
        Spot::OpenIn => line(
            s.open_in,
            s.open_in_d,
            crate::lively::spread(
                state,
                crate::lively::Pick::OpenIn,
                &[
                    (OpenIn::Viewer, s.settings_viewer),
                    (OpenIn::Library, s.settings_library),
                ],
                g.open_in,
                move |o| pm(Prefs::OpenIn(o)),
            ),
            spot,
        ),
        Spot::AskTrash => line(
            s.ask_trash,
            s.ask_trash_d,
            switch(s.ask_trash, g.ask_trash, s, move |on| {
                pm(Prefs::AskTrash(on))
            }),
            spot,
        ),
        Spot::Updates => column![
            line(
                s.upd_switch,
                s.upd_switch_d,
                switch(s.upd_switch, g.update_check, s, Message::UpdateCheck),
                spot,
            ),
            update_status(&state.prefs.update_row, g.update_check, s),
        ]
        .spacing(4)
        .into(),
        Spot::Saver => line(
            s.saver_mode,
            s.saver_mode_d,
            crate::lively::spread(
                state,
                crate::lively::Pick::Saver,
                &[
                    (SaverMode::Auto, s.saver_auto),
                    (SaverMode::On, s.on),
                    (SaverMode::Off, s.off),
                ],
                state.saver_mode(),
                move |m| pm(Prefs::Saver(m)),
            ),
            spot,
        ),
        Spot::ShowWelcome => line(
            s.guide_again,
            s.guide_again_d,
            control(setting_row::action(
                s.guide_again_btn,
                Kind::Elevated,
                Some(Message::ShowWelcome),
            )),
            spot,
        ),
        Spot::OpenShortcuts => line(
            s.shortcuts_title,
            s.open_shortcuts_d,
            control(setting_row::action(
                s.open_shortcuts,
                Kind::Elevated,
                Some(Message::ToggleShortcuts),
            )),
            spot,
        ),
        Spot::Reset => line(
            s.reset_all,
            s.reset_all_d,
            container(lucidra_kit::button::danger_pill(
                s.reset_btn,
                Some(pm(Prefs::ResetAsk)),
            ))
            .into(),
            spot,
        ),
        _ => Space::new().into(),
    })
}

/// The status row under the update switch (AC-SET2-4): the version or what the updater said, its
/// line, and its buttons. Its words are `UpdateRow::words`; this draws them and does no I/O.
fn update_status<'a>(
    row: &'a UpdateRow,
    switch_on: bool,
    s: &'static Strings,
) -> Element<'a, Message> {
    let row = match (row, switch_on) {
        (UpdateRow::Idle, false) => &UpdateRow::Disabled,
        (r, _) => r,
    };
    let words = row.words(env!("CARGO_PKG_VERSION"), s);
    let mut text_col = column![text::own(CHOICE, words.title)]
        .spacing(2)
        .width(Fill)
        .align_x(dir::start());
    if let Some(line) = words.line {
        text_col = text_col.push(lines(sub(DESC, line)));
    }
    if words.busy {
        // ponytail: a static stretch of bar; it runs on the shared clock (only while a check runs,
        // never in Saver) once the updater's wiring lands with PR #73
        text_col = text_col.push(container(lucidra_kit::progress::bar(0.35)).width(240));
    }
    let buttons = words.buttons.into_iter().map(|(label, act, on)| {
        let press = on.then_some(Message::Prefs(Prefs::Update(act)));
        // (the last button is the main one, elevated; "What's new" beside it reads as a link)
        match act != Act::WhatsNew {
            true => container(setting_row::action_with(
                lucidra_kit::button::label(label.clone()),
                Kind::Elevated,
                press,
            ))
            // (as wide as its words, at least the board's 104)
            .width(lucidra_kit::button::labelled_width_padded(&label, 18.0).max(104.0))
            .into(),
            false => focus::press(
                button(text::own(DESC, label).color(c().accent))
                    .padding([0.0, 6.0])
                    .style(|_, _| button::Style::default()),
                4.0,
                press,
            )
            .into(),
        }
    });
    markable(
        dir::row([
            text_col.into(),
            dir::row(buttons).spacing(8).align_y(Center).into(),
        ])
        .spacing(16)
        .align_y(Center),
        0.0,
    )
}
