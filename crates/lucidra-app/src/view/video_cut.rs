// SPDX-License-Identifier: GPL-3.0-or-later
//! Cutting and converting (docs/specs/cut-convert.md): the bar that stands in for the controls (the film's
//! pictures with two ends to drag), "Save a copy" over it, and the chip while a copy is written. Pure: a function
//! of `State`.
use iced::widget::{Space, button as raw, column, container, mouse_area, row, stack, text_input};
use iced::{Border, Center, Element, Fill, Padding};
use lucidra_kit::floating_toolbar::{self as ft, Action};
use lucidra_kit::icon::{Icon, icon};
use lucidra_kit::scale::len;
use lucidra_kit::scrubber::timecode;
use lucidra_kit::themes::c;
use lucidra_kit::tokens::{Role, radius, trim as k};
use lucidra_kit::trim::Trim;
use lucidra_kit::{button, chrome, dir, fade, focus, media, option_list, segmented, text, tooltip};
use lucidra_player::mpv::convert::Kind;
use lucidra_player::video::Range;

use super::activity::words::ltr;
use super::video::EDGE;
use super::video_bar::play_glyph;
use super::video_menus::{control_row, note};
use crate::app::{Message, State};
use crate::i18n::{Strings, fmt};
use crate::video::cut::{self, Choice, Cut, End, FIELD, Tab};
use crate::video::{Menu, Msg, Video, region};

type Row<'a> = Element<'a, Message>;

/// The bar: its widest, its distance from the window's sides, the room round and between its rows.
const MOST: f32 = 1040.0;
const SIDE: f32 = 24.0;
const PAD: [f32; 3] = [12.0, 14.0, 10.0];
const HEAD_H: f32 = 32.0;
const FOOT_H: f32 = 44.0;
const GAP: f32 = 4.0;
pub const HEIGHT: f32 = PAD[0] + HEAD_H + GAP + k::HEIGHT + GAP + FOOT_H + PAD[2];
/// "Save a copy": its width and a row's height.
const SHEET_W: f32 = 320.0;
const ROW_H: f32 = 46.0;
/// The saving chip.
const CHIP_H: f32 = 30.0;

fn vm(m: Msg) -> Message {
    Message::Video(m)
}

fn to(m: Cut) -> Message {
    vm(Msg::Cut(m))
}

fn bar_width(window: f32) -> f32 {
    (window - 2.0 * SIDE).clamp(320.0, MOST)
}

/// The width the film's pictures have in a window this wide.
pub fn strip_width(window: f32) -> f32 {
    bar_width(window) - 2.0 * (PAD[1] + k::HANDLE)
}

/// Where "Save a copy" stands: its foot over the window's, its end from the window's.
pub(super) fn sheet_place(window: f32) -> (f32, f32) {
    let side = (window - bar_width(window)) / 2.0;
    (EDGE + PAD[2] + FOOT_H + 6.0, side + PAD[1])
}

/// The bar at the window's foot, in place of the controls.
pub(super) fn layer<'a>(v: &'a Video, state: &'a State, s: &'static Strings) -> Row<'a> {
    let bar = media::chrome_dark(move || {
        let rows = column![head(v, s), strip(v), foot(v, s)].spacing(GAP);
        chrome::surface(
            container(rows)
                .padding(Padding {
                    top: PAD[0],
                    right: PAD[1],
                    bottom: PAD[2],
                    left: PAD[1],
                })
                .width(bar_width(state.window_size.width))
                .height(HEIGHT),
        )
    });
    let bar = mouse_area(bar)
        .on_enter(vm(Msg::Over(region::CARD, true)))
        .on_exit(vm(Msg::Over(region::CARD, false)));
    container(bar)
        .width(Fill)
        .height(Fill)
        .align_x(Center)
        .align_bottom(Fill)
        .padding(Padding::ZERO.bottom(EDGE))
        .into()
}

/// "A part / Whole video", how long that is, and out.
fn head<'a>(v: &'a Video, s: &'static Strings) -> Row<'a> {
    let whole = v.cut.open.as_ref().is_some_and(|p| p.whole);
    let which = [(false, s.cv_part), (true, s.cv_whole)];
    let (from, till) = v.kept().unwrap_or_default();
    let out = ft::bare(Action::new(
        Icon::Close,
        s.close,
        "Esc",
        Some(to(Cut::Close)),
    ));
    across(
        segmented::inline(&which, whole, whole, 1.0, |w| to(Cut::Whole(w))),
        text::own(Role::ROW_TITLE, cut::long(till - from))
            .color(c().text)
            .into(),
        out,
        HEAD_H,
    )
}

/// Something at the start, in the middle and at the end, the middle one truly in the middle.
fn across<'a>(start: Row<'a>, middle: Row<'a>, end: Row<'a>, height: f32) -> Row<'a> {
    dir::row(vec![
        container(start).width(Fill).align_x(dir::start()).into(),
        middle,
        container(end).width(Fill).align_x(dir::end()).into(),
    ])
    .align_y(Center)
    .height(height)
    .into()
}

/// The film's pictures, and over them what is kept. Left to right in every language.
fn strip<'a>(v: &'a Video) -> Row<'a> {
    let _ltr = dir::scope(false);
    let total = v.duration.unwrap_or(0.0) as f32;
    let Some(p) = &v.cut.open else {
        return Space::new().height(k::HEIGHT).into();
    };
    let pictures = v.strip().into_iter().map(|at| match v.seek_thumb(at) {
        Some((picture, _)) => fade::picture(picture)
            .width(Fill)
            .height(len(k::STRIP_H))
            .content_fit(iced::ContentFit::Cover)
            .into(),
        None => container(Space::new())
            .width(Fill)
            .height(len(k::STRIP_H))
            .style(|_| container::Style::default().background(c().track))
            .into(),
    });
    let pictures = container(row(pictures)).padding(Padding {
        top: len(k::OVER),
        left: len(k::HANDLE),
        right: len(k::HANDLE),
        bottom: 0.0,
    });
    let (a, z) = p.window;
    let window = match p.whole {
        true => (0.0, total),
        false => (a as f32, z as f32),
    };
    let ends = Trim::new(window, total, v.position_now() as f32, |t| {
        to(Cut::Touch(t))
    });
    let ends = match p.whole {
        true => ends,
        false => ends.part(p.from as f32, p.to as f32),
    };
    stack![pictures, Element::from(ends)]
        .height(len(k::HEIGHT))
        .into()
}

/// The two times, play, and "Save a copy".
fn foot<'a>(v: &'a Video, s: &'static Strings) -> Row<'a> {
    let whole = v.cut.open.as_ref().is_none_or(|p| p.whole);
    let times = match whole {
        true => Space::new().into(),
        false => {
            let words = !v.narrow();
            dir::row(vec![
                time(v, End::Start, s, words),
                Space::new().width(if words { 10 } else { 0 }).into(),
                time(v, End::Stop, s, words),
            ])
            .spacing(8)
            .align_y(Center)
            .into()
        }
    };
    let open = match v.menu == Some(Menu::Copy) {
        true => Msg::CloseMenu,
        false => Msg::Menu(Menu::Copy),
    };
    let save = container(button::button(
        button::label(s.cv_copy),
        button::Kind::Accent,
        Some(vm(open)),
    ))
    .width(text::width(s.cv_copy, text::size(Role::CONTROL), text::font(Role::CTA)) + 36.0);
    let play = tooltip::tip(
        media::primary_button(play_glyph(v), Some(vm(Msg::PlayPause))),
        match v.playing() {
            true => s.w_pause,
            false => s.w_play,
        },
        iced::widget::tooltip::Position::Top,
    );
    across(times, play, save.into(), FOOT_H)
}

/// An end: its name, its time (a press types it), its key.
fn time<'a>(v: &'a Video, end: End, s: &'static Strings, words: bool) -> Row<'a> {
    let (name, tip, key, at) = match end {
        End::Start => (s.cv_start, s.cv_start_here, "I", v.kept().map(|k| k.0)),
        End::Stop => (s.cv_end, s.cv_end_here, "O", v.kept().map(|k| k.1)),
    };
    let total = v.duration.unwrap_or(0.0) as f32;
    let role = Role::TIMECODE;
    let longest = timecode(total, total);
    let px = text::size(role);
    let wide = longest.chars().count().max(4) as f32 * px * 0.62 + 2.0 * 10.0;
    let typed = v.cut.open.as_ref().and_then(|p| p.typing.as_ref());
    let field: Row<'a> = match typed.filter(|t| t.0 == end) {
        Some((_, typed)) => text_input(&longest, typed)
            .id(FIELD)
            .on_input(|t| to(Cut::Typed(t)))
            .on_submit(to(Cut::Keep))
            .font(text::font(role))
            .size(px)
            .line_height(text::LINE)
            .padding([0.0, 10.0])
            .width(wide)
            .style(|_, _| text_input::Style {
                background: c().track.into(),
                border: Border::default()
                    .rounded(radius::CONTROL)
                    .width(1)
                    .color(c().accent),
                icon: c().text_sub,
                placeholder: c().text_muted,
                value: c().text,
                selection: c().accent_soft,
            })
            .into(),
        None => {
            let words = timecode(at.unwrap_or(0.0) as f32, total);
            let face = raw(container(text::own(role, words)).center(Fill))
                .width(wide)
                .height(TIME_H)
                .padding(0)
                .style(|_, status| {
                    let hot = matches!(status, raw::Status::Hovered | raw::Status::Pressed);
                    raw::Style {
                        background: Some(c().track.into()),
                        text_color: c().text,
                        border: Border::default()
                            .rounded(radius::CONTROL)
                            .width(1)
                            .color(if hot { c().accent } else { c().hover }),
                        ..raw::Style::default()
                    }
                });
            focus::press(face, radius::CONTROL, Some(to(Cut::Type(end)))).into()
        }
    };
    if !words {
        return tooltip::tip(field, tip, iced::widget::tooltip::Position::Top);
    }
    // (the key does what it says: a press on it too)
    let here = raw(text::own(Role::MENU_HINT, key))
        .padding([4.0, 6.0])
        .style(|_, status| {
            let hot = matches!(status, raw::Status::Hovered | raw::Status::Pressed);
            raw::Style {
                text_color: if hot { c().text } else { c().text_sub },
                background: hot.then(|| c().hover.into()),
                border: Border::default().rounded(6),
                ..raw::Style::default()
            }
        });
    let here = focus::press(here, 6.0, Some(to(Cut::Here(end))));
    dir::row(vec![
        text::text(Role::META, name).color(c().text).into(),
        field,
        tooltip::tip(here, tip, iced::widget::tooltip::Position::Top),
    ])
    .spacing(6)
    .align_y(Center)
    .into()
}

const TIME_H: f32 = 32.0;

/// "Save a copy": what it becomes, how big, where it goes.
pub(super) fn sheet<'a>(v: &'a Video, state: &'a State, s: &'static Strings) -> Vec<Row<'a>> {
    let mut rows = Vec::new();
    rows.push(
        dir::row(vec![
            container(text::text(Role::ROW_TITLE, s.cv_copy))
                .width(Fill)
                .align_x(dir::start())
                .into(),
            ft::bare(Action::new(
                Icon::Close,
                s.close,
                "Esc",
                Some(vm(Msg::CloseMenu)),
            )),
        ])
        .align_y(Center)
        .height(38)
        .padding(dir::pad(Padding::ZERO.left(10.0).right(2.0)))
        .into(),
    );
    let (tab, tabs) = (v.cut_tab(), v.cut_tabs());
    if tabs.len() > 1 {
        let names: Vec<(Tab, &str)> = tabs
            .iter()
            .map(|t| {
                let name = match t {
                    Tab::Video => s.sec_video,
                    Tab::Sound => s.p_sound,
                    Tab::Gif => "GIF",
                };
                (*t, name)
            })
            .collect();
        let track = segmented::spread(SHEET_W - 28.0, &names, tab, tab, 1.0, |t| to(Cut::Tab(t)));
        rows.push(container(track).center_x(Fill).padding([4.0, 0.0]).into());
    }
    let chosen = v.cut_choice().0;
    for (i, choice) in v.cut_choices(tab).into_iter().enumerate() {
        rows.push(one(v, i, choice, i == chosen, s));
    }
    let too_long = v.gif_too_long();
    let words = match v.cut_choice().1.kind {
        _ if too_long => Some(s.cv_gif_long),
        // (a copy of the whole film starts where the film does)
        Kind::Same if v.cut.open.as_ref().is_some_and(|p| !p.whole) => Some(s.cv_early),
        _ => None,
    };
    if let Some(words) = words {
        rows.push(Space::new().height(8).into());
        rows.push(note(words));
    }
    if v.cut_subs() {
        let switch = segmented::boolean(s.cv_subs, [s.off, s.on], v.cut.subs, |x| to(Cut::Subs(x)));
        rows.push(control_row(s.cv_subs, container(switch).width(60).into()));
    }
    rows.push(option_list::floating_separator());
    let place = cut::folder(&state.settings).map_or_else(String::new, |d| cut::place_words(&d));
    let role = Role::MENU;
    let change = text::width(
        s.cv_change,
        text::size(Role::CONTROL),
        text::font(Role::CTA),
    ) + 24.0;
    let room = SHEET_W - 28.0 - 26.0 - change - 24.0;
    let change = raw(text::text(Role::CTA, s.cv_change).color(c().accent))
        .padding([5.0, 8.0])
        .style(|_, status| {
            let hot = matches!(status, raw::Status::Hovered | raw::Status::Pressed);
            raw::Style {
                text_color: c().accent,
                background: hot.then(|| c().hover.into()),
                border: Border::default().rounded(radius::CONTROL),
                ..raw::Style::default()
            }
        });
    rows.push(
        dir::row(vec![
            icon(Icon::Folder, 16.0).color(c().text_sub).into(),
            container(text::own(
                role,
                text::cut(&place, text::size(role), text::font(role), room),
            ))
            .width(Fill)
            .align_x(dir::start())
            .into(),
            focus::press(change, radius::CONTROL, Some(to(Cut::Folder))).into(),
        ])
        .spacing(10)
        .align_y(Center)
        .height(38)
        .padding(dir::pad(Padding::ZERO.left(10.0).right(2.0)))
        .into(),
    );
    let busy = v.cut.saving.is_some();
    if busy {
        rows.push(note(s.cv_busy));
    }
    let save = (!busy && !too_long).then(|| to(Cut::Save));
    let save = button::button(button::label(s.sp_save), button::Kind::Accent, save);
    rows.push(container(save).padding([4.0, 6.0]).into());
    rows
}

/// One way to save: its name, what it makes, about how big.
fn one<'a>(v: &Video, i: usize, choice: Choice, on: bool, s: &'static Strings) -> Row<'a> {
    let lines = match choice.lines {
        0 => String::new(),
        4320 => "8K".into(),
        2160 => "4K".into(),
        n => format!("{n}p"),
    };
    let (name, sub): (&str, String) = match choice.kind {
        Kind::Same => {
            let light = match v.light() {
                Range::Hdr10 => " HDR10",
                Range::Hlg => " HLG",
                Range::Standard => "",
            };
            let what = format!("{lines}{light}");
            let sub = match what.trim() {
                "" => "MKV".to_string(),
                what => format!("{what}, MKV"),
            };
            (s.cv_same, sub)
        }
        Kind::Video { .. } if i == 1 => (s.cv_smaller, format!("{lines}, MP4")),
        // (a TV's is not among the choices)
        Kind::Video { .. } | Kind::Tv { .. } => (s.cv_smallest, format!("{lines}, MP4")),
        Kind::Mp3 => ("MP3", s.cv_everywhere.into()),
        Kind::M4a => ("M4A", s.cv_small_file.into()),
        Kind::Gif { width, fps } => (
            if i == 0 { s.so_medium } else { s.cv_small },
            fmt(s.cv_gif_line, &[&width, &fps]),
        ),
    };
    let end = match (choice.kind, choice.bytes) {
        (Kind::Gif { .. }, _) => s.cv_no_sound.to_string(),
        (_, Some(b)) => fmt(s.cv_about, &[&ltr(cut::weight(b))]),
        _ => String::new(),
    };
    let words = column![
        text::text(Role::MENU, name).color(c().text),
        text::own(Role::META, sub).color(c().text_sub),
    ]
    .spacing(1)
    .align_x(dir::start());
    let mark = container(Space::new().width(3).height(20)).style(move |_| {
        let fill = on.then(|| c().accent.into());
        container::Style {
            background: fill,
            border: Border::default().rounded(2),
            ..container::Style::default()
        }
    });
    let content = dir::row(vec![
        mark.into(),
        container(words).width(Fill).align_x(dir::start()).into(),
        text::own(Role::META, end)
            .color(if on { c().text } else { c().text_sub })
            .into(),
    ])
    .spacing(8)
    .align_y(Center);
    let face = raw(container(content).center_y(Fill))
        .width(Fill)
        .height(len(ROW_H))
        .padding([0.0, 10.0])
        .style(move |_, status| {
            let hot = matches!(status, raw::Status::Hovered | raw::Status::Pressed);
            raw::Style {
                background: match (on, hot) {
                    (true, _) => Some(c().accent_soft.into()),
                    (false, true) => Some(c().hover.into()),
                    _ => None,
                },
                border: Border::default().rounded(radius::CONTROL),
                ..raw::Style::default()
            }
        });
    focus::press(face, radius::CONTROL, Some(to(Cut::Pick(i)))).into()
}

/// "Saving 42%", filled as far as it is; a press stops it.
pub(super) fn saving_chip<'a>(v: &Video, s: &'static Strings) -> Option<Row<'a>> {
    let percent = v.cut.saving.as_ref()?.percent;
    let words = fmt(s.cv_saving, &[&percent]);
    let role = Role::CONTROL;
    // (as wide at 7 % as at 77 %: the row does not move)
    let widest = text::width(
        &fmt(s.cv_saving, &[&99]),
        text::size(role),
        text::font(role),
    )
    .ceil();
    let wide = 14.0 + widest + 8.0 + 14.0 + 12.0;
    let done = (wide * f32::from(percent) / 100.0).max(CHIP_H).round();
    let filled = container(Space::new().width(done).height(CHIP_H)).style(move |_| {
        let fill = (percent > 0).then(|| c().accent.scale_alpha(0.35).into());
        container::Style {
            background: fill,
            border: Border::default().rounded(radius::FULL),
            ..container::Style::default()
        }
    });
    let label = dir::row(vec![
        container(text::own(role, words).color(c().text))
            .width(widest + 1.0)
            .align_x(dir::start())
            .into(),
        icon(Icon::Close, 14.0).color(c().text_sub).into(),
    ])
    .spacing(8)
    .align_y(Center);
    let face = stack![
        container(Space::new().width(wide).height(CHIP_H)).style(|_| {
            container::Style::default()
                .background(c().accent_soft)
                .border(Border::default().rounded(radius::FULL))
        }),
        container(filled).width(wide).align_x(dir::start()),
        container(label).center(Fill),
    ]
    .width(wide)
    .height(CHIP_H);
    let press = raw(face).padding(0).style(|_, _| raw::Style::default());
    let press = focus::press(press, CHIP_H / 2.0, Some(to(Cut::Stop)));
    Some(tooltip::tip(
        press,
        s.cv_stop,
        iced::widget::tooltip::Position::Top,
    ))
}
