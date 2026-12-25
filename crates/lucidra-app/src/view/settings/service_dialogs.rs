// SPDX-License-Identifier: GPL-3.0-or-later
//! The questions over a service's page: what will change before it does (AC-SVC-7), the files that were left out, and
//! what stays when a server goes (AC-SYNC-11).
use super::service_page::{acts, as_is, fact, ltr, on, press};
use super::sources_page::status;
use super::*;
use iced::widget::column;
use lucidra_core::settings_servers::ServerKind;
use lucidra_kit::modal;
use lucidra_kit::tokens::fixed;
use lucidra_library::mirror::{Bad, Why};

use crate::servers::{Leaving, Msg, Preview};
use crate::view::library::{bytes as size_of, group};

const WIDTH: f32 = 520.0;
/// Files named at most: a list of thousands tells nobody anything, and costs a widget each.
const NAMED: usize = 200;

/// `under` with the question over it, when there is one.
pub fn over<'a>(
    state: &'a State,
    s: &'static Strings,
    under: Element<'a, Message>,
) -> Element<'a, Message> {
    let sv = &state.servers;
    let here = state.modal == crate::app::Modal::Settings(SettingsPage::Sources);
    let (body, close) = if let Some(l) = sv.leaving.as_ref().filter(|_| here) {
        (leave(state, l, s), Msg::KeepConnected)
    } else if let Some(p) = sv.preview.as_ref().filter(|_| here) {
        (preview(state, p, s), Msg::NotYet)
    } else if let Some(did) = (sv.page.filter(|_| sv.bad && here))
        .and_then(|kind| state.server_of(kind))
        .and_then(|(id, _)| sv.did(&id))
    {
        (left_out(&did.bad, s), Msg::Bad(false))
    } else {
        // (the same tree on every page, with and without a question: the page under it stays where it was scrolled, and
        // the window behind Settings is captured once)
        return iced::widget::stack![under].into();
    };
    let card = container(body).padding(24).width(Fill);
    modal::over(under, card, WIDTH, on(close))
}

fn title<'a>(words: String) -> Element<'a, Message> {
    lines(text::text(role(18.0, Weight::Semibold), words))
}

fn preview<'a>(state: &'a State, p: &'a Preview, s: &'static Strings) -> Element<'a, Message> {
    let plan = &p.plan;
    let started = state.server(&p.source).is_some_and(|s| s.started);
    let mut all = column![title(
        if started {
            s.sp_before
        } else {
            s.sp_before_first
        }
        .into()
    )]
    .spacing(16);
    let size = |n: usize, words, bytes| {
        let words = i18n::fmt(words, &[&size_of(bytes, s)]);
        fact(group(n as u64), words, c().text)
    };
    let mut facts = Vec::new();
    if p.files.mode.is_up() {
        facts.push(size(plan.up.len(), s.sp_to_send, plan.up_bytes()));
    }
    if p.files.mode.is_down() {
        facts.push(size(plan.down.len(), s.sp_to_fetch, plan.down_bytes()));
    }
    all = all.push(dir::row(facts).spacing(16));
    let mut say = column![].spacing(9).width(Fill).align_x(dir::start());
    say = say.push(status(
        fixed::SUCCESS,
        i18n::fmt(s.sp_same, &[&group(plan.same)]),
    ));
    say = say.push(match (plan.drop_there.len(), plan.drop_here.len()) {
        (0, 0) => status(fixed::SUCCESS, s.sp_no_deletes.into()),
        (there, here) => {
            let n = [group(there as u64), group(here as u64)];
            status(fixed::WARN, i18n::fmt(s.sp_will_delete, &[&n[0], &n[1]]))
        }
    });
    let room = state.servers.draft.as_ref().and_then(|d| d.room);
    let mut fits = true;
    if let Some(room) = room.filter(|_| !plan.down.is_empty()) {
        fits = room > plan.down_bytes();
        let left = size_of(room.saturating_sub(plan.down_bytes()), s);
        say = say.push(match fits {
            true => status(
                fixed::SUCCESS,
                i18n::fmt(s.sp_room, &[&size_of(room, s), &left]),
            ),
            false => status(fixed::DANGER, i18n::fmt(s.sp_no_room, &[&size_of(room, s)])),
        });
    }
    all = all.push(say);
    if p.list {
        let sent = plan.up.iter().map(|u| {
            let name = u.path.file_name().unwrap_or_default();
            (Icon::Upload, name.to_string_lossy().into_owned())
        });
        let gone = plan.drop_here.iter().map(|p| {
            let name = p.file_name().unwrap_or_default();
            (Icon::Trash, name.to_string_lossy().into_owned())
        });
        let there = plan.drop_there.iter().map(|(p, _)| {
            let name = p.file_name().unwrap_or_default();
            (Icon::Trash, name.to_string_lossy().into_owned())
        });
        let come = plan.down.iter().map(|d| (Icon::Download, d.name.clone()));
        // (the deletes first: they are what one looks for)
        let names = there.chain(gone).chain(sent).chain(come);
        let n = plan.deletes() + plan.up.len() + plan.down.len();
        all = all.push(named(names, n, s));
    }
    let see = if p.list { s.sp_hide_list } else { s.sp_list };
    let act = (!plan.is_empty()).then_some(Msg::List(!p.list));
    let foot = dir::row([
        press(see, Kind::Quiet, act),
        Space::new().width(Fill).into(),
        press(s.sp_not_yet, Kind::Elevated, Some(Msg::NotYet)),
        press(s.sp_go, Kind::Accent, fits.then_some(Msg::Go)),
    ]);
    all.push(foot.spacing(10).align_y(Center)).into()
}

/// File names with what becomes of each.
fn named<'a>(
    names: impl Iterator<Item = (Icon, String)>,
    n: usize,
    s: &'static Strings,
) -> Element<'a, Message> {
    let line = |(glyph, name)| {
        dir::row([
            icon::icon(glyph, 14.0).color(c().text_sub).into(),
            container(text::own(DESC, name).wrapping(iced::widget::text::Wrapping::None))
                .width(Fill)
                .clip(true)
                .align_x(dir::start())
                .into(),
        ])
        .spacing(8)
        .align_y(Center)
        .into()
    };
    let mut all: Vec<Element<'a, Message>> = names.take(NAMED).map(line).collect();
    if n > NAMED {
        let more = i18n::fmt(s.sp_more, &[&group((n - NAMED) as u64)]);
        all.push(sub(DESC, more).into());
    }
    let list = column(all).spacing(6).width(Fill).align_x(dir::start());
    let height = (n.min(NAMED + 1) as f32 * 26.0).min(200.0);
    scroll(container(list).padding(Padding::ZERO.right(12.0)))
        .height(height)
        .into()
}

fn left_out<'a>(bad: &'a [Bad], s: &'static Strings) -> Element<'a, Message> {
    let why = |w: Why| match w {
        Why::Unreadable => s.sp_why_unread,
        Why::Refused => s.sp_why_refused,
        Why::Damaged => s.sp_why_damaged,
        Why::Unwritable => s.sp_why_unwritten,
    };
    let names = (bad.iter()).map(|b| (Icon::Alert, format!("{} · {}", as_is(&b.name), why(b.why))));
    column![
        title(s.sp_bad_title.into()),
        lines(sub(DESC, s.sp_bad_d)),
        named(names, bad.len(), s),
        acts(vec![press(s.close, Kind::Accent, Some(Msg::Bad(false)))])
    ]
    .spacing(16)
    .into()
}

fn leave<'a>(state: &'a State, l: &'a Leaving, s: &'static Strings) -> Element<'a, Message> {
    let saved = state.server(&l.source);
    let kind = saved.map_or(ServerKind::Immich, |s| s.kind);
    let name = crate::servers::kind_name(kind);
    let line = match kind {
        ServerKind::Music => s.srv_disconnect_music,
        ServerKind::Immich => s.srv_disconnect_d,
    };
    let mut all = column![
        title(i18n::fmt(s.sp_leave_q, &[&name])),
        lines(sub(DESC, line)),
    ]
    .spacing(16);
    let (n, bytes) = l.copies;
    if n > 0 {
        let at = saved.map_or("", |s| &s.files.copies);
        let one = |name, line: String, trash| {
            let words = column![text::text(CHOICE, name), lines(sub(DESC, line))]
                .spacing(3)
                .width(Fill)
                .align_x(dir::start());
            let pad = Padding::from([12.0, 14.0]);
            chooser(
                words,
                pad,
                14.0,
                l.trash == trash,
                on(Msg::TrashCopies(trash)),
            )
        };
        let stay = i18n::fmt(s.sp_keep_d, &[&group(n), &size_of(bytes, s), &ltr(at)]);
        all = all.push(
            column![
                one(s.sp_keep, stay, false),
                one(s.sp_trash, s.sp_trash_d.into(), true)
            ]
            .spacing(10),
        );
    }
    all.push(acts(vec![
        press(s.m_cancel, Kind::Elevated, Some(Msg::KeepConnected)),
        press(s.srv_disconnect, Kind::Danger, Some(Msg::Disconnect)),
    ]))
    .into()
}
