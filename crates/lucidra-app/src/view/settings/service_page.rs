// SPDX-License-Identifier: GPL-3.0-or-later
//! One service's own page (docs/specs/service-pages.md, boards 2 to 9): connect and test, choose what syncs, how it
//! goes. The questions over it are in [`super::service_dialogs`].
use super::sources_page::{fault, halt, how, mode_name, said, status};
use super::*;
use iced::widget::column;
use lucidra_core::remote::Source;
use lucidra_core::settings_servers::{Album, Files, Mode, Server as Saved, ServerKind, What};
use lucidra_kit::tokens::fixed;
use lucidra_kit::{checkbox, field, progress};
use lucidra_sources::immich::Fault;
use lucidra_sources::{address, cert};

use crate::servers::{Doing, Draft, Form, KINDS, Msg, Pick, Trouble};
use crate::view::library::{bytes as size_of, group};

/// The form's fields (the first has the keyboard when it opens).
pub const ADDRESS: &str = "server-address";
pub const USER: &str = "server-user";
const KEY: &str = "server-key";

pub(super) fn on(m: Msg) -> Message {
    Message::Servers(m)
}

pub(super) fn press<'a>(label: &'a str, kind: Kind, m: Option<Msg>) -> Element<'a, Message> {
    let width = lucidra_kit::button::labelled_width(label).max(90.0);
    container(setting_row::action(label, kind, m.map(on)))
        .width(width)
        .into()
}

/// Buttons at the end of a line.
pub(super) fn acts<'a>(all: Vec<Element<'a, Message>>) -> Element<'a, Message> {
    let mut row = vec![Space::new().width(Fill).into()];
    row.extend(all);
    dir::row(row).spacing(10).align_y(Center).into()
}

fn titled<'a>(title: &'a str, field: Element<'a, Message>) -> Element<'a, Message> {
    column![text::text(CHOICE, title), field]
        .spacing(6)
        .width(Fill)
        .align_x(dir::start())
        .into()
}

fn padded<'a>(content: impl Into<Element<'a, Message>>) -> Element<'a, Message> {
    container(content).width(Fill).padding(MARK_PAD).into()
}

/// A heading and a quiet line under it.
fn h2<'a>(title: &'a str, line: Option<&'a str>) -> Element<'a, Message> {
    let mut all = column![text::text(H2, title)]
        .spacing(2)
        .width(Fill)
        .align_x(dir::start());
    if let Some(line) = line {
        all = all.push(lines(sub(DESC, line)));
    }
    padded(all)
}

/// The page's title and the line under it, with the way back.
pub(super) fn head<'a>(
    state: &'a State,
    kind: ServerKind,
    s: &'static Strings,
) -> Element<'a, Message> {
    let saved = state.server_of(kind).and_then(|(id, _)| state.server(&id));
    let line = match saved.filter(|_| state.servers.form.is_none()) {
        Some(s_) => i18n::fmt(s.sp_as, &[&s_.user, &ltr(address::short(&s_.address))]),
        None if kind == ServerKind::Music => s.sp_lead_music.into(),
        None => s.sp_lead_photos.into(),
    };
    let back = lucidra_kit::icon_button::option(
        icon::icon(Icon::ChevronLeft.directed(), 20.0),
        lucidra_kit::icon_button::State::default(),
        Some(on(Msg::Page(None))),
    );
    let words = column![
        text::own(PAGE_TITLE, crate::servers::kind_name(kind)),
        lines(sub(LEAD, line))
    ]
    .spacing(4)
    .width(Fill)
    .align_x(dir::start());
    let mut row = vec![
        lucidra_kit::tooltip::shown(back, s.back.into(), iced::widget::tooltip::Position::Bottom),
        words.into(),
    ];
    if let Some((id, true)) = state
        .server_of(kind)
        .filter(|_| state.servers.form.is_none() && state.servers.draft.is_none())
    {
        row.push(main_act(state, id, s));
    }
    dir::row(row).spacing(10).align_y(Center).into()
}

/// What can be done now with a server that runs.
fn main_act<'a>(state: &'a State, id: Source, s: &'static Strings) -> Element<'a, Message> {
    match state.servers.doing(&id) {
        d if d.is_busy() => press(s.sp_pause, Kind::Elevated, Some(Msg::Pause(id))),
        Doing::Paused => press(s.sp_resume, Kind::Accent, Some(Msg::Sync(id))),
        Doing::Held => press(s.sp_anyway, Kind::Elevated, Some(Msg::SyncAnyway(id))),
        Doing::Waiting(_) => press(s.sp_review, Kind::Accent, Some(Msg::Review(id))),
        Doing::NoKey => Space::new().into(),
        _ => press(s.srv_sync, Kind::Elevated, Some(Msg::Sync(id))),
    }
}

/// The page: its boxes, and the buttons under them.
pub(super) fn service<'a>(
    state: &'a State,
    kind: ServerKind,
    s: &'static Strings,
) -> Element<'a, Message> {
    let (boxes, foot) = parts(state, kind, s);
    let foot = container(foot.unwrap_or_else(|| Space::new().into()))
        .padding(Padding::from([0.0, PAGE_X]).top(BOX_GAP));
    column![parted(boxes), foot].into()
}

type Parts<'a> = (Vec<Element<'a, Message>>, Option<Element<'a, Message>>);

fn parts<'a>(state: &'a State, kind: ServerKind, s: &'static Strings) -> Parts<'a> {
    if let Some(f) = state.servers.form.as_ref().filter(|f| f.kind == kind) {
        return connect(f, state.server_of(kind).is_some(), s);
    }
    let of = state.server_of(kind);
    let Some((id, saved)) = of.and_then(|(id, _)| Some((id, state.server(&id)?))) else {
        return Parts::default();
    };
    match state.servers.draft.as_ref().filter(|d| d.source == id) {
        Some(d) => choose(state, saved, d, s),
        None => (runs(state, saved, id, s), None),
    }
}

// ---- connecting

fn trouble(kind: ServerKind, by_key: bool, t: &Trouble, s: &'static Strings) -> String {
    let music = kind == ServerKind::Music;
    match t {
        Trouble::BadAddress => s.srv_bad_address.into(),
        Trouble::Missing if by_key => s.srv_no_key.into(),
        Trouble::Missing if music => s.srv_no_user.into(),
        Trouble::Missing => s.sp_no_login.into(),
        Trouble::Server(Fault::WrongKey) if !music && !by_key => s.sp_wrong_login.into(),
        Trouble::Keyring => s.srv_no_keyring.into(),
        Trouble::Server(f) => fault(kind, f, s),
    }
}

fn connect<'a>(f: &'a Form, again: bool, s: &'static Strings) -> Parts<'a> {
    let music = f.kind == ServerKind::Music;
    let named = f.with_name();
    let wrong = |t: &[fn(&Trouble) -> bool]| match &f.answer {
        Some(Err(e)) => t.iter().any(|t| t(e)),
        _ => false,
    };
    let refused: fn(&Trouble) -> bool =
        |t| matches!(t, Trouble::Missing | Trouble::Server(Fault::WrongKey));
    let bad_login = wrong(&[refused]);
    let example = match music {
        true => "https://music.example.com",
        false => "https://photos.example.com",
    };
    let next = on(match f.answer {
        Some(Ok(_)) => Msg::Connect,
        _ => Msg::Test,
    });
    let input = |hint: &str, value: &str, bad: bool, id: &'static str, to: fn(String) -> Msg| {
        let one = field::input(hint, value, false, bad)
            .id(id)
            .on_submit(next.clone())
            .size(14)
            .padding([9.0, 12.0])
            .width(Fill);
        match f.busy {
            true => one,
            false => one.on_input(move |t| on(to(t))),
        }
    };
    let bad_address = wrong(&[|t| matches!(t, Trouble::BadAddress)]);
    let address = input(example, &f.address, bad_address, ADDRESS, Msg::Address);
    let exposed = address::base(&f.address).is_some_and(|a| address::is_exposed(&a));
    let mut first = column![titled(s.srv_address, address.into())].spacing(8);
    if exposed {
        first = first.push(lines(text::text(DESC, s.srv_exposed).color(fixed::WARN)));
    }
    let mut form = column![padded(first)].spacing(4);
    if !music {
        let ways = [(false, s.sp_by_name), (true, s.srv_key)];
        let ways = segmented::inline(&ways, f.by_key, f.by_key, 1.0, |k| on(Msg::ByKey(k)));
        let row = dir::row([
            container(text::text(CHOICE, s.sp_sign_in))
                .width(Fill)
                .align_x(dir::start())
                .into(),
            ways,
        ]);
        form = form.push(padded(row.align_y(Center)));
    }
    let key = input("", &f.key, bad_login, KEY, Msg::Key).secure(true);
    let login: Element<'a, Message> = match named {
        true => {
            let user = input("", &f.user, bad_login, USER, Msg::User);
            let who = if music { s.srv_user } else { s.sp_email };
            dir::row([titled(who, user.into()), titled(s.srv_password, key.into())])
                .spacing(14)
                .into()
        }
        false => column![
            titled(s.srv_key, key.into()),
            lines(sub(DESC, s.srv_key_where))
        ]
        .spacing(6)
        .into(),
    };
    let kept = match (music, named) {
        (true, _) => s.srv_password_kept,
        (_, true) => s.sp_once,
        _ => s.srv_key_kept,
    };
    let lock = container(icon::icon(Icon::Lock, 14.0).color(fixed::SUCCESS)).padding([2.0, 0.0]);
    let kept = dir::row([lock.into(), lines(sub(DESC, kept))]).spacing(8);
    form = form.push(padded(login)).push(padded(kept));

    let live = |m: Msg| (!f.busy).then_some(m);
    let tested = matches!(f.answer, Some(Ok(_)));
    let test = |label| {
        let kind = if tested { Kind::Elevated } else { Kind::Accent };
        press(label, kind, live(Msg::Test))
    };
    let answer: Element<'a, Message> = match (&f.answer, f.untrusted()) {
        (_, Some((print, changed))) => certificate(&print, changed, f.busy, s),
        (Some(Ok(v)), _) => {
            let who = i18n::fmt(s.sp_found_as, &[&v.user, &version(f.kind, &v.version)]);
            let what = match music {
                true => i18n::fmt(s.sp_songs, &[&group(v.songs)]),
                false => {
                    let n = [group(v.photos), group(v.videos)];
                    let mut all = i18n::fmt(s.sp_found, &[&n[0], &n[1]]);
                    if v.bytes > 0 {
                        all = format!("{all} · {}", size_of(v.bytes, s));
                    }
                    let may = match (v.rights.upload, v.rights.download) {
                        (true, true) => s.sp_may_all,
                        (false, _) => s.sp_may_not_send,
                        (true, false) => s.sp_may_not_fetch,
                    };
                    format!("{all}. {may}")
                }
            };
            let words = column![said(fixed::SUCCESS, who), lines(sub(DESC, what))]
                .spacing(6)
                .width(Fill)
                .align_x(dir::start());
            dir::row([words.into(), test(s.sp_test_again)])
                .spacing(16)
                .align_y(Center)
                .into()
        }
        (answer, _) => {
            let (dot, words) = match answer {
                _ if f.busy => (c().accent, s.srv_testing.into()),
                Some(Err(t)) => (fixed::DANGER, trouble(f.kind, f.by_key, t, s)),
                _ => (c().text_muted, s.sp_not_tested.into()),
            };
            let line = container(status(dot, words))
                .width(Fill)
                .align_x(dir::start());
            dir::row([line.into(), test(s.srv_test)])
                .spacing(16)
                .align_y(Center)
                .into()
        }
    };
    let go = if again { s.sp_sign_in_go } else { s.sp_next };
    let foot = acts(vec![
        press(s.m_cancel, Kind::Elevated, Some(Msg::Cancel)),
        press(go, Kind::Accent, live(Msg::Connect).filter(|_| tested)),
    ]);
    (vec![form.into(), padded(answer)], Some(foot))
}

/// "4.0.1" as "Immich 4.0.1"; a music server says its own name.
fn version(kind: ServerKind, v: &str) -> String {
    match kind {
        ServerKind::Immich => format!("Immich {v}"),
        ServerKind::Music => v.into(),
    }
}

/// A certificate of the server's own: what it is, and the choice to trust it (AC-SVC-4).
fn certificate<'a>(
    print: &cert::Print,
    changed: bool,
    busy: bool,
    s: &'static Strings,
) -> Element<'a, Message> {
    let (title, line) = match changed {
        true => (s.sp_cert_changed, s.sp_cert_changed_d),
        false => (s.sp_cert, s.sp_cert_d),
    };
    // (one that changed is not to be trusted lightly)
    let (again, trust) = match changed {
        true => (Kind::Accent, Kind::Elevated),
        false => (Kind::Elevated, Kind::Accent),
    };
    // (all of it, over two lines: a part of it proves nothing)
    let print = cert::words(print);
    let (a, b) = print.split_at(48);
    let live = |m: Msg| (!busy).then_some(m);
    let words = column![
        text::text(CHOICE, title),
        lines(sub(DESC, line)),
        text::own(SMALL, format!("SHA-256  {a}\n{b}")),
        acts(vec![
            press(s.sp_test_again, again, live(Msg::Test)),
            press(s.sp_trust, trust, live(Msg::Trust)),
        ])
    ]
    .spacing(8)
    .width(Fill)
    .align_x(dir::start());
    let sign = icon::icon(Icon::TriangleAlert, 22.0).color(fixed::WARN);
    dir::row([sign.into(), words.into()]).spacing(14).into()
}

// ---- choosing what syncs

/// One of the four ways, a card.
fn way<'a>(
    glyph: Icon,
    name: &'a str,
    line: &'a str,
    chosen: bool,
    m: Option<Msg>,
) -> Element<'a, Message> {
    let ink = if chosen { c().accent } else { c().text_sub };
    let words = column![text::text(CHOICE, name), lines(sub(DESC, line))]
        .spacing(3)
        .width(Fill)
        .align_x(dir::start());
    let mut row = vec![icon::icon(glyph, 22.0).color(ink).into(), words.into()];
    if chosen {
        row.push(icon::icon(Icon::Check, 16.0).color(c().accent).into());
    }
    let row = container(dir::row(row).spacing(14)).height(66);
    let live = m.is_some();
    let face = move |status| {
        let hot = matches!(status, button::Status::Hovered | button::Status::Pressed);
        let edge = match chosen {
            true => (c().accent, 2.0),
            false => (c().divider, 1.0),
        };
        button::Style {
            background: match (chosen, hot) {
                (true, _) => Some(themes::selected().into()),
                (_, true) => Some(c().hover.into()),
                _ => None,
            },
            text_color: if live { c().text } else { c().text_muted },
            border: Border::default().rounded(14).width(edge.1).color(edge.0),
            ..button::Style::default()
        }
    };
    let card = button(row)
        .width(Fill)
        .padding([14.0, 16.0])
        .style(move |_, status| face(status));
    focus::press(card, 14.0, m.map(on)).into()
}

fn ways<'a>(saved: &'a Saved, d: &'a Draft, s: &'static Strings) -> Element<'a, Message> {
    let music = saved.kind == ServerKind::Music;
    let one = |glyph, m: Mode, line| {
        let may = !m.is_up() || saved.upload;
        let act = may.then_some(Msg::Pick(Pick::Mode(m)));
        let line = if may { line } else { s.sp_no_upload };
        way(
            glyph,
            mode_name(saved.kind, m, s),
            line,
            d.files.mode == m,
            act,
        )
    };
    let look = if music { s.sp_listen_d } else { s.sp_look_d };
    let copies = if music {
        s.sp_copies_music_d
    } else {
        s.sp_copies_d
    };
    let mut grid = column![
        dir::row([
            one(Icon::Eye, Mode::Look, look),
            one(Icon::Download, Mode::Copies, copies),
        ])
        .spacing(10)
    ]
    .spacing(10);
    if !music {
        grid = grid.push(
            dir::row([
                one(Icon::Upload, Mode::Backup, s.sp_backup_d),
                one(Icon::ArrowUpDown, Mode::Both, s.sp_both_d),
            ])
            .spacing(10),
        );
    }
    grid.into()
}

fn row<'a>(name: &'a str, line: String, control: Element<'a, Message>) -> Element<'a, Message> {
    if !line.is_empty() {
        return setting_row(name, line, control, Spot::Page, None);
    }
    let name = container(text::text(CHOICE, name))
        .width(Fill)
        .align_x(dir::start());
    padded(dir::row([name.into(), control]).spacing(16).align_y(Center))
}

/// Rows with a line between them.
fn ruled<'a>(rows: Vec<Element<'a, Message>>) -> Element<'a, Message> {
    let mut all = column![].spacing(4);
    for (i, one) in rows.into_iter().enumerate() {
        if i > 0 {
            all = all.push(container(hairline()).padding([0.0, MARK_PAD]));
        }
        all = all.push(one);
    }
    all.into()
}

/// Things to tick, under their row.
fn ticks<'a>(all: Vec<Element<'a, Message>>) -> Element<'a, Message> {
    let long = all.len() > 6;
    let list = column(all).spacing(4).width(Fill).align_x(dir::start());
    let list = container(list).padding([0.0, 16.0]);
    match long {
        true => scroll(list).height(200).into(),
        false => list.into(),
    }
}

fn three<'a, T: Copy + PartialEq + 'a>(
    all: [(T, &'a str); 3],
    now: T,
    to: fn(T) -> Pick,
) -> Element<'a, Message> {
    segmented::inline(&all, now, now, 1.0, move |v| on(Msg::Pick(to(v))))
}

fn toggle<'a>(
    name: &'a str,
    line: &'a str,
    is_on: bool,
    s: &'static Strings,
    to: impl Fn(bool) -> Msg + 'a,
) -> Element<'a, Message> {
    let sw = switch(name, is_on, s, move |yes| on(to(yes)));
    row(name, line.into(), sw)
}

/// A path (or an address) in words that may run right to left: it keeps its own order.
pub(super) fn ltr(path: impl std::fmt::Display) -> String {
    format!("\u{2066}{path}\u{2069}")
}

/// A name among other words, in whichever direction it reads.
pub(super) fn as_is(name: &str) -> String {
    format!("\u{2068}{name}\u{2069}")
}

/// The last part of a path ("Pictures").
fn short(path: &str) -> &str {
    let end = path.trim_end_matches(['/', '\\']);
    end.rsplit(['/', '\\']).next().unwrap_or(end)
}

fn choose<'a>(state: &'a State, saved: &'a Saved, d: &'a Draft, s: &'static Strings) -> Parts<'a> {
    let music = saved.kind == ServerKind::Music;
    let (f, mode) = (&d.files, d.files.mode);
    let lead = if music { s.sp_do_music_d } else { s.sp_do_d };
    let mut all = vec![column![h2(s.sp_do, Some(lead)), padded(ways(saved, d, s))].into()];
    if mode.is_up() {
        all.push(to_server(state, d, s));
    }
    if mode.is_down() {
        all.push(to_here(d, music, s));
    }
    match mode {
        Mode::Look => all.push(what_happens(state, saved, d, s)),
        _ => {
            if mode == Mode::Both {
                all.push(ruled(vec![
                    h2(s.sp_deleting, None),
                    toggle(s.sp_deletes, s.sp_deletes_d, f.deletes, s, |on| {
                        Msg::Pick(Pick::Deletes(on))
                    }),
                ]));
            }
            let when = [(true, s.sp_by_itself), (false, s.sp_by_hand)];
            let when = segmented::inline(&when, f.by_itself, f.by_itself, 1.0, |v| {
                on(Msg::Pick(Pick::ByItself(v)))
            });
            all.push(ruled(vec![
                h2(s.sp_when, None),
                row(s.sp_sync, String::new(), when),
                toggle(s.sp_careful, s.sp_careful_d, f.careful, s, |on| {
                    Msg::Pick(Pick::Careful(on))
                }),
            ]));
        }
    }
    let back = Msg::Cancel;
    let go = match mode {
        Mode::Look if saved.started => s.sp_save,
        Mode::Look => s.sp_start,
        _ => s.sp_see,
    };
    let ready = !d.busy && State::is_ready(d);
    let mut foot = column![].spacing(12);
    if d.busy {
        let n = state.servers.found_so_far;
        let words = match n {
            0 => s.sp_planning.into(),
            n => i18n::fmt(s.srv_syncing, &[&group(n)]),
        };
        foot = foot.push(status(c().accent, words));
    } else if let Some(h) = &d.halt {
        foot = foot.push(status(fixed::WARN, halt(saved.kind, h, s)));
    }
    foot = foot.push(acts(vec![
        press(
            if saved.started { s.m_cancel } else { s.back },
            Kind::Elevated,
            Some(back),
        ),
        press(go, Kind::Accent, ready.then_some(Msg::Start)),
    ]));
    (all, Some(foot.into()))
}

/// "Just look": what that means, before Start.
fn what_happens<'a>(
    state: &'a State,
    saved: &'a Saved,
    d: &'a Draft,
    s: &'static Strings,
) -> Element<'a, Message> {
    let music = saved.kind == ServerKind::Music;
    let known = super::sources_page::items(state, &d.source);
    let found = state.servers.found.filter(|f| f.0 == d.source);
    let n = group(found.map_or(known, |f| f.1).max(known));
    let show = if music {
        s.sp_will_music
    } else {
        s.sp_will_show
    };
    let mut all = column![h2(s.sp_will, None)].spacing(8);
    let hearts = if saved.hearts {
        Some(s.sp_will_hearts)
    } else {
        None
    };
    let say = [
        Some(i18n::fmt(show, &[&n])),
        Some(s.sp_will_small.into()),
        Some(s.sp_will_stay.into()),
        hearts.map(String::from),
    ];
    for words in say.into_iter().flatten() {
        all = all.push(container(status(fixed::SUCCESS, words)).padding([0.0, MARK_PAD]));
    }
    all.push(Space::new().height(4)).into()
}

fn to_server<'a>(state: &'a State, d: &'a Draft, s: &'static Strings) -> Element<'a, Message> {
    let f = &d.files;
    let own = state.own_folders();
    let names: Vec<&str> = f.folders.iter().map(|p| short(p)).collect();
    let line = match (names.is_empty(), own.is_empty()) {
        (false, _) => names.join(", "),
        (_, true) => s.sp_no_folders.into(),
        _ => s.sp_no_folder.into(),
    };
    let pick = |label| press(label, Kind::Elevated, Some(Msg::Pick(Pick::Folders)));
    let open = d.folders && !own.is_empty();
    let act = pick(if open { s.sp_done } else { s.sp_choose });
    let mut folders = column![row(s.sp_folders, line, act)];
    if open {
        let one = |p: std::path::PathBuf| {
            let p = p.to_str()?.to_string();
            let is_on = f.folders.contains(&p);
            Some(tick(p.clone(), is_on, Pick::Folder(p, !is_on)))
        };
        folders = folders.push(ticks(own.into_iter().filter_map(one).collect()));
    }
    let albums = [
        (Album::None, s.sp_album_none),
        (Album::Computer, s.sp_album_pc),
        (Album::Folders, s.sp_album_each),
    ];
    let albums = three(albums, f.album, Pick::Album);
    let albums = row(s.sp_album, s.sp_album_d.into(), albums);
    ruled(vec![h2(s.sp_up, None), folders.into(), albums])
}

fn tick<'a>(label: String, is_on: bool, p: Pick) -> Element<'a, Message> {
    checkbox::checkbox(label, is_on, on(Msg::Pick(p)))
}

fn to_here<'a>(d: &'a Draft, music: bool, s: &'static Strings) -> Element<'a, Message> {
    let f = &d.files;
    let mut at = ltr(&f.copies);
    if let Some(n) = d.room {
        at = format!("{at} · {}", i18n::fmt(s.sp_free, &[&size_of(n, s)]));
    }
    if f.copies.is_empty() {
        at = s.sp_no_folder.into();
    }
    let change = press(s.sp_change, Kind::Elevated, Some(Msg::PickCopies));
    let some = if music { s.sp_playlists } else { s.sp_albums };
    let what = [
        (What::Everything, s.sp_everything),
        (What::Chosen, some),
        (What::Favorites, s.sp_favorites),
    ];
    let what = three(what, f.what, Pick::What);
    let mut whats = column![row(s.sp_what, String::new(), what)];
    if f.what == What::Chosen {
        whats = whats.push(match &d.albums {
            None => padded(status(c().accent, s.srv_testing.into())),
            Some(Err(e)) => {
                let kind = if music { KINDS[1] } else { KINDS[0] };
                padded(status(fixed::WARN, fault(kind, e, s)))
            }
            Some(Ok(none)) if none.is_empty() => {
                padded(status(c().text_muted, s.sp_no_albums.into()))
            }
            Some(Ok(list)) => ticks(
                list.iter()
                    .map(|a| {
                        let is_on = f.chosen.contains(&a.id);
                        let label = format!("{} · {}", as_is(&a.name), group(a.items));
                        tick(label, is_on, Pick::Chosen(a.id.clone(), !is_on))
                    })
                    .collect(),
            ),
        });
    }
    let at = row(s.sp_where, at, change);
    ruled(vec![h2(s.sp_down, None), at, whats.into()])
}

// ---- a server that runs

/// A number and what it counts.
pub(super) fn fact<'a>(n: String, words: String, ink: Color) -> Element<'a, Message> {
    column![
        text::own(role(20.0, Weight::Semibold), n).color(ink),
        lines(sub(DESC, words))
    ]
    .spacing(2)
    .width(Fill)
    .align_x(dir::start())
    .into()
}

fn runs<'a>(
    state: &'a State,
    saved: &'a Saved,
    id: Source,
    s: &'static Strings,
) -> Vec<Element<'a, Message>> {
    let music = saved.kind == ServerKind::Music;
    let f: &Files = &saved.files;
    let mode = mode_name(saved.kind, f.mode, s);
    let mode_line = match (f.mode, music) {
        (Mode::Look, true) => s.sp_listen_d,
        (Mode::Look, _) => s.sp_look_d,
        (Mode::Copies, true) => s.sp_copies_music_d,
        (Mode::Copies, _) => s.sp_copies_d,
        (Mode::Backup, _) => s.sp_backup_d,
        (Mode::Both, _) => s.sp_both_d,
    };
    let show = if music {
        s.srv_show_music
    } else {
        s.srv_show_d
    };
    let mut does = vec![
        h2(s.sp_does, None),
        row(
            mode,
            mode_line.into(),
            press(s.sp_change, Kind::Elevated, Some(Msg::Choose(id))),
        ),
        toggle(s.srv_show, show, saved.shown, s, move |on| {
            Msg::Show(id, on)
        }),
        toggle(s.sp_hearts, s.sp_hearts_d, saved.hearts, s, move |on| {
            Msg::Hearts(id, on)
        }),
    ];
    if music {
        does.push(toggle(s.srv_tell, s.srv_tell_d, saved.tell, s, move |on| {
            Msg::Tell(id, on)
        }));
    }
    let ask = Some(Msg::Ask(saved.kind, Some(id)));
    let kept = if music {
        s.sp_account_music
    } else {
        s.sp_account_d
    };
    let known = match saved.version.is_empty() {
        true => kept.to_string(),
        false => format!("{} · {kept}", version(saved.kind, &saved.version)),
    };
    let account = ruled(vec![
        h2(s.sp_account, None),
        dir::row([
            padded(
                column![
                    text::own(
                        CHOICE,
                        format!("{} · {}", saved.user, ltr(address::short(&saved.address)))
                    ),
                    lines(sub(DESC, known))
                ]
                .spacing(2)
                .width(Fill)
                .align_x(dir::start()),
            ),
            container(press(s.sp_again, Kind::Elevated, ask))
                .padding(MARK_PAD)
                .into(),
        ])
        .align_y(Center)
        .into(),
        row(
            s.srv_disconnect,
            s.sp_leave_d.into(),
            press(s.sp_leave, Kind::Elevated, Some(Msg::AskDisconnect(id))),
        ),
    ]);
    vec![going(state, saved, id, s), ruled(does), account]
}

/// How the sync goes: its bar and numbers while files move, a line otherwise.
fn going<'a>(
    state: &'a State,
    saved: &'a Saved,
    id: Source,
    s: &'static Strings,
) -> Element<'a, Message> {
    let doing = state.servers.doing(&id);
    let (dot, words) = how(state, saved, &id, s);
    let (step, done) = match (&doing, state.servers.did(&id)) {
        (Doing::Files(f), _) => (Some(*f), false),
        (d, Some(did)) if !d.is_busy() => (Some(did.step), true),
        _ => (None, false),
    };
    let mut all = column![].spacing(14).width(Fill);
    match doing {
        Doing::Files(f) => {
            let (now, of) = (f.up + f.down, f.up_of + f.down_of);
            let share = now as f32 / of.max(1) as f32;
            let title = i18n::fmt(s.sp_going, &[&mode_name(saved.kind, saved.files.mode, s)]);
            let line = dir::row([
                container(text::text(CHOICE, title))
                    .width(Fill)
                    .align_x(dir::start())
                    .into(),
                sub(DESC, i18n::fmt(s.sp_of, &[&group(now), &group(of)])).into(),
            ]);
            all = all.push(line).push(progress::bar(share));
        }
        _ => all = all.push(status(dot, words)),
    }
    if let Some(f) = step {
        let mut facts = Vec::new();
        let word = |n: u64, of: u64, whole: &'static str, part: &'static str| match n == of {
            true => whole.to_string(),
            false => i18n::fmt(part, &[&group(of)]),
        };
        let ink = |n: u64, of: u64| if n == of { fixed::SUCCESS } else { c().text };
        if f.up_of > 0 {
            let words = word(f.up, f.up_of, s.sp_sent, s.sp_sent_of);
            facts.push(fact(group(f.up), words, ink(f.up, f.up_of)));
        }
        if f.down_of > 0 {
            let words = word(f.down, f.down_of, s.sp_fetched, s.sp_fetched_of);
            facts.push(fact(group(f.down), words, ink(f.down, f.down_of)));
        }
        if f.bad > 0 {
            facts.push(fact(group(f.bad), s.sp_bad.into(), c().text));
        }
        if !facts.is_empty() {
            all = all.push(dir::row(facts).spacing(16));
        }
        let note = if done { "" } else { s.sp_goes_on };
        let see = done && f.bad > 0;
        if !note.is_empty() || see {
            let mut foot = vec![lines(sub(DESC, note))];
            if see {
                foot.push(press(s.sp_see_bad, Kind::Quiet, Some(Msg::Bad(true))));
            }
            all = all.push(dir::row(foot).spacing(12).align_y(Center));
        }
    }
    padded(all)
}
