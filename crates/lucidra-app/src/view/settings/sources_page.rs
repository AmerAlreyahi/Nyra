// SPDX-License-Identifier: GPL-3.0-or-later
//! Settings › Sources (docs/specs/service-pages.md, board 1): the services there are, each with a line on how it is;
//! a press opens its page ([`super::service_page`]).
use super::*;
use iced::widget::column;
use lucidra_core::remote::Source;
use lucidra_core::settings_servers::{Mode, Server as Saved, ServerKind};
use lucidra_kit::chip;
use lucidra_kit::tokens::fixed;
use lucidra_library::mirror::Halt;
use lucidra_sources::immich::Fault;

use crate::servers::{Doing, KINDS, Msg};
use crate::view::library::group;

/// Why the server did not do it, in words.
pub(super) fn fault(kind: ServerKind, f: &Fault, s: &'static Strings) -> String {
    let music = kind == ServerKind::Music;
    match f {
        Fault::Unreachable(_) => s.srv_unreachable.into(),
        Fault::OtherServer if music => s.srv_not_music.into(),
        Fault::OtherServer => s.srv_not_immich.into(),
        Fault::TooOld(v) => i18n::fmt(s.srv_too_old, &[v]),
        Fault::WrongKey | Fault::NotAllowed if music => s.srv_wrong_password.into(),
        Fault::WrongKey => s.srv_wrong_key.into(),
        Fault::NotAllowed => s.srv_not_allowed.into(),
        Fault::Gone => i18n::fmt(s.srv_error, &[&404]),
        Fault::Refused(n) => i18n::fmt(s.srv_error, &[n]),
        Fault::Certificate { changed: true, .. } => s.sp_cert_changed.into(),
        Fault::Certificate { .. } => s.sp_cert.into(),
        Fault::WebLogin => s.sp_web_login.into(),
    }
}

/// Why a sync ended, in words.
pub(super) fn halt(kind: ServerKind, h: &Halt<Fault>, s: &'static Strings) -> String {
    match h {
        Halt::Server(f) => fault(kind, f, s),
        Halt::Catalog | Halt::Asked => s.sp_catalog.into(),
        Halt::Away(at) => i18n::fmt(s.sp_away, &[&super::service_page::ltr(at.display())]),
        Halt::Full(at) => i18n::fmt(s.sp_full, &[&super::service_page::ltr(at.display())]),
    }
}

pub(super) fn mode_name(kind: ServerKind, m: Mode, s: &'static Strings) -> &'static str {
    match m {
        Mode::Look if kind == ServerKind::Music => s.sp_listen,
        Mode::Look => s.sp_look,
        Mode::Copies => s.sp_copies,
        Mode::Backup => s.sp_backup,
        Mode::Both => s.sp_both,
    }
}

/// A dot and a line of words.
pub(super) fn status<'a>(dot: Color, words: String) -> Element<'a, Message> {
    dotted(dot, sub(DESC, words))
}

/// [`status`] in the text's own colour.
pub(super) fn said<'a>(dot: Color, words: String) -> Element<'a, Message> {
    dotted(dot, text::own(DESC, words))
}

fn dotted<'a>(dot: Color, words: iced::widget::Text<'a>) -> Element<'a, Message> {
    // (words that take two lines keep the dot at the first)
    let dot = container(chip::dot(dot)).padding(Padding::ZERO.top(5.0));
    let words = container(words).width(iced::Shrink).align_x(dir::start());
    container(dir::row([dot.into(), words.into()]).spacing(6))
        .width(Fill)
        .align_x(dir::start())
        .into()
}

/// The server's items there, whether or not their file is here too.
pub(super) fn items(state: &State, id: &Source) -> u64 {
    state.library.server_items(id) + state.servers.twins(id)
}

/// How a connected server is: the dot's colour and the words.
pub(super) fn how(
    state: &State,
    saved: &Saved,
    id: &Source,
    s: &'static Strings,
) -> (Color, String) {
    let music = saved.kind == ServerKind::Music;
    let quiet = c().text_muted;
    match state.servers.doing(id) {
        _ if !saved.started => (quiet, s.sp_waits.into()),
        Doing::Syncing(n) => (c().accent, i18n::fmt(s.srv_syncing, &[&group(n)])),
        Doing::Planning => (c().accent, s.sp_planning.into()),
        Doing::Files(f) => {
            let (done, of) = (group(f.up + f.down), group(f.up_of + f.down_of));
            (c().accent, i18n::fmt(s.sp_files, &[&done, &of]))
        }
        Doing::Paused => (quiet, s.sp_paused.into()),
        Doing::Held => (quiet, s.sp_held.into()),
        Doing::Waiting(n) => (fixed::WARN, i18n::fmt(s.sp_deletes_wait, &[&n])),
        Doing::Failed(f) => (fixed::WARN, fault(saved.kind, &f, s)),
        Doing::Halted(h) => (fixed::WARN, halt(saved.kind, &h, s)),
        Doing::NoKey if music => (fixed::WARN, s.srv_password_missing.into()),
        Doing::NoKey => (fixed::WARN, s.srv_key_missing.into()),
        Doing::Nothing => {
            let n = i18n::fmt(s.srv_items, &[&group(items(state, id))]);
            let mode = mode_name(saved.kind, saved.files.mode, s);
            (
                fixed::SUCCESS,
                format!("{n} · {mode} · {}", s.srv_up_to_date),
            )
        }
    }
}

/// [`how`] in a few words, for a menu's row.
pub fn brief(state: &State, saved: &Saved, id: &Source, s: &'static Strings) -> (Color, String) {
    match state.servers.doing(id) {
        Doing::Nothing => (fixed::SUCCESS, s.srv_up_to_date.into()),
        _ => how(state, saved, id, s),
    }
}

/// A service: a press opens its page.
fn service<'a>(
    glyph: Icon,
    name: &'a str,
    kind: &'a str,
    line: Element<'a, Message>,
    marked: f32,
    open: Option<Msg>,
) -> Element<'a, Message> {
    let title = dir::row([text::own(CHOICE, name).into(), sub(DESC, kind).into()])
        .spacing(8)
        .align_y(Center);
    let words = column![title, line]
        .spacing(3)
        .width(Fill)
        .align_x(dir::start());
    let mut row = vec![
        icon::icon(glyph, 24.0).color(c().text_sub).into(),
        words.into(),
    ];
    if open.is_some() {
        row.push(
            icon::icon(Icon::ChevronRight.directed(), 18.0)
                .color(c().text_sub)
                .into(),
        );
    }
    let row = dir::row(row).spacing(18).align_y(Center);
    let face = markable(container(row).padding([0.0, 4.0]), marked);
    let Some(open) = open else {
        return face;
    };
    let press = button(face).width(Fill).padding(0).style(|_, status| {
        let hot = matches!(status, button::Status::Hovered | button::Status::Pressed);
        button::Style {
            background: hot.then(|| c().hover.into()),
            text_color: c().text,
            border: Border::default().rounded(12),
            ..button::Style::default()
        }
    });
    focus::press(press, 12.0, Some(Message::Servers(open))).into()
}

pub(super) fn sources<'a>(
    state: &'a State,
    mark: Option<(Spot, f32)>,
    s: &'static Strings,
) -> Vec<Element<'a, Message>> {
    let none = || status(c().text_muted, s.not_connected.into());
    let mut all: Vec<Element<'a, Message>> = Vec::new();
    for (i, kind) in KINDS.into_iter().enumerate() {
        let of = (state.settings.servers.iter())
            .filter(|s| s.kind == kind)
            .find_map(|s| Some((s, s.id()?)));
        let line = match of {
            Some((saved, id)) => {
                let (dot, words) = how(state, saved, &id, s);
                status(dot, words)
            }
            None => none(),
        };
        let (glyph, what) = match kind {
            ServerKind::Immich => (Icon::Picture, s.srv_kind),
            ServerKind::Music => (Icon::Music, s.srv_kind_music),
        };
        let marked = marked_by(mark, Spot::Server(i as u8));
        let open = Some(Msg::Page(Some(kind)));
        all.push(service(glyph, SERVERS[i], what, line, marked, open));
    }
    let last = SERVERS.len() - 1;
    let marked = marked_by(mark, Spot::Server(last as u8));
    let line = status(c().text_muted, s.sp_later.into());
    all.push(service(
        Icon::Film,
        SERVERS[last],
        s.sp_films,
        line,
        marked,
        None,
    ));
    all
}
