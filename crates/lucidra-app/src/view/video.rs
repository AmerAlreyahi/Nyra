// SPDX-License-Identifier: GPL-3.0-or-later
//! The video Player's window (docs/specs/video-player.md; kit renders `design/screens/player-*`,
//! drawn by `crates/lucidra-design/src/screens/player/{chrome,video}.rs`, whose layout this
//! follows piece by piece): the film on the black stage (`surface::Surface`), and over it, while
//! the chrome shows, the scrims, the top bar (back, the window buttons) and the controls card
//! (scrubber row 32 + transport row 56), the menus that open upward from it, the resume card,
//! the error card and the Player's shortcut sheet. The chrome is dark in both themes (design spec
//! §9.4). Pure: a function of `State`.
use iced::widget::{Space, column, container, mouse_area, shader, stack};
use iced::{Center, Element, Fill, Length, Padding, mouse};
use lucidra_kit::error_card::{ErrorCard, Words, error_card};
use lucidra_kit::floating_toolbar::{self as ft, Action};
use lucidra_kit::header::{Caption, Event as Chrome};
use lucidra_kit::icon::Icon;
use lucidra_kit::media::{self, Stage};
use lucidra_kit::scrubber::{Hover, Scrubber, timecode};
use lucidra_kit::themes::c;
use lucidra_kit::tokens::{Role, media as m, size};
use lucidra_kit::{
    button, chip, chrome, dir, glass, keycap, modal, option_list, slider, text, tooltip,
};
use lucidra_player::{TrackKind, VideoSize};

use super::surface::Surface;
use crate::app::{Message, State};
use crate::fades::{Fades, chrome as ride, faded};
use crate::i18n::{self, Strings};
use crate::video::abloop::Action as AbAction;
use crate::video::{Failure, Menu, Msg, SPEEDS, Video, region};
use lucidra_kit::anim::Edge;

/// Controls card: width = window − 2 × 24, at most 1200; 16 above the bottom edge.
const CARD_MAX: f32 = 1200.0;
const CARD_SIDE: f32 = 24.0;
/// From the window's bottom edge: the chrome's one inset (`viewer::EDGE`, 2026-12-07).
const EDGE: f32 = lucidra_kit::tokens::viewer::EDGE;
/// Card padding [top, side, bottom] and its rows (32 scrubber, 56 transport): 96 tall.
pub(super) const PAD: [f32; 3] = [8.0, 16.0, 0.0];
pub(super) const TRANSPORT_H: f32 = 56.0;
pub(super) const CARD_H: f32 = 96.0;
/// Room a menu leaves over itself: the top bar and a gap (design `player`).
const TOP_ROOM: f32 = lucidra_kit::tokens::viewer::TOP_BAR + MENU_GAP;
/// Between the buttons of a cluster.
const GAP: f32 = 2.0;
/// The volume slider beside its button.
const VOLUME_W: f32 = 72.0;
/// Between the card and a menu that opens above it.
const MENU_GAP: f32 = 8.0;
/// The resume card's and the error card's widths (design `player/resume`, `player/error`).
const RESUME_W: f32 = 400.0;
const ERROR_W: f32 = 420.0;
/// The Player's shortcut sheet (design `player/shortcuts`).
const SHEET_W: f32 = 760.0;

fn vm(m: Msg) -> Message {
    Message::Video(m)
}

/// The whole Player window.
pub fn view<'a>(state: &'a State, s: &'static Strings) -> Element<'a, Message> {
    let v = &state.video;
    let chrome = v.chrome || v.failure.is_some();
    // (it fades out when it hides and in when it comes back: CHROME_OUT / CHROME_IN)
    let alpha = Fades::alpha(&state.fades.video, chrome);
    let cpu = super::surface::cpu_renderer();
    let picture: Element<'a, Message> = match (&v.still, &v.frames) {
        // goldens: the still, letterboxed like the surface
        (Some(handle), _) => glass::contained(handle.clone(), m::STAGE_VIDEO),
        // the CPU renderer has no shader: the newest frame as an image (breaker 5); the surface
        // stays under it (it draws nothing there, but a GPU that shows up later is noticed)
        (None, Some(frames)) if cpu && v.failure.is_none() => stack![
            shader(Surface {
                frames: frames.clone(),
            })
            .width(Fill)
            .height(Fill),
            match &v.cpu_frame {
                Some(handle) => media::contain(handle.clone()),
                None => Space::new().into(),
            }
        ]
        .into(),
        (None, Some(frames)) if v.failure.is_none() => shader(Surface {
            frames: frames.clone(),
        })
        .width(Fill)
        .height(Fill)
        .into(),
        _ => Space::new().into(),
    };
    let stage = media::stage(Stage::Video, picture);
    // the stage takes presses (double: fullscreen) and hides the pointer with the chrome
    let stage: Element<'a, Message> = mouse_area(stage)
        .on_press(vm(Msg::StagePress))
        .interaction(match chrome {
            true => mouse::Interaction::None,
            false => mouse::Interaction::Hidden,
        })
        .into();
    // (flow 7 §3.1: the picture's menu; the film keeps playing while it is open)
    let stage = lucidra_kit::context_menu::area(stage, false, |at, key| {
        Message::Ctx(crate::context::Msg::Open(
            crate::context::Place::VideoStage,
            at,
            key,
        ))
    });
    let menu = super::context::layer(state, lucidra_kit::context_menu::Face::Glass, s);
    if alpha <= 0.0 {
        // (a menu shows the chrome; the stage alone has no glass to draw it on)
        return match menu {
            Some(menu) => glass::scope(stack![stage, menu].width(Fill).height(Fill)),
            None => stage,
        };
    }
    // (the scrims fade with the chrome, the picture under them does not)
    let mut layers = stack![
        stage,
        faded(alpha, || media::scrims(
            Space::new().width(Fill).height(Fill),
            true,
            true
        )),
        ride(alpha, Edge::Top, || container(top_bar(state, s))
            .align_top(Fill)
            .into()),
        ride(alpha, Edge::Bottom, || bottom_of(state, card(v, state, s))),
        // (the zoom pill: a plain fade, hidden with the chrome, AC-VZ-3)
        faded(alpha * Fades::alpha(&state.fades.zoom, v.zoomed()), || {
            zoom_pill(v, s)
        }),
    ]
    .width(Fill)
    .height(Fill);
    // the Up next / Info panel floats over the picture at the end side (AC-FP-8)
    if state.settings.player.panel || state.fades.panel.visible() {
        layers = layers.push(media::chrome_dark(|| super::current::panel_layer(state, s)));
    }
    // (the menu and the card are always a layer, an empty space at rest: each grows in and
    // leaves as a copy, and the stack keeps its shape, AC-ML-5)
    layers = layers.push(crate::notes::drawn(
        &state.notes.video_menu,
        v.menu.filter(|_| v.covers()),
        state.now,
        |m| menu_layer(*m, v, state, s),
    ));
    layers = layers.push(crate::notes::drawn(
        &state.notes.video_card,
        crate::notes::Card::of(v),
        state.now,
        |card| match card {
            crate::notes::Card::Failure(f) => container(error(f, v, s)).center(Fill).into(),
            crate::notes::Card::Resume(at) => container(resume(state, s, *at)).center(Fill).into(),
        },
    ));
    // the Up next card at a film's end, bottom end above the bar; it fades with the `next` fader
    // (AC-NV-2; no motion but opacity)
    if let Some(card) = super::film_list::next_card(state, s) {
        layers = layers.push(next_layer(state, card));
    }
    if let Some(menu) = menu {
        layers = layers.push(menu);
    }
    layers = layers.push(volume_note(state, s));
    // (one frame of glass per draw: the video surface registers what lies behind the chrome)
    glass::scope(layers)
}

/// The Up next card where it belongs: the bottom end, `MENU_GAP` above the bar, in the bar's
/// own end edge; faded by the `next` fader.
fn next_layer<'a>(state: &'a State, card: Element<'a, Message>) -> Element<'a, Message> {
    let alpha = Fades::alpha(&state.fades.next, state.video.next_card.is_some());
    faded(alpha, move || {
        let (_, gap) = geometry(state);
        container(card)
            .width(Fill)
            .height(Fill)
            .align_x(dir::end())
            .align_bottom(Fill)
            .padding(dir::pad(Padding {
                bottom: EDGE + CARD_H + MENU_GAP,
                right: gap,
                ..Padding::ZERO
            }))
            .into()
    })
}

/// The volume indicator the wheel shows for a moment (AC-UXF-5); it rises in and fades out as a
/// copy (AC-ML-5).
fn volume_note<'a>(state: &'a State, s: &'static Strings) -> Element<'a, Message> {
    let p = &state.settings.player;
    let now_volume = crate::notes::Volume {
        silent: p.muted || p.volume() == 0,
        percent: p.volume(),
    };
    crate::notes::drawn(
        &state.notes.volume,
        state.video.volume_note.map(|_| now_volume),
        state.now,
        |v| {
            let words = match v.silent {
                true => s.v_muted.to_string(),
                false => i18n::fmt(s.v_volume_n, &[&v.percent]),
            };
            container(chrome::text_bar(
                text::own(Role::ROW_TITLE, words).color(c().text),
            ))
            .width(Fill)
            .height(Fill)
            .center_x(Fill)
            .align_top(Fill)
            .padding(Padding::ZERO.top(NOTE_DROP))
            .into()
        },
    )
}

/// "Zoom 150 % · Z to exit", top centre under the top bar, on the chrome's glass.
fn zoom_pill<'a>(v: &Video, s: &'static Strings) -> Element<'a, Message> {
    let words = i18n::fmt(s.p_zoom_pill, &[&v.zoom.percent()]);
    container(chrome::text_bar(
        text::own(Role::ROW_TITLE, words).color(c().text),
    ))
    .width(Fill)
    .height(Fill)
    .center_x(Fill)
    .align_top(Fill)
    .padding(Padding::ZERO.top(TOP_ROOM))
    .into()
}

/// The volume indicator's distance from the window's top.
const NOTE_DROP: f32 = 96.0;

/// The top bar: back at the start, the window buttons at the end, on glass (no text on the
/// scrim); its free space drags the window (ADR 0009). macOS keeps its own traffic lights.
fn top_bar<'a>(state: &'a State, s: &'static Strings) -> Element<'a, Message> {
    let maximised = state.settings.window.maximized;
    let bar = media::chrome_dark(move || {
        let mut start: Vec<Element<'a, Message>> = Vec::new();
        if cfg!(target_os = "macos") {
            start.push(Space::new().width(super::TRAFFIC_LIGHTS_W - 12.0).into());
        }
        // (back collapses the film into the floating player's card, AC-FP-9; × stops it)
        start.push(ft::glass(Action::new(
            Icon::Back.directed(),
            s.fp_collapse,
            "Esc",
            Some(vm(Msg::Collapse)),
        )));
        let end: Vec<Element<'a, Message>> = match cfg!(target_os = "macos") {
            true => Vec::new(),
            false => vec![ft::captions(
                [
                    s.minimise,
                    if maximised { s.restore } else { s.maximise },
                    s.close_window,
                ],
                [
                    Some(Message::Chrome(Chrome::Caption(Caption::Minimise))),
                    Some(Message::Chrome(Chrome::Caption(Caption::Maximise))),
                    Some(Message::Chrome(Chrome::Caption(Caption::Close))),
                ],
            )],
        };
        ft::top_bar(start, end)
    });
    mouse_area(bar)
        .on_press(Message::Chrome(Chrome::Caption(Caption::Drag)))
        .on_enter(vm(Msg::Over(region::TOP, true)))
        .on_exit(vm(Msg::Over(region::TOP, false)))
        .into()
}

fn act<'a>(icon: Icon, label: &'a str, keys: &'a str, on: Option<Msg>) -> Action<'a, Message> {
    Action::new(icon, label, keys, on.map(vm))
}

/// The transport cluster: previous video, back 10 s, play / pause, forward 10 s, next video. Its
/// order and glyphs never mirror (spec §6.2): laid out left to right in both directions. Previous
/// and next dim at the ends of the folder (AC-NV-1: no repeat).
fn transport<'a>(v: &Video, s: &'static Strings) -> Element<'a, Message> {
    let _ltr = dir::scope(false);
    let live = v.playable();
    let glyph = match (v.ended, v.playing()) {
        (true, _) => Icon::RotateCcw,
        (false, true) => Icon::Pause,
        (false, false) => Icon::Play,
    };
    let when = |m: Msg| live.then_some(m);
    dir::row(vec![
        ft::action(act(
            Icon::SkipBack,
            s.p_prev_video,
            "Shift+N",
            v.list.previous().map(|_| Msg::Step(false)),
        )),
        ft::action(act(
            Icon::Rewind,
            s.p_back_10,
            "J",
            when(Msg::Key(crate::video::Key::Jump { forward: false })),
        )),
        container(media::primary_button(
            glyph,
            live.then_some(vm(Msg::PlayPause)),
        ))
        .padding([0.0, 4.0])
        .into(),
        ft::action(act(
            Icon::FastForward,
            s.p_forward_10,
            "L",
            when(Msg::Key(crate::video::Key::Jump { forward: true })),
        )),
        ft::action(act(
            Icon::SkipForward,
            s.p_next_video,
            "N",
            v.list.next().map(|_| Msg::Step(true)),
        )),
    ])
    .spacing(GAP)
    .align_y(Center)
    .into()
}

/// The speed as the readout shows it (`1×`, `1.25×`).
pub fn speed_label(speed: f64) -> String {
    let t = format!("{speed:.2}");
    let t = t.trim_end_matches('0').trim_end_matches('.');
    format!("{t}×")
}

/// The mute button and the volume slider (the end cluster's, and the `⋯` menu's when narrow).
fn volume_control<'a>(state: &State, s: &'static Strings) -> Element<'a, Message> {
    let p = &state.settings.player;
    let mute_glyph = match (p.muted, p.volume()) {
        (true, _) | (_, 0) => Icon::VolumeX,
        _ => Icon::Volume2,
    };
    dir::row(vec![
        ft::action(act(mute_glyph, s.w_mute, "M", Some(Msg::Mute))),
        container(slider::bare(
            0..=100,
            match p.muted {
                true => 0,
                false => p.volume(),
            },
            VOLUME_W,
            false,
            |x| vm(Msg::Volume(x)),
        ))
        .padding(dir::pad(Padding::ZERO.right(6.0)))
        .into(),
    ])
    .spacing(GAP)
    .align_y(Center)
    .into()
}

/// The Up next button (it opens the list: a side panel, or the sheet when narrow).
fn up_next_button<'a>(state: &State, s: &'static Strings) -> Element<'a, Message> {
    ft::action(
        Action::new(
            Icon::ListVideo,
            s.up_next,
            "",
            Some(Message::Current(crate::current::Msg::Panel)),
        )
        .on(state.settings.player.panel),
    )
}

/// The end cluster: volume (+ its slider), subtitles, audio track, speed, picture in picture,
/// fullscreen; or, narrow, Up next and `⋯` (which holds volume, subtitles, speed).
fn end_cluster<'a>(v: &Video, state: &'a State, s: &'static Strings) -> Element<'a, Message> {
    let open = |menu| v.menu == Some(menu);
    let stop = ft::bare(Action::new(
        Icon::Close,
        s.fp_stop,
        "",
        Some(Message::Current(crate::current::Msg::Press(
            lucidra_kit::float_player::Press::Stop,
        ))),
    ));
    if v.narrow() {
        // (volume, speed and subtitles are in `⋯`, AC-NV-5; the list's button stays)
        return dir::row(vec![
            up_next_button(state, s),
            ft::action(
                act(Icon::More, s.w_more, "", Some(Msg::Menu(Menu::More))).chosen(open(Menu::More)),
            ),
            stop,
        ])
        .spacing(GAP)
        .align_y(Center)
        .into();
    }
    // ponytail: no Video size button in the wide bar (not designed): the right-click menu and the
    // keys 0 / Shift+0 / 1 reach it; `⋯` has it when narrow. Add the button when it is drawn.
    let subs = v.subtitles_on();
    let cc = match subs {
        true => Icon::Captions,
        false => Icon::CaptionsOff,
    };
    let full = match v.fullscreen {
        true => (Icon::ExitFullscreen, s.p_exit_fullscreen),
        false => (Icon::Fullscreen, s.p_fullscreen),
    };
    dir::row(vec![
        volume_control(state, s),
        ft::action(
            act(cc, s.p_subtitles, "C", Some(Msg::Menu(Menu::Subtitles)))
                .on(subs)
                .chosen(open(Menu::Subtitles)),
        ),
        ft::action(
            act(
                Icon::AudioLines,
                s.p_audio_track,
                "A",
                Some(Msg::Menu(Menu::Audio)),
            )
            .chosen(open(Menu::Audio)),
        ),
        ft::readout(
            speed_label(v.speed),
            s.p_speed,
            Some(vm(Msg::Menu(Menu::Speed))),
        ),
        // ponytail: picture-in-picture (Icon::PictureInPicture, s.p_pip, "P") is hidden until
        // the mini player exists (AC-UXF-7).
        ft::action(act(full.0, full.1, "F", Some(Msg::Fullscreen))),
        // rev 4 §3.2: Up next (the panel), ⌄ collapse, × stop
        up_next_button(state, s),
        ft::action(act(
            Icon::ChevronDown,
            s.fp_collapse,
            "Ctrl+Shift+P",
            Some(Msg::Collapse),
        )),
        stop,
    ])
    .spacing(GAP)
    .align_y(Center)
    .into()
}

/// The scrubber: the film's length and position; click / drag / wheel seek (AC-VIDEO-4).
fn scrubber<'a>(v: &Video) -> Scrubber<'a, Message> {
    let d = match (v.failure.is_some(), v.duration) {
        (false, Some(d)) => d as f32,
        _ => 0.0,
    };
    let mut sc = Scrubber::new(d, v.position as f32)
        .handle(v.over.any() || v.scrubbing)
        .dragging(v.scrubbing)
        // the preview clears the card: the rail's distance to the card's top edge + the gap
        .lift(PAD[0] + 14.0 + lucidra_kit::tokens::player::PREVIEW_GAP)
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
            // ponytail: no chapter title on the card; the Player does not read mpv chapters yet
            chapter: None,
            thumb: v.seek_thumb(at),
        });
    }
    sc
}

/// One clickable status chip (`A–B`, `A…`, `Loop`) built on the kit's `chip::ab_chip`.
fn status_chip<'a>(label: &'a str, tip: &'a str, msg: Msg) -> Element<'a, Message> {
    let face = mouse_area(chip::ab_chip(label))
        .on_press(vm(msg))
        .interaction(mouse::Interaction::Pointer);
    tooltip::tip(face, tip, iced::widget::tooltip::Position::Top)
}

/// The active A-B and file-loop chip labels, tooltips, and click actions.
fn loop_chip_specs(v: &Video, s: &'static Strings) -> Vec<(&'static str, &'static str, Msg)> {
    let mut out = Vec::new();
    if v.abloop.has_ab() {
        let label = match v.abloop.active() {
            true => "A–B",
            false => "A…",
        };
        out.push((label, s.p_ab_clear, Msg::AbLoop(AbAction::ClearAb)));
    }
    if v.abloop.loop_file {
        out.push((
            s.p_loop_chip,
            s.p_loop_video,
            Msg::AbLoop(AbAction::ToggleLoop),
        ));
    }
    out
}

/// The active A-B and file-loop chips for `v` (shared by the controls card and the floating
/// player so both read the one `Video::abloop` state, AC-AB-2..4).
pub(super) fn loop_chips<'a>(v: &Video, s: &'static Strings) -> Vec<Element<'a, Message>> {
    loop_chip_specs(v, s)
        .into_iter()
        .map(|(label, tip, msg)| status_chip(label, tip, msg))
        .collect()
}

/// The controls card (a floating card over media, `card_edge`, radius 18), dark in both themes.
fn card<'a>(v: &'a Video, state: &'a State, s: &'static Strings) -> Element<'a, Message> {
    let card_w = geometry(state).0;
    let card = media::chrome_dark(move || {
        let chips = loop_chips(v, s);
        let role = Role::ROW_TITLE;
        let line = text::cut(
            &v.title(),
            text::size(role),
            text::font(role),
            title_room(card_w, v, s),
        );
        let title = text::text(role, line).color(c().text);
        let mut items: Vec<Element<'a, Message>> = vec![transport(v, s)];
        items.extend(chips);
        items.push(
            container(title)
                .padding([0.0, 12.0])
                .width(Fill)
                .align_x(dir::start())
                .into(),
        );
        items.push(end_cluster(v, state, s));
        let row = dir::row(items)
            .spacing(4)
            .align_y(Center)
            .height(TRANSPORT_H)
            .width(Fill);
        let body = column![scrubber(v).full(), row].width(Fill);
        // the controls card: the one chrome surface (glass), the card's own padding kept
        chrome::surface(
            container(body)
                .padding(Padding {
                    top: PAD[0],
                    right: PAD[1],
                    bottom: PAD[2],
                    left: PAD[1],
                })
                .width(Fill),
        )
    });
    mouse_area(card)
        .on_enter(vm(Msg::Over(region::CARD, true)))
        .on_exit(vm(Msg::Over(region::CARD, false)))
        .into()
}

/// The title's room in the transport row: the card's inside less both clusters (and any active
/// loop chips, measured via `chip::ab_chip_width`) and their gaps.
fn title_room(card_w: f32, v: &Video, s: &'static Strings) -> f32 {
    let inner = card_w - 2.0 * PAD[1];
    let transport = 4.0 * size::ICON_BUTTON + m::CONTROL_PRIMARY + 8.0 + 4.0 * GAP;
    let volume = size::ICON_BUTTON + GAP + VOLUME_W + 6.0;
    let end = match v.narrow() {
        true => 3.0 * (GAP + size::ICON_BUTTON),
        false => volume + 7.0 * size::ICON_BUTTON + 44.0 + 8.0 * GAP,
    };
    let chips_w: f32 = loop_chip_specs(v, s)
        .iter()
        .map(|(label, _, _)| chip::ab_chip_width(label) + chip::AB_GAP)
        .sum();
    (inner - transport - end - chips_w - 3.0 * 4.0 - 24.0).max(40.0)
}

/// The controls card's width and its distance from the window's end edge: centred on the
/// window, at most 1200, whether or not the Up next panel is open (owner, 2026-12-15: the bar
/// never moves or changes width).
pub(super) fn geometry(state: &State) -> (f32, f32) {
    let cw = (state.window_size.width - 2.0 * CARD_SIDE).min(CARD_MAX);
    (cw, (state.window_size.width - cw) / 2.0)
}

/// The open panel's distance from the window's bottom: `EDGE`, but above the card (and the gap
/// a menu keeps) where the two would overlap, so the panel never covers the bar.
pub(crate) fn panel_bottom(state: &State) -> f32 {
    let (_, from_end) = geometry(state);
    match from_end < crate::current::PANEL_W + EDGE {
        true => EDGE + CARD_H + MENU_GAP,
        false => EDGE,
    }
}

/// A controls card at the bottom of the window, placed by [`geometry`].
pub(super) fn bottom_of<'a>(state: &State, card: Element<'a, Message>) -> Element<'a, Message> {
    let (cw, gap) = geometry(state);
    container(container(card).width(cw))
        .width(Fill)
        .height(Fill)
        .align_x(dir::end())
        .align_bottom(Fill)
        .padding(dir::pad(Padding {
            bottom: EDGE,
            right: gap,
            ..Padding::ZERO
        }))
        .into()
}

/// The room the end cluster's last `n` 34 px buttons (and `extra` px) take, with their gaps.
fn buttons_w(n: f32, extra: f32) -> f32 {
    n * size::ICON_BUTTON + n * GAP + extra
}

/// A menu's caption row (`SECTION`, in `text_sub`).
fn caption<'a>(words: &'a str) -> Element<'a, Message> {
    container(text::text(Role::SECTION, words).color(c().text_sub))
        .padding([6.0, 10.0])
        .height(28)
        .width(Fill)
        .align_x(dir::start())
        .into()
}

/// A size preset's words (the Video size menus).
pub(crate) fn size_label(size: VideoSize, s: &'static Strings) -> &'static str {
    match size {
        VideoSize::Fit => s.p_vs_fit,
        VideoSize::Fill => s.p_vs_fill,
        VideoSize::Stretch => s.p_vs_stretch,
        VideoSize::Actual => s.p_vs_actual,
    }
}

/// The open menu, upward from its button, its end edge on the button's end edge.
fn menu_layer<'a>(
    menu: Menu,
    v: &'a Video,
    state: &'a State,
    s: &'static Strings,
) -> Element<'a, Message> {
    let window = state.window_size;
    // (from the card's inner end edge: Up next, ⌄ and × sit after the menus' buttons)
    let after = buttons_w(3.0, 0.0);
    let from_end = match (menu, v.narrow()) {
        (_, true) => buttons_w(1.0, 0.0),
        (Menu::Subtitles, _) => after + buttons_w(3.0, 44.0 + 2.0),
        (Menu::Audio, _) => after + buttons_w(2.0, 44.0 + 2.0),
        (Menu::Speed | Menu::More | Menu::VideoSize, _) => after + buttons_w(2.0, 0.0),
    };
    let rows = move || -> Vec<Element<'a, Message>> {
        let item = |label: &'a str, current: bool, hint: Option<String>, msg: Msg| {
            option_list::floating_item(label, false, hint, false, current, vm(msg))
        };
        let push_loop_rows = |rows: &mut Vec<Element<'a, Message>>| {
            rows.push(option_list::floating_separator());
            rows.push(item(
                s.p_ab_loop,
                v.abloop.has_ab(),
                Some("B".into()),
                Msg::AbLoop(AbAction::CycleAb),
            ));
            rows.push(item(
                s.p_loop_video,
                v.abloop.loop_file,
                Some("Shift+L".into()),
                Msg::AbLoop(AbAction::ToggleLoop),
            ));
        };
        match menu {
            Menu::Subtitles => {
                let mut rows = vec![caption(s.p_subtitles)];
                rows.push(item(s.off, !v.subtitles_on(), None, Msg::Subtitle(None)));
                for (t, label) in v.tracks.iter().zip(&v.labels) {
                    if t.kind == TrackKind::Subtitle {
                        rows.push(item(label, t.selected, None, Msg::Subtitle(Some(t.id))));
                    }
                }
                rows.push(item(s.p_load_file, false, None, Msg::LoadSubtitle));
                rows.push(option_list::floating_separator());
                // ponytail: subtitle delay and size (s.p_delay, s.p_size) are hidden until built
                // (AC-UXF-7: no dimmed rows that do nothing)
                rows
            }
            Menu::Audio => {
                let mut rows = vec![caption(s.p_audio_track)];
                for (t, label) in v.tracks.iter().zip(&v.labels) {
                    if t.kind == TrackKind::Audio {
                        rows.push(item(label, t.selected, None, Msg::Audio(Some(t.id))));
                    }
                }
                rows
            }
            Menu::Speed => {
                let mut rows = vec![caption(s.p_speed)];
                for (x, label) in SPEEDS
                    .iter()
                    .zip(["0.5×", "0.75×", "1×", "1.25×", "1.5×", "2×"])
                {
                    rows.push(item(
                        label,
                        (v.speed - x).abs() < 1e-6,
                        (*x == 1.0).then(|| "\\".to_string()),
                        Msg::Speed(*x),
                    ));
                }
                push_loop_rows(&mut rows);
                rows
            }
            Menu::VideoSize => {
                let mut rows = vec![caption(s.p_video_size)];
                for (size, hint) in [
                    (VideoSize::Fit, Some("0")),
                    (VideoSize::Fill, Some("Shift+0")),
                    (VideoSize::Stretch, None),
                    (VideoSize::Actual, Some("1")),
                ] {
                    rows.push(item(
                        size_label(size, s),
                        v.size == size,
                        hint.map(String::from),
                        Msg::Size(size),
                    ));
                }
                rows
            }
            Menu::More => {
                let mut rows = vec![
                    // the volume the narrow bar lost (AC-NV-5)
                    container(volume_control(state, s))
                        .padding([2.0, 6.0])
                        .into(),
                    item(
                        s.p_subtitles,
                        false,
                        Some("C".into()),
                        Msg::Menu(Menu::Subtitles),
                    ),
                    item(
                        s.p_audio_track,
                        false,
                        Some("A".into()),
                        Msg::Menu(Menu::Audio),
                    ),
                    item(
                        s.p_speed,
                        false,
                        Some(speed_label(v.speed)),
                        Msg::Menu(Menu::Speed),
                    ),
                    item(
                        s.p_video_size,
                        false,
                        Some(size_label(v.size, s).to_string()),
                        Msg::Menu(Menu::VideoSize),
                    ),
                    item(
                        match v.fullscreen {
                            true => s.p_exit_fullscreen,
                            false => s.p_fullscreen,
                        },
                        false,
                        Some("F".into()),
                        Msg::Fullscreen,
                    ),
                ];
                push_loop_rows(&mut rows);
                rows
            }
        }
    };
    // a long list scrolls under the top bar (breaker 6: 18+ subtitle tracks ran off the window)
    let room = window.height - (EDGE + CARD_H + MENU_GAP) - TOP_ROOM;
    let list = media::chrome_dark(|| {
        chrome::menu_scrolling(
            lucidra_kit::tokens::widget_e::MENU_W,
            room.max(120.0),
            rows(),
        )
    });
    let list: Element<'a, Message> = mouse_area(list)
        .on_enter(vm(Msg::Over(region::MENU, true)))
        .on_exit(vm(Msg::Over(region::MENU, false)))
        .into();
    let side = geometry(state).1 + PAD[1] + from_end;
    let pad = dir::pad(Padding {
        right: side,
        bottom: EDGE + CARD_H + MENU_GAP,
        ..Padding::ZERO
    });
    // a press outside the menu closes it (the layer under it takes no other press)
    mouse_area(
        container(list)
            .width(Fill)
            .height(Fill)
            .align_x(dir::end())
            .align_y(iced::alignment::Vertical::Bottom)
            .padding(pad),
    )
    .on_press(vm(Msg::CloseMenu))
    .into()
}

/// The resume card over the first frame (design `player/resume`): Resume (Enter) / Start over
/// and the 8 s countdown line (reduced motion: the words instead).
fn resume<'a>(state: &'a State, s: &'static Strings, at: f64) -> Element<'a, Message> {
    let v = &state.video;
    let total = v.duration.unwrap_or(at) as f32;
    let progress = v.resume_progress(std::time::Instant::now());
    let reduced = state.settings.appearance.reduce_motion;
    let card = media::chrome_dark(move || {
        let heading = i18n::fmt(s.p_resume_from, &[&timecode(at as f32, total)]);
        // ponytail: the seek thumbnail and the chapter line wait for seek previews and
        // chapters (out of scope 2, 11); the film's name stands in the chapter's place
        let words = column![
            text::text(Role::CARD_HEADING, heading),
            text::sub(
                Role::ROW_DESC,
                match reduced {
                    true => s.p_resuming.to_string(),
                    false => v.title(),
                }
            ),
        ]
        .spacing(4)
        .width(Fill)
        .align_x(dir::start());
        let buttons = dir::row(vec![
            Space::new().width(Fill).into(),
            button::button(
                button::label(s.p_start_over),
                button::Kind::Quiet,
                Some(vm(Msg::StartOver)),
            ),
            button::regular(s.p_resume, true, Some(vm(Msg::Resume))),
        ])
        .spacing(8)
        .align_y(Center);
        let gone = ((progress * 1000.0).round() as u16).clamp(1, 999);
        let countdown: Element<'a, Message> = match reduced {
            true => Space::new().height(2).into(),
            false => dir::row(vec![
                container(Space::new().width(Fill).height(2))
                    .width(Length::FillPortion(1000 - gone))
                    .style(|_| {
                        container::Style::default()
                            .background(c().accent)
                            .border(iced::Border::default().rounded(1))
                    })
                    .into(),
                Space::new().width(Length::FillPortion(gone)).into(),
            ])
            .width(Fill)
            .into(),
        };
        chrome::surface(
            column![
                container(column![words, buttons].spacing(14)).padding([16, 16]),
                container(countdown).padding(Padding {
                    left: 18.0,
                    right: 18.0,
                    bottom: 1.0,
                    top: 0.0
                }),
            ]
            .width(RESUME_W),
        )
    });
    mouse_area(card)
        .on_enter(vm(Msg::Over(region::RESUME, true)))
        .on_exit(vm(Msg::Over(region::RESUME, false)))
        .into()
}

/// The error card in the stage (design `player/error`): the cause in words, mpv's message under
/// Show details, Retry.
fn error<'a>(f: &Failure, v: &Video, s: &'static Strings) -> Element<'a, Message> {
    let (hint, detail) = match f {
        Failure::Missing(tried) => (s.p_missing_hint, tried.clone()),
        Failure::Start(why) => (s.p_start_hint, why.clone()),
        Failure::Unplayable(why) => (s.p_cant_play_hint, format!("{} · {why}", v.title())),
    };
    let open = v.details;
    media::chrome_dark(move || {
        chrome::surface(
            container(error_card(ErrorCard {
                headline: s.p_cant_play.into(),
                hint: hint.into(),
                detail,
                width: ERROR_W,
                open,
                on_details: vm(Msg::Details),
                // ponytail: "Open with system player" waits for a per-OS Open-with chooser (out of
                // scope 7: the default player may be Lucidra itself)
                fix: None,
                retry: Some(vm(Msg::Retry)),
                words: Words {
                    show: s.show_details,
                    hide: s.hide_details,
                    retry: s.p_retry,
                },
            }))
            .padding(6)
            .width(ERROR_W + 12.0),
        )
    })
}

/// One shortcut row: what it does, then its keys as keycaps (never mirrored, never translated).
fn shortcut<'a>(label: &'a str, keys: &[&'static str]) -> Element<'a, Message> {
    let caps: Vec<Element<'a, Message>> = keys
        .iter()
        .map(|k| {
            let w = (text::width(k, text::size(Role::KEYCAP), text::font(Role::KEYCAP)) + 14.0)
                .max(24.0)
                .ceil();
            container(keycap::keycap::<Message>(*k)).width(w).into()
        })
        .collect();
    let caps = {
        let _ltr = dir::scope(false);
        dir::row(caps).spacing(4)
    };
    dir::row(vec![
        container(text::text(Role::MENU, label))
            .width(Fill)
            .align_x(dir::start())
            .into(),
        caps.into(),
    ])
    .align_y(Center)
    .height(32)
    .width(Fill)
    .into()
}

fn section<'a>(head: &'a str, rows: Vec<Element<'a, Message>>) -> Element<'a, Message> {
    let head = container(text::text(Role::SECTION, head).color(c().text_sub))
        .width(Fill)
        .align_x(dir::start())
        .padding(Padding::ZERO.bottom(6.0));
    let mut col = column![head].width(Fill);
    for r in rows {
        col = col.push(r);
    }
    col.into()
}

/// The `?` sheet over the Player (design `player/shortcuts`): the Player keys this PR has.
pub fn shortcuts<'a>(
    base: Element<'a, Message>,
    s: &'static Strings,
    (alpha, shift): (f32, lucidra_kit::fade::Shift),
    inert: bool,
) -> Element<'a, Message> {
    media::chrome_dark(move || {
        let card = move || {
            let playback = section(
                s.p_sec_playback,
                vec![
                    shortcut(s.k_p_play, &["Space"]),
                    shortcut(s.k_p_seek5, &["←", "→"]),
                    shortcut(s.k_p_seek1, &["Shift", "←", "→"]),
                    shortcut(s.k_p_jump, &["J", "L"]),
                    shortcut(s.k_p_frame, &[",", "."]),
                    shortcut(s.k_p_speed, &["[", "]"]),
                    shortcut(s.k_p_normal, &["\\"]),
                    shortcut(s.k_p_ab_loop, &["B"]),
                    shortcut(s.p_loop_video, &["Shift", "L"]),
                    shortcut(s.k_p_ends, &["Home", "End"]),
                    shortcut(s.k_p_step, &["Shift+N", "N"]),
                    shortcut(s.k_p_zoom, &["Z"]),
                    shortcut(s.k_p_zoom_step, &["Alt", "=", "-"]),
                    shortcut(s.k_p_zoom_reset, &["Alt", "0"]),
                    shortcut(s.k_p_zoom_pan, &["Alt", "←", "→", "↑", "↓"]),
                ],
            );
            let view = section(
                s.p_sec_sound,
                vec![
                    shortcut(s.k_p_volume, &["↑", "↓"]),
                    shortcut(s.w_mute, &["M"]),
                    shortcut(s.k_p_sub_menu, &["C"]),
                    shortcut(s.k_p_sub_next, &["V"]),
                    shortcut(s.k_p_audio, &["A"]),
                    shortcut(s.p_fullscreen, &["F"]),
                    shortcut(s.k_p_size_fit, &["0"]),
                    shortcut(s.k_p_size_fill, &["Shift", "0"]),
                    shortcut(s.k_p_size_actual, &["1"]),
                    shortcut(s.k_p_sheet, &["?"]),
                ],
            );
            let body = column![
                modal::header(s.shortcuts_title, Some(s.p_player), Message::CloseModal),
                Space::new().height(14),
                dir::row(vec![playback, view]).spacing(32).width(Fill),
            ]
            .width(Fill);
            modal::card(container(body).padding([18, 22]), SHEET_W)
        };
        modal::over_fading(base, card, Message::CloseModal, alpha, shift, inert)
    })
}

#[cfg(test)]
#[path = "video_tests.rs"]
mod tests;
