// SPDX-License-Identifier: GPL-3.0-or-later
//! The film's bookmarks (docs/specs/bookmarks.md): their page behind the player's menu, and the note that says one
//! was kept or removed. Pure: a function of `State`.
use iced::widget::{Space, button as raw, column, container, mouse_area, row, text_input};
use iced::{Border, Center, Element, Fill, Padding};
use lucidra_core::bookmarks::{MAX_NAME, Mark};
use lucidra_kit::floating_toolbar::{self as ft, Action};
use lucidra_kit::icon::{Icon, icon};
use lucidra_kit::scale::{half, len};
use lucidra_kit::scrubber::timecode;
use lucidra_kit::themes::c;
use lucidra_kit::tokens::{Role, radius};
use lucidra_kit::{button, chrome, dir, focus, media, text};

use super::video::TOP_ROOM;
use super::video_menus::{head, note};
use crate::app::Message;
use crate::i18n::Strings;
use crate::video::{Marks, Menu, Msg, Noted, Video, marks::FIELD};

type Row<'a> = Element<'a, Message>;

/// A row, its picture, and the room the words and the two buttons have.
const ROW_H: f32 = 56.0;
const PICTURE: [f32; 2] = [72.0, 42.0];
const ACTIONS_W: f32 = 68.0;
const WORDS_W: f32 = 196.0;
const PICTURE_CORNER: f32 = 6.0;

fn to(m: Marks) -> Message {
    Message::Video(Msg::Marks(m))
}

/// The page: keep this moment, then every moment kept.
pub(super) fn page<'a>(v: &'a Video, s: &'static Strings) -> Vec<Row<'a>> {
    let mut rows = vec![head(Menu::Marks, s.p_marks, None), here(s)];
    if v.marks.list.is_empty() {
        rows.push(Space::new().height(6).into());
        rows.push(note(s.p_marks_none));
    }
    rows.extend(v.marks.list.iter().map(|m| one(v, m, s)));
    rows
}

/// "+ Bookmark this moment", quietly filled: the page's one thing to do.
fn here<'a>(s: &'static Strings) -> Row<'a> {
    let content = dir::row(vec![
        icon(Icon::Plus, 16.0).color(c().accent).into(),
        container(text::text(Role::ROW_TITLE, s.p_mark_here))
            .width(Fill)
            .align_x(dir::start())
            .into(),
        text::text(Role::MENU_HINT, "Shift+B")
            .color(c().text_sub)
            .into(),
    ])
    .spacing(10)
    .align_y(Center);
    let face = raw(container(content).center_y(Fill))
        .width(Fill)
        .height(len(40.0))
        .padding([0.0, 12.0])
        .style(|_, status| fill(true, status));
    let stop = focus::press(face, half(radius::TRACK), Some(to(Marks::Here)));
    container(stop).padding([2.0, 0.0]).into()
}

/// A row's face: filled at rest (`lit`), or only under the pointer.
fn fill(lit: bool, status: raw::Status) -> raw::Style {
    let hot = matches!(status, raw::Status::Hovered | raw::Status::Pressed);
    raw::Style {
        background: (lit || hot).then(|| c().hover.into()),
        border: Border::default().rounded(half(radius::TRACK)),
        ..raw::Style::default()
    }
}

fn one<'a>(v: &'a Video, m: &'a Mark, s: &'static Strings) -> Row<'a> {
    let total = v.duration.unwrap_or(0.0) as f32;
    let [w, h] = PICTURE;
    let picture: Row<'a> = match v.seek_picture(m.at as f32) {
        Some(p) => lucidra_kit::fade::picture(p)
            .width(w)
            .height(h)
            .content_fit(iced::ContentFit::Cover)
            .border_radius(PICTURE_CORNER)
            .into(),
        None => container(icon(Icon::Bookmark, 16.0).color(c().text_muted))
            .center_x(w)
            .center_y(h)
            .style(|_| {
                container::Style::default()
                    .background(c().track)
                    .border(Border::default().rounded(PICTURE_CORNER))
            })
            .into(),
    };
    if let Some((at, typed)) = &v.marks.naming
        && *at == m.at
    {
        let line = dir::row(vec![picture, name_field(typed, s)])
            .spacing(8)
            .align_y(Center);
        return container(line)
            .height(len(ROW_H))
            .center_y(len(ROW_H))
            .padding([0.0, 10.0])
            .into();
    }
    // (the two buttons show on the pointer's row, and on every row while the keyboard is used)
    let shown = v.marks.over == Some(m.at) || focus::keyboard();
    let time = text::own(Role::TIMECODE, timecode(m.at as f32, total)).color(c().text_sub);
    let words: Row<'a> = match m.name.is_empty() {
        true => time.into(),
        false => {
            let role = Role::MENU;
            let room = len(WORDS_W) - if shown { len(ACTIONS_W) } else { 0.0 };
            let name = text::cut(&m.name, text::size(role), text::font(role), room);
            column![text::own(role, name).color(c().text), time]
                .spacing(1)
                .align_x(dir::start())
                .into()
        }
    };
    let content = dir::row(vec![
        picture,
        container(words).width(Fill).align_x(dir::start()).into(),
    ])
    .spacing(12)
    .align_y(Center);
    let face = raw(container(content).center_y(Fill))
        .width(Fill)
        .height(len(ROW_H))
        .padding([0.0, 10.0])
        .style(move |_, status| fill(shown && !focus::keyboard(), status));
    let go = focus::press(face, half(radius::TRACK), Some(to(Marks::Go(m.at))));
    let actions: Row<'a> = match shown {
        true => {
            let act = |glyph, name, msg| ft::bare(Action::new(glyph, name, "", Some(to(msg))));
            let pair = dir::row(vec![
                act(Icon::Pencil, s.v_rename, Marks::Name(m.at)),
                act(Icon::Trash, s.m_remove, Marks::Remove(m.at)),
            ]);
            container(pair)
                .width(Fill)
                .height(len(ROW_H))
                .align_x(dir::end())
                .align_y(Center)
                .padding(dir::pad(Padding::ZERO.right(6.0)))
                .into()
        }
        false => Space::new().into(),
    };
    mouse_area(iced::widget::stack![go, actions])
        .on_enter(to(Marks::Over(Some(m.at))))
        .on_exit(to(Marks::Over(None)))
        .into()
}

fn name_field<'a>(typed: &str, s: &'static Strings) -> Row<'a> {
    let role = Role::MENU;
    text_input(s.p_mark, typed)
        .id(FIELD)
        .on_input(|t| to(Marks::Typed(t.chars().take(MAX_NAME).collect())))
        .on_submit(to(Marks::Keep))
        .font(text::font(role))
        .size(text::size(role))
        .line_height(text::LINE)
        .padding([7.0, 10.0])
        .width(Fill)
        .align_x(dir::start())
        .style(|_, _| text_input::Style {
            background: c().track.into(),
            border: Border::default().rounded(8).width(1).color(c().accent),
            icon: c().text_sub,
            placeholder: c().text_muted,
            value: c().text,
            selection: c().accent_soft,
        })
        .into()
}

/// "Bookmark added 0:41:07 · Name it" and "Bookmark removed · Undo", at the top for a moment.
pub(super) fn noted<'a>(v: &Video, s: &'static Strings) -> Row<'a> {
    let Some((what, _)) = &v.marks.note else {
        return Space::new().into();
    };
    let total = v.duration.unwrap_or(0.0) as f32;
    let (words, time, act, msg) = match what {
        Noted::Added(at) => (
            s.p_mark_added,
            Some(timecode(*at as f32, total)),
            s.p_mark_name,
            Marks::Name(*at),
        ),
        Noted::Removed(_) => (s.p_mark_removed, None, s.v_undo, Marks::Undo),
    };
    let face = media::chrome_dark(move || {
        let mut items: Vec<Row<'a>> = vec![
            icon(Icon::Bookmark, 16.0).color(c().accent).into(),
            text::text(Role::ROW_TITLE, words).color(c().text).into(),
        ];
        items.extend(time.map(|t| text::own(Role::TIMECODE, t).color(c().text_sub).into()));
        let press = button::button(
            button::label(act).color(c().accent),
            button::Kind::Quiet,
            Some(to(msg)),
        );
        items.push(press);
        chrome::surface(
            container(dir::row(items).spacing(10).align_y(Center)).padding(dir::pad(Padding {
                top: 6.0,
                right: 14.0,
                bottom: 6.0,
                left: 14.0,
            })),
        )
    });
    container(row![face])
        .width(Fill)
        .height(Fill)
        .center_x(Fill)
        .align_top(Fill)
        .padding(Padding::ZERO.top(TOP_ROOM))
        .into()
}
