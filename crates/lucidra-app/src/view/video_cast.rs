// SPDX-License-Identifier: GPL-3.0-or-later
//! The film on a TV, as seen (docs/specs/cast.md; owner's approved design, 2027-01-01): the page that lists the
//! TVs, the stage while one plays the film, the lit button in the bar, and the TV's notes.
use iced::widget::{Space, button as raw, column, container, row, stack};
use iced::{Border, Center, Element, Fill, Padding};
use lucidra_kit::float_player as fp;
use lucidra_kit::icon::{Icon, icon};
use lucidra_kit::option_list;
use lucidra_kit::scale::{half, len};
use lucidra_kit::scrubber::timecode;
use lucidra_kit::themes::c;
use lucidra_kit::tokens::{Role, media as m, player as p, radius};
use lucidra_kit::{button, chrome, dir, focus, glass, media, text, tooltip};
use lucidra_sources::cast::Tv;

use super::video::{CARD_H, EDGE, TOP_ROOM};
use super::video_menus::{MENU_W, head, note};
use crate::app::{Message, State};
use crate::cast::Over;
use crate::fades::{Fades, faded};
use crate::i18n::{self, Strings};
use crate::video::cast::Note;
use crate::video::{Cast, Menu, Msg, Video};

const ROW_H: f32 = 56.0;
/// The round sign on the stage, and the sign in it.
const DISC: f32 = 72.0;
const SIGN: f32 = 32.0;
/// A note's words are broken past this.
const NOTE_W: f32 = 380.0;

fn to(msg: Cast) -> Message {
    Message::Video(Msg::Cast(msg))
}

/// The page: the TV in use, then those that answered, and whether it still looks.
pub(super) fn page<'a>(v: &'a Video, s: &'static Strings) -> Vec<Element<'a, Message>> {
    let mut rows = vec![head(Menu::Cast, s.tv_cast, None)];
    let now = v.cast.tv();
    let found = v.cast.found.as_deref();
    let others = (found.unwrap_or_default().iter()).filter(|tv| now.is_none_or(|n| n.id != tv.id));
    let before = rows.len();
    rows.extend(now.map(|tv| one(tv, true)));
    rows.extend(others.map(|tv| one(tv, false)));
    let none = rows.len() == before && found.is_some();
    if none {
        let title = container(text::text(Role::ROW_TITLE, s.tv_none))
            .width(Fill)
            .align_x(dir::start())
            .padding([6.0, 10.0]);
        rows.push(title.into());
        rows.push(note(s.tv_none_d));
    }
    rows.push(option_list::floating_separator());
    rows.push(Space::new().height(4).into());
    rows.push(note(match none {
        true => s.tv_again,
        false => s.tv_looking,
    }));
    rows
}

fn one<'a>(tv: &'a Tv, now: bool) -> Element<'a, Message> {
    let room = len(MENU_W) - len(86.0);
    let line = |role, words: &str| {
        let words = text::cut(words, text::size(role), text::font(role), room);
        text::own(role, words)
    };
    let mut words = column![line(Role::MENU, &tv.name).color(c().text)]
        .spacing(1)
        .align_x(dir::start());
    if !tv.model.is_empty() {
        words = words.push(line(Role::META, &tv.model).color(c().text_sub));
    }
    let sign = icon(Icon::Tv, 20.0).color(if now { c().accent } else { c().text });
    let content = dir::row(vec![
        sign.into(),
        container(words).width(Fill).align_x(dir::start()).into(),
    ])
    .spacing(14)
    .align_y(Center);
    let face = raw(container(content).center_y(Fill))
        .width(Fill)
        .height(len(ROW_H))
        .padding([0.0, 12.0])
        .style(move |_, status| {
            let hot = matches!(status, raw::Status::Hovered | raw::Status::Pressed);
            raw::Style {
                background: (now || hot).then(|| c().hover.into()),
                border: Border::default().rounded(half(radius::TRACK)),
                ..raw::Style::default()
            }
        });
    focus::press(face, half(radius::TRACK), Some(to(Cast::To(tv.clone())))).into()
}

/// The bar's lit button, while a TV plays the film: where it is stopped or moved.
pub(super) fn button<'a>(v: &Video, s: &'static Strings) -> Option<Element<'a, Message>> {
    v.cast.tv()?;
    let corner = p::BUTTON / 2.0;
    let face = raw(container(icon(Icon::Cast, 20.0).color(c().accent)).center(Fill))
        .width(p::BUTTON)
        .height(p::BUTTON)
        .padding(0)
        .style(move |_, status| {
            let hot = matches!(status, raw::Status::Hovered | raw::Status::Pressed);
            let more = if hot { 1.4 } else { 1.0 };
            raw::Style {
                background: Some(c().accent_soft.scale_alpha(more).into()),
                border: Border::default().rounded(corner),
                ..raw::Style::default()
            }
        });
    let open = Message::Video(Msg::Menu(Menu::Cast));
    Some(tooltip::hint(
        focus::press(face, corner, Some(open)),
        s.tv_cast,
        tooltip::Why::Keys(""),
        iced::widget::tooltip::Position::Top,
    ))
}

/// The stage is drawn now: coming, there, or leaving.
pub(super) fn alpha(state: &State) -> f32 {
    Fades::alpha(&state.fades.cast, state.video.cast.active())
}

/// What stands in the film's place while a TV plays it: its picture out of focus.
pub(super) fn ground<'a>(state: &'a State) -> Element<'a, Message> {
    faded(alpha(state), || {
        let dark = container(Space::new().width(Fill).height(Fill)).style(|_| {
            container::Style::default().background(lucidra_kit::fade::apply(m::STAGE_VIDEO))
        });
        let picture = |handle: &Option<_>| match handle {
            Some(handle) => glass::covered(Clone::clone(handle), m::STAGE_VIDEO, 0.0),
            None => Space::new().into(),
        };
        let notes = &state.notes.cast;
        let picture = match lucidra_kit::motion::Moving::moving(notes, state.now) {
            true => notes.view(state.now, picture),
            false => picture(&state.video.cast.back().cloned()),
        };
        stack![dark, picture].width(Fill).height(Fill).into()
    })
}

/// The floating player's picture of a film that plays on a TV.
pub(super) fn small<'a>(v: &Video) -> Element<'a, Message> {
    let ground: Element<'a, Message> = match v.cast.back() {
        // (it covers the card: a soft picture of another shape would leave a strip beside it)
        Some(h) => glass::covered(h.clone(), iced::Color::BLACK, fp::picture_radius()),
        None => Space::new().into(),
    };
    let sign = media::chrome_dark(|| icon(Icon::Cast, SIGN).color(c().accent).into());
    stack![ground, container(sign).center(Fill)].into()
}

/// "Playing on Living room TV", and the way back.
pub(super) fn stage<'a>(state: &'a State, s: &'static Strings) -> Element<'a, Message> {
    let v = &state.video;
    faded(alpha(state), || {
        media::chrome_dark(|| {
            let (name, ready) = v.cast.stage();
            let sign: Element<'a, Message> = match v.loading(state.now) {
                true => super::video::waits(state),
                false => container(icon(Icon::Cast, SIGN).color(c().accent))
                    .center(len(DISC))
                    .style(|_| {
                        container::Style::default()
                            .background(lucidra_kit::fade::apply(c().accent_soft))
                            .border(Border::default().rounded(radius::FULL))
                    })
                    .into(),
            };
            let words = match ready {
                true => s.tv_on,
                false => s.tv_to,
            };
            // (a name can be any length and any script: cut, and isolated in the sentence)
            let room = (state.window_size.width - 2.0 * len(48.0)).clamp(160.0, len(640.0));
            let role = Role::PAGE_HEAD;
            let (px, font) = (text::size(role), text::font(role));
            let rest = text::width(&i18n::fmt(words, &[&""]), px, font);
            let name = text::cut(name, px, font, room - rest);
            let name = format!("\u{2068}{name}\u{2069}");
            let mut lines = column![sign, Space::new().height(18)]
                .spacing(6)
                .align_x(Center);
            lines = lines.push(text::own(role, i18n::fmt(words, &[&name])).color(c().text));
            for line in text::broken(Role::NOTE, s.tv_buttons, room) {
                lines = lines.push(text::own(Role::NOTE, line).color(c().text_sub));
            }
            lines = lines.push(Space::new().height(12));
            let stop = container(button::label(s.tv_stop).color(c().text)).padding([8.0, 14.0]);
            let stop = button::button(stop, button::Kind::Quiet, Some(to(Cast::Stop)));
            lines = lines.push(chrome::surface(container(stop)));
            container(lines)
                .center(Fill)
                .padding(Padding::ZERO.bottom(EDGE + CARD_H).top(TOP_ROOM))
                .into()
        })
    })
}

/// The TV's note: a pill at the top with one way on.
pub(super) fn noted<'a>(state: &'a State, s: &'static Strings) -> Element<'a, Message> {
    let v = &state.video;
    crate::notes::drawn(&state.notes.tv, v.tv_note(), state.now, |n| {
        let total = v.duration.unwrap_or(0.0) as f32;
        let (title, under, act, msg) = match n {
            Note::Converting => (
                s.tv_making,
                s.tv_making_d.to_string(),
                s.tv_ok,
                Cast::Understood,
            ),
            Note::Over(why, at) => {
                let title = match why {
                    Over::Gone => s.tv_gone,
                    Over::Taken => s.tv_taken,
                    Over::Refused => s.tv_refused,
                    Over::Unreachable => s.tv_unreachable,
                    Over::Broken => s.tv_broken,
                };
                let under = match why {
                    Over::Unreachable => s.tv_unreachable_d.to_string(),
                    _ => {
                        let at = super::activity::words::ltr(timecode(*at as f32, total));
                        i18n::fmt(s.tv_kept, &[&at])
                    }
                };
                (title, under, s.tv_here, Cast::Here)
            }
        };
        pill(state, title, &under, act, to(msg))
    })
}

fn pill<'a>(
    state: &State,
    title: &'a str,
    under: &str,
    act: &'a str,
    msg: Message,
) -> Element<'a, Message> {
    let room = (state.window_size.width - len(240.0)).clamp(120.0, len(NOTE_W));
    let note = media::chrome_dark(|| {
        let mut words = column![].spacing(2).align_x(dir::start());
        for line in text::broken(Role::ROW_TITLE, title, room) {
            words = words.push(text::own(Role::ROW_TITLE, line).color(c().text));
        }
        for line in text::broken(Role::META, under, room) {
            words = words.push(text::own(Role::META, line).color(c().text_sub));
        }
        let press = button::button(button::label(act), button::Kind::Elevated, Some(msg));
        chrome::surface(
            container(
                dir::row(vec![
                    icon(Icon::Cast, 20.0).color(c().accent).into(),
                    words.into(),
                    press,
                ])
                .spacing(14)
                .align_y(Center),
            )
            .padding(dir::pad(Padding {
                top: 10.0,
                right: 12.0,
                bottom: 10.0,
                left: 18.0,
            })),
        )
    });
    container(row![note])
        .width(Fill)
        .height(Fill)
        .center_x(Fill)
        .align_top(Fill)
        .padding(Padding::ZERO.top(TOP_ROOM))
        .into()
}
