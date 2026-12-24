// SPDX-License-Identifier: GPL-3.0-or-later
//! Settings › Sources (docs/specs/immich.md, `design/canvas/SettingsModal-Sources.dc.html` in this dialog's
//! style): the user's own servers, and the form that connects one.
use super::*;
use iced::widget::column;
use lucidra_core::remote::Source;
use lucidra_core::settings_servers::Server as Saved;
use lucidra_kit::tokens::fixed;
use lucidra_kit::{chip, field};
use lucidra_sources::address;
use lucidra_sources::immich::Fault;

use crate::servers::{Doing, Form, Msg, Trouble};
use crate::view::library::group;

/// The address and key fields (the first has the keyboard when the form opens).
pub const ADDRESS: &str = "server-address";
pub const KEY: &str = "server-key";

fn on(m: Msg) -> Message {
    Message::Servers(m)
}

/// Why the server did not do it, in words.
pub fn fault(f: &Fault, s: &'static Strings) -> String {
    match f {
        Fault::Unreachable(_) => s.srv_unreachable.into(),
        Fault::NotImmich => s.srv_not_immich.into(),
        Fault::TooOld(v) => i18n::fmt(s.srv_too_old, &[v]),
        Fault::WrongKey => s.srv_wrong_key.into(),
        Fault::NotAllowed => s.srv_not_allowed.into(),
        Fault::Gone => i18n::fmt(s.srv_error, &[&404]),
        Fault::Refused(n) => i18n::fmt(s.srv_error, &[n]),
    }
}

fn trouble(t: &Trouble, s: &'static Strings) -> String {
    match t {
        Trouble::BadAddress => s.srv_bad_address.into(),
        Trouble::NoKey => s.srv_no_key.into(),
        Trouble::Keyring => s.srv_no_keyring.into(),
        Trouble::Server(f) => fault(f, s),
    }
}

fn button<'a>(label: &'a str, width: f32, kind: Kind, m: Option<Msg>) -> Element<'a, Message> {
    container(setting_row::action(label, kind, m.map(on)))
        .width(width)
        .into()
}

/// A dot and a line of words.
fn status<'a>(dot: Color, words: String) -> Element<'a, Message> {
    // (words that take two lines keep the dot at the first)
    let dot = container(chip::dot(dot)).padding(Padding::ZERO.top(5.0));
    dir::row([dot.into(), sub(DESC, words).into()])
        .spacing(6)
        .into()
}

fn head<'a>(
    name: &'a str,
    line: Element<'a, Message>,
    kind: Option<&'a str>,
) -> Element<'a, Message> {
    let mut title = vec![text::own(CHOICE, name).into()];
    title.extend(kind.map(|k| sub(DESC, k).into()));
    column![dir::row(title).spacing(6).align_y(Center), line]
        .spacing(2)
        .width(Fill)
        .align_x(dir::start())
        .into()
}

pub(super) fn sources<'a>(
    state: &'a State,
    mark: Option<(Spot, f32)>,
    s: &'static Strings,
) -> Vec<Element<'a, Message>> {
    let mut immich = column![].spacing(4);
    for (i, saved) in state.settings.servers.iter().enumerate() {
        let Some(id) = saved.id() else { continue };
        if i > 0 {
            immich = immich.push(container(hairline()).padding([0.0, MARK_PAD]));
        }
        immich = immich.push(connected(state, saved, id, s));
    }
    let form = state.servers.form.as_ref();
    // ponytail: one Immich server from this page (the rest works with several); a second "Connect…" when
    // somebody has two.
    if form.is_none() && state.settings.servers.is_empty() {
        let line = status(c().text_muted, s.not_connected.into());
        let row = dir::row([
            head(SERVERS[0], line, Some(s.srv_kind)),
            button(s.connect, 120.0, Kind::Elevated, Some(Msg::Ask(None))),
        ])
        .spacing(16)
        .align_y(Center);
        immich = immich.push(markable(row, marked_by(mark, Spot::Server(0))));
    }
    if let Some(f) = form {
        immich = immich.push(the_form(f, s));
    }
    let mut later = column![];
    for (i, name) in SERVERS.into_iter().enumerate().skip(1) {
        let line = status(c().text_muted, s.not_connected.into());
        let row = dir::row([
            head(name, line, None),
            button(s.connect, 120.0, Kind::Elevated, None),
        ])
        .spacing(16)
        .align_y(Center);
        later = later.push(markable(row, marked_by(mark, Spot::Server(i as u8))));
    }
    let note = container(lines(sub(DESC, s.sources_note)))
        .width(Fill)
        .padding(MARK_PAD);
    vec![immich.into(), later.push(note).into()]
}

/// A connected server: what it is doing, and what can be done with it.
fn connected<'a>(
    state: &'a State,
    saved: &'a Saved,
    id: Source,
    s: &'static Strings,
) -> Element<'a, Message> {
    let doing = state.servers.doing(&id);
    let n = state.library.server_items(&id);
    let line = match &doing {
        Doing::Syncing(n) => status(c().accent, i18n::fmt(s.srv_syncing, &[&group(*n)])),
        Doing::Failed(f) => status(fixed::WARN, fault(f, s)),
        Doing::NoKey => status(fixed::WARN, s.srv_key_missing.into()),
        Doing::Nothing if !saved.shown => status(c().text_muted, s.srv_hidden.into()),
        Doing::Nothing => {
            let items = i18n::fmt(s.srv_items, &[&group(n)]);
            status(fixed::SUCCESS, format!("{items} · {}", s.srv_up_to_date))
        }
    };
    let needs_key = matches!(
        doing,
        Doing::NoKey | Doing::Failed(Fault::WrongKey | Fault::NotAllowed)
    );
    let act = match &doing {
        _ if needs_key => button(
            s.srv_change_key,
            130.0,
            Kind::Accent,
            Some(Msg::Ask(Some(id))),
        ),
        Doing::Syncing(_) => button(s.act_stop, 110.0, Kind::Elevated, Some(Msg::Stop(id))),
        _ => button(
            s.srv_sync,
            130.0,
            Kind::Elevated,
            saved.shown.then_some(Msg::Sync(id)),
        ),
    };
    let row = dir::row([
        head(SERVERS[0], line, Some(address::short(&saved.address))),
        act,
        button(
            s.srv_disconnect,
            110.0,
            Kind::Elevated,
            Some(Msg::AskDisconnect(id)),
        ),
    ])
    .spacing(12)
    .align_y(Center);
    let show = switch(s.srv_show, saved.shown, s, move |yes| {
        on(Msg::Show(id, yes))
    });
    column![
        markable(row, 0.0),
        setting_row(s.srv_show, s.srv_show_d, show, Spot::Server(0), None)
    ]
    .into()
}

fn the_form<'a>(f: &'a Form, s: &'static Strings) -> Element<'a, Message> {
    let titled = |title: &'a str, field: Element<'a, Message>, notes: Vec<Element<'a, Message>>| {
        let mut all = column![text::text(CHOICE, title), field].spacing(6);
        for n in notes {
            all = all.push(n);
        }
        Element::from(all.width(Fill).align_x(dir::start()))
    };
    let live = !f.busy;
    let bad_address = matches!(f.answer, Some(Err(Trouble::BadAddress)));
    let bad_key = matches!(
        f.answer,
        Some(Err(
            Trouble::NoKey | Trouble::Server(Fault::WrongKey | Fault::NotAllowed)
        ))
    );
    let mut address = field::input("https://photos.example.com", &f.address, false, bad_address)
        .id(ADDRESS)
        .on_submit(on(Msg::Connect))
        .width(Fill);
    let mut key = field::input("", &f.key, false, bad_key)
        .id(KEY)
        .secure(true)
        .on_submit(on(Msg::Connect))
        .width(Fill);
    if live {
        address = address.on_input(|t| on(Msg::Address(t)));
        key = key.on_input(|t| on(Msg::Key(t)));
    }
    let exposed = address::base(&f.address).is_some_and(|a| address::is_exposed(&a));
    let warn = exposed.then(|| {
        let words = text::text(DESC, s.srv_exposed).color(fixed::WARN);
        lines(words)
    });
    let kept = dir::row([
        icon::icon(Icon::Lock, 12.0).color(fixed::SUCCESS).into(),
        sub(DESC, s.srv_key_kept).into(),
    ])
    .spacing(6)
    .align_y(Center);
    let answer: Element<'a, Message> = match (&f.answer, f.busy) {
        (_, true) => status(c().accent, s.srv_testing.into()),
        (Some(Ok(v)), _) => {
            let found = [v.version.clone(), group(v.photos), group(v.videos)];
            status(
                fixed::SUCCESS,
                i18n::fmt(s.srv_found, &[&found[0], &found[1], &found[2]]),
            )
        }
        (Some(Err(t)), _) => status(fixed::DANGER, trouble(t, s)),
        (None, _) => Space::new().height(18).into(),
    };
    let press = |m: Msg| live.then_some(m);
    let buttons = dir::row([
        Space::new().width(Fill).into(),
        button(s.srv_test, 150.0, Kind::Elevated, press(Msg::Test)),
        button(s.m_cancel, 90.0, Kind::Elevated, Some(Msg::Cancel)),
        button(s.srv_connect, 110.0, Kind::Accent, press(Msg::Connect)),
    ])
    .spacing(8)
    .align_y(Center);
    let show = switch(s.srv_show, f.shown, s, |yes| on(Msg::Shown(yes)));
    column![
        container(head(SERVERS[0], sub(DESC, s.srv_kind).into(), None)).padding(MARK_PAD),
        container(titled(
            s.srv_address,
            address.into(),
            warn.into_iter().collect()
        ))
        .padding(MARK_PAD),
        container(titled(
            s.srv_key,
            key.into(),
            vec![lines(sub(DESC, s.srv_key_where)), kept.into()]
        ))
        .padding(MARK_PAD),
        setting_row(s.srv_show, s.srv_show_d, show, Spot::Server(0), None),
        container(
            column![container(answer).width(Fill).align_x(dir::start()), buttons].spacing(12)
        )
        .padding(MARK_PAD),
    ]
    .into()
}
