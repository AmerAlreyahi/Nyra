// SPDX-License-Identifier: GPL-3.0-or-later
//! The controls over a film (owner's approved design, 2026-12-23: `design/canvas/player-v03`):
//! two looks of the same parts, chosen in Settings › Player › Player controls.
//!
//! - **Card** (idea A, the default): a floating glass card, the seek bar over a row with the
//!   volume at the start, play in the middle and four buttons at the end;
//! - **Full width** (idea B): no card, the seek bar as wide as the window over the film's foot.
//!
//! The transport never mirrors (spec §6.2: the timeline is left to right in every language).
use iced::widget::{Space, column, container, mouse_area, stack, text_input};
use iced::{Border, Center, Element, Fill, Padding, mouse};
use lucidra_core::settings_v02::BarStyle;
use lucidra_kit::floating_toolbar::{self as ft, Action};
use lucidra_kit::icon::Icon;
use lucidra_kit::scrubber::{Hover, Scrubber, timecode};
use lucidra_kit::themes::c;
use lucidra_kit::tokens::{Role, player as p};
use lucidra_kit::{chip, chrome, dir, media, slider, text, tooltip};

use super::video::{PAD, TRANSPORT_H};
use crate::app::{Message, State};
use crate::i18n::Strings;
use crate::video::abloop::Action as AbAction;
use crate::video::disc::Act;
use crate::video::{GoTo, Key, Menu, Msg, Video, region};

/// The card: the window less `SIDE` each side, at most `CARD_MAX`, wider on a very wide window
/// (`WIDE_SHARE` of it, up to `CARD_WIDEST`: a long film's seek bar gets the pixels).
const SIDE: f32 = 24.0;
const CARD_MAX: f32 = 1040.0;
const WIDE_SHARE: f32 = 0.62;
const CARD_WIDEST: f32 = 1600.0;
/// The full-width bar's room at the window's sides (its round buttons' glyphs line up with the
/// seek bar's ends).
const WIDE_PAD: f32 = 28.0;
/// Between the buttons of a cluster, and round play.
const GAP: f32 = 4.0;
/// A figure's width in the clock (of its size), and the room at the time field's sides.
const FIGURE_W: f32 = 0.62;
const FIELD_PAD: f32 = 7.0;
/// The volume slider beside its button.
const VOLUME_W: f32 = 112.0;

fn vm(m: Msg) -> Message {
    Message::Video(m)
}

/// The controls' width and their distance from the window's end edge.
pub(super) fn geometry(state: &State) -> (f32, f32) {
    let w = state.window_size.width;
    let bar = match state.settings.player.bar {
        BarStyle::Card => {
            let most = (w * WIDE_SHARE).clamp(CARD_MAX, CARD_WIDEST);
            (w - 2.0 * SIDE).min(most)
        }
        BarStyle::Wide => w,
    };
    (bar, (w - bar) / 2.0)
}

/// The controls in the chosen look; the pointer over them keeps them (`region::CARD`).
pub(super) fn bar<'a>(v: &'a Video, state: &'a State, s: &'static Strings) -> Element<'a, Message> {
    let bar = media::chrome_dark(|| match state.settings.player.bar {
        BarStyle::Card => card(v, state, s),
        BarStyle::Wide => wide(v, state, s),
    });
    mouse_area(bar)
        .on_enter(vm(Msg::Over(region::CARD, true)))
        .on_exit(vm(Msg::Over(region::CARD, false)))
        .into()
}

/// Idea A: the glass card.
fn card<'a>(v: &'a Video, state: &'a State, s: &'static Strings) -> Element<'a, Message> {
    let mut start = vec![volume(state, s, !v.narrow())];
    start.extend(loop_chips(v, s));
    start.extend(top_chip(v, s));
    start.extend(super::video_cut::saving_chip(v, s));
    start.extend(super::video_record::chip(v, s));
    let row = dir::row(vec![
        container(cluster(start))
            .width(Fill)
            .align_x(dir::start())
            .into(),
        transport(v, s),
        container(end(v, state, s))
            .width(Fill)
            .align_x(dir::end())
            .into(),
    ])
    .align_y(Center)
    .height(TRANSPORT_H)
    .width(Fill);
    let seek = scrubber(v, PAD[0] + 14.0)
        .remaining(true)
        .end(v.rec.live.then_some(s.lk_live))
        .start(go_to(v, s, false))
        .full();
    chrome::surface(
        container(column![seek, row].width(Fill))
            .padding(Padding {
                top: PAD[0],
                right: PAD[1],
                bottom: PAD[2],
                left: PAD[1],
            })
            .width(Fill),
    )
}

/// Idea B: over the film's foot (the scrim under it is the Player's own).
fn wide<'a>(v: &'a Video, state: &'a State, s: &'static Strings) -> Element<'a, Message> {
    // (the clock and the transport read left to right in every language)
    let left: Element<'a, Message> = {
        let _ltr = dir::scope(false);
        let mut items = vec![play_plain(v, s), jump(v, s, false), jump(v, s, true)];
        items.push(next(v, s));
        items.push(volume(state, s, !v.narrow()));
        // (the field Ctrl+T opens has its place in a narrow window too)
        if !v.narrow() || v.goto.is_some() {
            items.push(go_to(v, s, true));
        }
        cluster(items)
    };
    let mut right = loop_chips(v, s);
    right.extend(top_chip(v, s));
    right.extend(super::video_cut::saving_chip(v, s));
    right.extend(super::video_record::chip(v, s));
    right.push(end(v, state, s));
    let row = {
        let _ltr = dir::scope(false);
        dir::row(vec![left, Space::new().width(Fill).into(), cluster(right)])
            .align_y(Center)
            .height(TRANSPORT_H)
            .width(Fill)
    };
    let seek = container(scrubber(v, PAD[0]).alone())
        .center_y(p::ROW)
        .padding([0.0, 10.0]);
    container(column![seek, row].width(Fill))
        .padding(Padding {
            top: PAD[0],
            right: WIDE_PAD - 10.0,
            bottom: PAD[2],
            left: WIDE_PAD - 10.0,
        })
        .width(Fill)
        .into()
}

fn cluster<'a>(items: Vec<Element<'a, Message>>) -> Element<'a, Message> {
    dir::row(items).spacing(GAP).align_y(Center).into()
}

fn act<'a>(icon: Icon, label: &'a str, keys: &'a str, on: Option<Msg>) -> Action<'a, Message> {
    Action::new(icon, label, keys, on.map(vm))
}

pub(super) fn play_glyph(v: &Video) -> Icon {
    match (v.ended, v.playing()) {
        (true, _) => Icon::RotateCcw,
        (false, true) => Icon::Pause,
        (false, false) => Icon::Play,
    }
}

/// Play in the full-width bar: a plain glyph like its neighbours.
fn play_plain<'a>(v: &Video, _: &'static Strings) -> Element<'a, Message> {
    ft::large(act(
        play_glyph(v),
        "",
        "Space",
        v.playable().then_some(Msg::PlayPause),
    ))
}

fn jump<'a>(v: &Video, s: &'static Strings, forward: bool) -> Element<'a, Message> {
    let (label, keys) = match forward {
        true => (s.p_forward_10, "L"),
        false => (s.p_back_10, "J"),
    };
    let msg = v.playable().then(|| vm(Msg::Key(Key::Jump { forward })));
    ft::jump(forward, crate::video::JUMP_SECS, label, keys, msg)
}

fn next<'a>(v: &Video, s: &'static Strings) -> Element<'a, Message> {
    let on = v.list.next().map(|_| Msg::Step(true));
    ft::large(act(Icon::SkipForward, s.p_next_video, "N", on))
}

/// The card's transport: previous video, back 10 s, play, forward 10 s, next video. Previous and
/// next dim at the ends of the folder (AC-NV-1); narrow, the two go (N and Shift+N stay).
fn transport<'a>(v: &Video, s: &'static Strings) -> Element<'a, Message> {
    let _ltr = dir::scope(false);
    let play = container(media::primary_button(
        play_glyph(v),
        v.playable().then_some(vm(Msg::PlayPause)),
    ))
    .padding([0.0, 4.0]);
    let mut items = vec![jump(v, s, false), play.into(), jump(v, s, true)];
    if !v.narrow() {
        let on = v.list.previous().map(|_| Msg::Step(false));
        items.insert(0, ft::large(act(Icon::SkipBack, s.p_prev_video, "P", on)));
        items.push(next(v, s));
    }
    cluster(items)
}

/// Where the film is: "0:41:07" before the card's seek bar, "0:41:07 / 1:48:02" in the full-width
/// bar (`total`). A press makes it a field for the time to go to (AC-PF-17).
fn go_to<'a>(v: &Video, s: &'static Strings, total: bool) -> Element<'a, Message> {
    let d = v.duration.unwrap_or(0.0) as f32;
    let at = |t: f32| match d > 0.0 {
        true => timecode(t, d),
        false => "--:--".to_string(),
    };
    if let Some(typed) = &v.goto {
        let field = time_field(typed, &at(d));
        return match total {
            true => dir::row(vec![
                field,
                text::own(Role::TIMECODE, format!("/ {}", at(d)))
                    .color(c().text)
                    .into(),
            ])
            .spacing(6)
            .padding([0.0, 10.0])
            .align_y(Center)
            .into(),
            false => field,
        };
    }
    let (words, colour) = match total {
        true if v.rec.live => (
            format!("{} / {}", at(v.position as f32), s.lk_live),
            c().text,
        ),
        true => (format!("{} / {}", at(v.position as f32), at(d)), c().text),
        false => (at(v.position as f32), c().text_sub),
    };
    let clock = text::own(Role::TIMECODE, words).color(colour);
    let clock = container(clock).padding([0.0, if total { 10.0 } else { 0.0 }]);
    if d <= 0.0 {
        return clock.into();
    }
    let face = mouse_area(clock)
        .on_press(vm(Msg::GoTo(GoTo::Open)))
        .interaction(mouse::Interaction::Text);
    tooltip::hint(
        face,
        s.p_go_to,
        tooltip::Why::Keys("Ctrl+T"),
        iced::widget::tooltip::Position::Top,
    )
}

/// The clock while a time is typed: as wide as the film's longest time.
fn time_field<'a>(typed: &str, longest: &str) -> Element<'a, Message> {
    let role = Role::TIMECODE;
    let px = text::size(role);
    let wide = longest.chars().count().max(4) as f32 * px * FIGURE_W + 2.0 * FIELD_PAD;
    text_input(longest, typed)
        .id(crate::video::goto::FIELD)
        .on_input(|t| vm(Msg::GoTo(GoTo::Typed(t))))
        .on_submit(vm(Msg::GoTo(GoTo::Go)))
        .font(text::font(role))
        .size(px)
        .line_height(text::LINE)
        .padding([2.0, FIELD_PAD])
        .width(wide)
        .style(|_, _| text_input::Style {
            background: c().track.into(),
            border: Border::default().rounded(6).width(1).color(c().accent),
            icon: c().text_sub,
            placeholder: c().text_muted,
            value: c().text,
            selection: c().accent_soft,
        })
        .into()
}

/// The mute button, and the slider beside it when `slide`: 100 % in its middle, marked, and as loud
/// again beyond it (AC-PF-7).
pub(super) fn volume<'a>(state: &State, s: &'static Strings, slide: bool) -> Element<'a, Message> {
    let v = &state.video;
    let (percent, muted) = v.volume(&state.settings.player);
    let glyph = match (muted, percent) {
        (true, _) | (_, 0) => Icon::VolumeX,
        _ => Icon::Volume2,
    };
    // (some TVs leave their volume to their own remote)
    let mute = v.volume_moves().then_some(Msg::Mute);
    let mut items = vec![ft::large(act(glyph, s.w_mute, "M", mute))];
    if slide && v.volume_moves() {
        let now = if muted { 0 } else { percent };
        let top = v.volume_top();
        let mark = container(Space::new().width(2).height(12))
            .style(|_| container::Style::default().background(c().text_sub));
        let line = slider::bright(0..=top, now, VOLUME_W, |x| vm(Msg::Volume(near_full(x))));
        let line = match top > 100 {
            true => stack![line, container(mark).center_x(VOLUME_W).center_y(Fill)],
            false => stack![line],
        };
        items.push(line.width(VOLUME_W).into());
    }
    cluster(items)
}

/// A drag that comes near 100 % means 100 %.
fn near_full(x: u8) -> u8 {
    match x.abs_diff(100) <= 4 {
        true => 100,
        false => x,
    }
}

/// The end cluster of both looks: subtitles, playback settings, Up next (narrow: in the
/// settings menu), full screen.
fn end<'a>(v: &Video, state: &'a State, s: &'static Strings) -> Element<'a, Message> {
    let subs = v.subtitles_on();
    let cc = match subs {
        true => Icon::Captions,
        false => Icon::CaptionsOff,
    };
    let full = match v.fullscreen {
        true => (Icon::ExitFullscreen, s.p_exit_fullscreen),
        false => (Icon::Fullscreen, s.p_fullscreen),
    };
    // (a page behind a menu's row is still that menu)
    let open = |menu| v.menu.map(Menu::root) == Some(menu);
    let mut items = vec![
        ft::large(
            act(cc, s.p_subtitles, "", Some(Msg::Menu(Menu::Subtitles)))
                .on(subs)
                .chosen(open(Menu::Subtitles)),
        ),
        ft::large(
            act(
                Icon::SlidersHorizontal,
                s.sec_playback,
                "",
                Some(Msg::Menu(Menu::More)),
            )
            .chosen(open(Menu::More)),
        ),
    ];
    if !v.narrow()
        && let Some(record) = super::video_record::button(v, s)
    {
        items.insert(0, record);
    }
    items.splice(0..0, super::video_cast::button(v, s));
    if !v.narrow() && v.disc.menu {
        let menu = act(Icon::Disc, s.d_menu, "G", Some(Msg::Disc(Act::Menu)));
        items.insert(0, ft::large(menu.on(v.disc.in_menu)));
    }
    if !v.narrow() {
        items.push(ft::large(
            Action::new(
                Icon::ListVideo,
                s.up_next,
                "",
                Some(Message::Current(crate::current::Msg::Panel)),
            )
            .on(state.settings.player.panel),
        ));
    }
    items.push(ft::large(act(full.0, full.1, "F", Some(Msg::Fullscreen))));
    cluster(items)
}

/// The seek bar: the film's length, place and chapters; a click, a drag and the wheel seek
/// (AC-VIDEO-4). `lift`: from the rail's middle to the controls' top edge (the preview clears it).
fn scrubber<'a>(v: &Video, lift: f32) -> Scrubber<'a, Message> {
    let d = match (v.failure.is_some(), v.duration) {
        (false, Some(d)) => d as f32,
        _ => 0.0,
    };
    let mut sc = Scrubber::new(d, v.position as f32)
        .handle(true)
        .bright()
        .chapters(v.chapters.iter().map(|ch| ch.0))
        .flags(v.marks.list.iter().map(|m| m.at as f32))
        .dragging(v.scrubbing)
        .lift(lift + p::PREVIEW_GAP)
        .on_seek(|t| vm(Msg::Seek(t)))
        .on_release(|t| vm(Msg::SeekDone(t)))
        .on_hover(|t| vm(Msg::Hover(t)));
    if let Some((a, b)) = v.abloop.span_f32() {
        sc = sc.ab_span(a, b);
    }
    if let Some(at) = v.hover {
        // (the picture of the hovered slot, else the nearest made, else the timecode alone)
        sc = sc.hover(Hover {
            at,
            // (on a flag: the bookmark's name)
            chapter: match v.marks.flagged(at) {
                Some(m) if !m.name.is_empty() => Some(m.name.clone()),
                Some(_) => Some(crate::i18n::s().p_mark.to_string()),
                None => v.chapter_at(at).map(str::to_string),
            },
            thumb: v.seek_thumb(at),
        });
    }
    sc
}

/// One clickable status chip (`A–B`, `A…`, `Loop`) built on the kit's `chip::ab_chip`.
pub(super) fn status_chip<'a>(label: &'a str, tip: &'a str, msg: Msg) -> Element<'a, Message> {
    let face = mouse_area(chip::ab_chip(label))
        .on_press(vm(msg))
        .interaction(mouse::Interaction::Pointer);
    tooltip::tip(face, tip, iced::widget::tooltip::Position::Top)
}

/// "On top" while the window is kept above the others; a press ends it (AC-PF-18).
fn top_chip<'a>(v: &Video, s: &'static Strings) -> Option<Element<'a, Message>> {
    (v.on_top).then(|| status_chip(s.p_on_top_chip, s.p_on_top, Msg::OnTop))
}

/// The active A-B and file-loop chips for `v` (shared by the controls and the floating player so
/// both read the one `Video::abloop` state, AC-AB-2..4).
pub(super) fn loop_chips<'a>(v: &Video, s: &'static Strings) -> Vec<Element<'a, Message>> {
    let mut out = Vec::new();
    if v.abloop.has_ab() {
        let label = match v.abloop.active() {
            true => "A–B",
            false => "A…",
        };
        out.push(status_chip(
            label,
            s.p_ab_clear,
            Msg::AbLoop(AbAction::ClearAb),
        ));
    }
    if v.abloop.loop_file {
        out.push(status_chip(
            s.p_loop_chip,
            s.p_loop_video,
            Msg::AbLoop(AbAction::ToggleLoop),
        ));
    }
    out
}
