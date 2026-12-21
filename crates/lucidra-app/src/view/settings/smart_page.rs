// SPDX-License-Identifier: GPL-3.0-or-later
//! Settings › Library › Smart categories (docs/specs/tagging.md AC-TAG-12, board
//! `SettingsLibrary-SmartCategories-v02`): the status row, the switch, what to index, and
//! the background switch. The rows are built from `Smart::status`, the one state the Activity
//! card reads too; nothing here reads a file or a database (guard `ac_tag_guard_no_ui_thread`).

use super::*;
use crate::library::Msg as LibMsg;
use crate::smart::{Msg as SmartMsg, Status};
use iced::widget::column;
use lucidra_kit::{chip, progress};

fn msg(m: SmartMsg) -> Message {
    Message::Library(LibMsg::Smart(m))
}

/// `n` MB as the screens say it (decimal, rounded up: the files are 31.8 MB, "32 MB").
fn mb(bytes: u64) -> u64 {
    bytes.div_ceil(1_000_000)
}

/// What the status row says: its title, its line, the bar's share (`None`: no bar; `Some(None)`:
/// a still indeterminate bar), and the button.
struct Row {
    title: String,
    line: String,
    bar: Option<Option<f32>>,
    button: Option<(String, SmartMsg, Kind)>,
}

fn row(state: &State, s: &'static Strings) -> Row {
    let sm = &state.library.smart;
    let photos = state
        .library
        .catalog
        .as_deref()
        .map_or(0, |c| u64::from(c.images));
    let size = mb(lucidra_tag::models::CATEGORIES.bytes);
    let group = crate::view::library::group;
    let btn = |label: &str, m, k| Some((label.to_string(), m, k));
    let mut r = Row {
        title: s.smart_sorting.to_string(),
        line: String::new(),
        bar: None,
        button: None,
    };
    match sm.status {
        Status::Off => {
            r.title = s.smart_title.to_string();
            r.line = s.smart_off_d.to_string();
        }
        Status::NeedsDownload => {
            r.line = i18n::fmt(s.smart_need_dl, &[&size]);
            r.button = btn(
                &i18n::fmt(s.smart_download, &[&size]),
                SmartMsg::Download,
                Kind::Accent,
            );
        }
        Status::Downloading { got, total } => {
            r.line = i18n::fmt(s.smart_dl, &[&mb(got), &mb(total)]);
            r.bar = Some(Some(got as f32 / total.max(1) as f32));
            r.button = btn(s.smart_cancel, SmartMsg::CancelDownload, Kind::Elevated);
        }
        Status::DownloadFailed => {
            r.title = s.smart_dl_fail.to_string();
            r.button = btn(s.smart_try_again, SmartMsg::TryAgain, Kind::Accent);
        }
        Status::Ready => {
            r.title = s.smart_title.to_string();
            r.line = i18n::fmt(s.smart_done, &[&group(photos)]);
        }
        Status::Loading => {
            r.line = s.smart_loading.to_string();
            // (a still bar: no loop here, Saver mode or not)
            r.bar = Some(None);
        }
        Status::Running { done, total } => {
            r.line = match sm.eta_min {
                Some(min) => i18n::fmt(s.smart_sorting_d, &[&group(done), &group(total), &min]),
                None => i18n::fmt(s.smart_paused_d, &[&group(done), &group(total)]),
            };
            r.bar = Some(Some(done as f32 / total.max(1) as f32));
            r.button = btn(s.smart_pause, SmartMsg::Pause, Kind::Elevated);
        }
        Status::Paused { done, total } => {
            r.title = s.smart_paused.to_string();
            r.line = i18n::fmt(s.smart_paused_d, &[&group(done), &group(total)]);
            r.bar = Some(Some(done as f32 / total.max(1) as f32));
            r.button = btn(s.smart_resume, SmartMsg::Resume, Kind::Elevated);
        }
        Status::Saver { done, total } => {
            r.title = s.smart_saver.to_string();
            r.line = i18n::fmt(s.smart_paused_d, &[&group(done), &group(total)]);
            r.bar = Some(Some(done as f32 / total.max(1) as f32));
            r.button = btn(s.smart_run_anyway, SmartMsg::Resume, Kind::Elevated);
        }
        Status::Done { total } => {
            r.title = s.smart_title.to_string();
            r.line = i18n::fmt(s.smart_done, &[&group(total)]);
        }
        Status::Unreadable { files } => {
            r.title = i18n::fmt(s.smart_unreadable, &[&group(files)]);
            r.button = btn(s.smart_try_again, SmartMsg::TryAgain, Kind::Elevated);
        }
        Status::Stopped { done } => {
            r.title = s.smart_title.to_string();
            r.line = i18n::fmt(s.smart_stopped, &[&group(done)]);
            r.button = btn(s.smart_try_again, SmartMsg::TryAgain, Kind::Accent);
        }
    }
    r
}

/// The section in its raised box, on its own (the goldens draw it so: the dialog scrolls, the render
/// does not).
pub fn smart_section<'a>(state: &'a State, s: &'static Strings) -> Element<'a, Message> {
    parted(vec![smart(state, s)])
}

/// The section: heading with its "New" tag, then the rows.
pub(super) fn smart<'a>(state: &'a State, s: &'static Strings) -> Element<'a, Message> {
    let sm = &state.library.smart;
    let st = &state.settings.smart;
    let r = row(state, s);
    let head = markable(
        dir::row([
            container(text::text(H2, s.sec_smart))
                .width(Fill)
                .align_x(dir::start())
                .into(),
            chip::tag(s.smart_new),
        ])
        .align_y(Center),
        0.0,
    );
    // the status row: words on the start side, the button on the end side, the bar under both
    let words = column![text::own(CHOICE, r.title), lines(sub(DESC, r.line))]
        .spacing(2)
        .width(Fill)
        .align_x(dir::start());
    let mut top: Vec<Element<'a, Message>> = vec![words.into()];
    if let Some((label, m, kind)) = r.button {
        top.push(
            container(setting_row::action_with(
                lucidra_kit::button::label(label),
                kind,
                Some(msg(m)),
            ))
            .width(150)
            .into(),
        );
    }
    let mut status = column![dir::row(top).spacing(16).align_y(Center)].spacing(8);
    if let Some(share) = r.bar {
        status = status.push(progress::bar(share.unwrap_or(0.3)));
    }
    let status = markable(status, 0.0);
    // the confirm for the first download replaces the switch's row until answered
    let on = st.categories;
    let switch: Element<'a, Message> = if sm.confirm {
        let size = mb(lucidra_tag::models::CATEGORIES.bytes);
        markable(
            column![
                text::text(CHOICE, s.smart_confirm_t),
                lines(sub(DESC, s.smart_confirm_d)),
                dir::row([
                    container(setting_row::action_with(
                        lucidra_kit::button::label(i18n::fmt(s.smart_download, &[&size])),
                        Kind::Accent,
                        Some(msg(SmartMsg::ConfirmDownload)),
                    ))
                    .width(150)
                    .into(),
                    container(setting_row::action(
                        s.smart_cancel,
                        Kind::Elevated,
                        Some(msg(SmartMsg::CancelConfirm)),
                    ))
                    .width(110)
                    .into(),
                ])
                .spacing(8),
            ]
            .spacing(6)
            .align_x(dir::start()),
            0.0,
        )
    } else {
        setting_row(
            s.smart_title,
            s.smart_switch_d,
            lucidra_kit::button::toggle(on, Some(msg(SmartMsg::Switch(!on)))),
            Spot::SkipHidden,
            None,
        )
    };
    // what to index: folders (the library's roots) and kinds
    let tick = |label: String, on: bool, m: Option<SmartMsg>| -> Element<'a, Message> {
        match m {
            Some(m) => lucidra_kit::button::switch(label, on, msg(m)),
            None => chip::badge(label),
        }
    };
    let live = on;
    let roots = state
        .library
        .catalog
        .as_deref()
        .map_or(&[][..], |c| &c.roots[..]);
    let folders: Vec<Element<'a, Message>> = roots
        .iter()
        .map(|root| {
            let name = root
                .path
                .file_name()
                .map_or_else(|| root.path.to_string_lossy(), |n| n.to_string_lossy())
                .into_owned();
            let ticked = !sm.roots_off.contains(&root.id);
            tick(
                name,
                ticked,
                live.then_some(SmartMsg::Folder(root.id, !ticked)),
            )
        })
        .collect();
    let kinds: Vec<Element<'a, Message>> = vec![
        tick(
            s.smart_photos.to_string(),
            st.photos,
            live.then_some(SmartMsg::Photos(!st.photos)),
        ),
        tick(
            s.smart_videos.to_string(),
            st.videos,
            live.then_some(SmartMsg::Videos(!st.videos)),
        ),
    ];
    let what = markable(
        column![
            text::text(CHOICE, s.smart_what),
            lines(sub(DESC, s.smart_what_d)),
            lines(sub(DESC, s.smart_folders)),
            dir::row(folders).spacing(8),
            lines(sub(DESC, s.smart_kinds)),
            dir::row(kinds).spacing(8),
        ]
        .spacing(6)
        .align_x(dir::start()),
        0.0,
    );
    let bg = setting_row(
        s.smart_bg,
        s.smart_bg_d,
        lucidra_kit::button::toggle(
            st.background,
            live.then_some(msg(SmartMsg::Background(!st.background))),
        ),
        Spot::SkipHidden,
        None,
    );
    // Write tags to XMP sidecars (AC-TAG-13): a switch of its own, off by default
    let xmp = setting_row(
        s.smart_xmp,
        s.smart_xmp_d.to_string(),
        container(lucidra_kit::segmented::boolean(
            s.smart_xmp,
            [s.off, s.on],
            st.xmp,
            Message::ToggleXmp,
        ))
        .width(56)
        .into(),
        Spot::SmartXmp,
        None,
    );
    column![head, status, switch, what, bg, xmp, people(state, s)]
        .spacing(4)
        .into()
}

/// The People switch with its download progress, and the Face data row with its Delete
/// (docs/specs/people.md AC-PEOPLE-1, 10). The opt-in and the delete confirms are the shared
/// confirm card over Settings (`people_confirm`), not rows of their own.
fn people<'a>(state: &'a State, s: &'static Strings) -> Element<'a, Message> {
    let sm = &state.library.smart;
    let on = state.settings.smart.faces;
    let button = |label: String, kind, m: SmartMsg, w: f32| -> Element<'a, Message> {
        container(setting_row::action_with(
            lucidra_kit::button::label(label),
            kind,
            Some(msg(m)),
        ))
        .width(w)
        .into()
    };
    // (the progress and the failure replace the switch's row until they are over)
    let switch: Element<'a, Message> = if let Some(got) = sm.faces_dl {
        let total: u64 = lucidra_tag::models::FACES.iter().map(|m| m.bytes).sum();
        markable(
            column![
                dir::row([
                    column![
                        text::text(CHOICE, s.people_switch),
                        lines(sub(DESC, i18n::fmt(s.people_dl, &[&mb(got), &mb(total)]))),
                    ]
                    .spacing(2)
                    .width(Fill)
                    .align_x(dir::start())
                    .into(),
                    button(
                        s.smart_cancel.to_string(),
                        Kind::Elevated,
                        SmartMsg::CancelFacesDownload,
                        110.0
                    ),
                ])
                .spacing(16)
                .align_y(Center),
                progress::bar(got as f32 / total.max(1) as f32),
            ]
            .spacing(8),
            0.0,
        )
    } else if sm.faces_failed {
        markable(
            dir::row([
                column![
                    text::text(CHOICE, s.smart_dl_fail),
                    lines(sub(DESC, s.people_switch_d)),
                ]
                .spacing(2)
                .width(Fill)
                .align_x(dir::start())
                .into(),
                button(
                    s.smart_try_again.to_string(),
                    Kind::Accent,
                    SmartMsg::ConfirmFaces,
                    150.0,
                ),
            ])
            .spacing(16)
            .align_y(Center),
            0.0,
        )
    } else {
        setting_row(
            s.people_switch,
            s.people_switch_d,
            lucidra_kit::button::toggle(on, Some(msg(SmartMsg::Faces(!on)))),
            Spot::SkipHidden,
            None,
        )
    };
    // Face data: what is stored, and the one way to delete all of it
    let c = sm.face_counts;
    let line = match c.faces {
        0 => s.face_data_none.to_string(),
        n => i18n::fmt(
            s.face_data_n,
            &[&crate::view::library::group(n as u64), &c.people],
        ),
    };
    let data = setting_row(
        s.face_data,
        line,
        setting_row::action_with(
            lucidra_kit::button::label(format!("{}…", s.face_delete)),
            Kind::Elevated,
            (c.faces > 0).then_some(msg(SmartMsg::AskDeleteFaces)),
        ),
        Spot::SkipHidden,
        None,
    );
    column![switch, data].spacing(4).into()
}

/// The People confirms asked from Settings, as the shared confirm card (AC-SET2-5): the opt-in
/// ("Turn on face grouping", with what the download is) and "Delete all face data". `None` when
/// none is asked (the card layer alone: the host stacks it over Settings).
pub fn people_confirm<'a>(state: &'a State, s: &'static Strings) -> Option<Element<'a, Message>> {
    use lucidra_kit::confirm_card::{Action, layer};
    let sm = &state.library.smart;
    let h = state.window_size.height;
    if sm.faces_confirm {
        let mut line = s.opt_in_d.to_string();
        if !sm.have_faces() {
            let size = mb(lucidra_tag::models::FACES.iter().map(|m| m.bytes).sum());
            line = format!("{line}\n{}", i18n::fmt(s.opt_in_dl, &[&size]));
        }
        line = format!("{line}\n{}", s.opt_in_foot);
        let action = Action {
            glyph: lucidra_kit::icon::Icon::Users,
            danger: false,
            name: s.opt_in_a.into(),
            line: line.into(),
            on_press: msg(SmartMsg::ConfirmFaces),
        };
        return Some(layer(
            s.opt_in_t,
            action,
            None,
            s.m_cancel,
            h,
            msg(SmartMsg::CancelFacesConfirm),
        ));
    }
    if sm.delete_confirm {
        let line = format!(
            "{}\n{}",
            i18n::fmt(s.face_delete_d, &[&sm.face_counts.people]),
            s.cant_undo
        );
        let action = Action {
            glyph: lucidra_kit::icon::Icon::Trash,
            danger: true,
            name: s.face_delete_a.into(),
            line: line.into(),
            on_press: msg(SmartMsg::DeleteFaces),
        };
        return Some(layer(
            s.face_delete_t,
            action,
            None,
            s.m_cancel,
            h,
            msg(SmartMsg::CancelDeleteFaces),
        ));
    }
    None
}
