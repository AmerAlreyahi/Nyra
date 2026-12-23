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
use lucidra_core::settings_v02::{BarStyle, SubSize};
use lucidra_kit::error_card::{ErrorCard, Words, error_card};
use lucidra_kit::floating_toolbar::{self as ft, Action};
use lucidra_kit::header::{Caption, Event as Chrome};
use lucidra_kit::icon::Icon;
use lucidra_kit::media::{self, Stage};
use lucidra_kit::scrubber::timecode;
use lucidra_kit::themes::c;
use lucidra_kit::tokens::{Role, media as m};
use lucidra_kit::{button, chrome, dir, glass, keycap, modal, option_list, segmented, text};
use lucidra_player::{TrackKind, VideoSize};

use super::surface::Surface;
use super::video_bar;
use super::video_zoom::{size_label, zoom_pill};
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
pub(super) const TOP_ROOM: f32 = lucidra_kit::tokens::viewer::TOP_BAR + MENU_GAP;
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
                radius: 0.0,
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
            radius: 0.0,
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
    // the loading sign, over the picture whether the controls show or not
    let sign: Option<Element<'a, Message>> = v.loading(state.now).then(|| {
        media::chrome_dark(|| {
            let turn = lucidra_kit::motion::spin(state.now.duration_since(v.wait_from()));
            let still = state.settings.appearance.reduce_motion;
            container(lucidra_kit::loading_ring::loading_ring(turn, still))
                .center(Fill)
                .into()
        })
    });
    if alpha <= 0.0 {
        // (a menu shows the chrome; the stage alone has no glass to draw it on)
        if menu.is_none() && sign.is_none() && !note_on_screen(state) {
            return stage;
        }
        let none = || Space::new().into();
        return glass::scope(
            stack![
                stage,
                sign.unwrap_or_else(none),
                volume_note(state, s),
                menu.unwrap_or_else(none)
            ]
            .width(Fill)
            .height(Fill),
        );
    }
    // (the scrims fade with the chrome, the picture under them does not)
    let mut layers = stack![
        stage,
        faded(alpha, || media::scrims(
            Space::new().width(Fill).height(Fill),
            true,
            true
        )),
        // (the full-width bar has no card behind it: a deeper shade under it, or a bright film
        // takes the seek bar)
        match state.settings.player.bar {
            BarStyle::Wide => faded(alpha, || container(media::scrim_edge(
                false, WIDE_SHADE, 0.0
            ))
            .height(Fill)
            .align_bottom(Fill)
            .into()),
            BarStyle::Card => Space::new().into(),
        },
        ride(alpha, Edge::Top, || container(top_bar(state, s))
            .align_top(Fill)
            .into()),
        ride(alpha, Edge::Bottom, || bottom_of(
            state,
            video_bar::bar(v, state, s)
        )),
        // (the zoom pill: a plain fade, hidden with the chrome, AC-VZ-3; never while the volume note
        // is on screen, its way out included: one label at a time, owner 2026-12-23)
        faded(
            match note_on_screen(state) {
                true => 0.0,
                false => alpha * Fades::alpha(&state.fades.zoom, v.zoomed()),
            },
            || zoom_pill(v, s)
        ),
    ]
    .width(Fill)
    .height(Fill);
    if let Some(sign) = sign {
        layers = layers.push(sign);
    }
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

/// The volume indicator is drawn now (coming, there, or fading out).
pub(super) fn note_on_screen(state: &State) -> bool {
    state.video.volume_note.is_some() || state.notes.volume.visible(state.now)
}

/// The volume indicator the wheel shows for a moment (AC-UXF-5); it rises in and fades out as a
/// copy (AC-ML-5).
fn volume_note<'a>(state: &'a State, s: &'static Strings) -> Element<'a, Message> {
    let now_volume = crate::notes::Volume::of(state);
    crate::notes::drawn(
        &state.notes.volume,
        state.video.volume_note.map(|_| now_volume),
        state.now,
        |v| {
            let words = match (&v.said, v.silent) {
                (Some(words), _) => words.clone(),
                (None, true) => s.v_muted.to_string(),
                (None, false) => i18n::fmt(s.v_volume_n, &[&v.percent]),
            };
            container(chrome::text_bar(
                text::own(Role::ROW_TITLE, words).color(c().text),
            ))
            .width(Fill)
            .height(Fill)
            .center_x(Fill)
            .align_top(Fill)
            .padding(Padding::ZERO.top(TOP_ROOM))
            .into()
        },
    )
}

/// The film's name is cut past this, and before it reaches the window buttons.
const TITLE_MAX: f32 = 520.0;
const TITLE_CLEAR: f32 = 280.0;

/// The top bar: back and the film's name at the start, the window buttons at the end, on glass (no text on the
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
        // (the film's name beside it: the bar below is for the controls)
        let room = (state.window_size.width - TITLE_CLEAR).clamp(60.0, TITLE_MAX);
        start.push(ft::title(&state.video.title(), None, room));
        // (a dialog draws its own over its dim: one set, never two)
        let none = cfg!(target_os = "macos") || super::dialog_captions(state);
        let end: Vec<Element<'a, Message>> = match none {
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

/// The speed as the readout shows it (`1×`, `1.25×`).
pub fn speed_label(speed: f64) -> String {
    let t = format!("{speed:.2}");
    let t = t.trim_end_matches('0').trim_end_matches('.');
    format!("{t}×")
}

/// The controls' width and their distance from the window's end edge: centred on the window,
/// whether or not the Up next panel is open (owner, 2026-12-15: the bar never moves or changes
/// width). A film's are `video_bar`'s; the song stage's card is at most 1200.
pub(super) fn geometry(state: &State) -> (f32, f32) {
    if state.video.covers() {
        return super::video_bar::geometry(state);
    }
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
            // (the full-width bar stands on the window's edge, no card to float)
            bottom: match gap > 0.0 {
                true => EDGE,
                false => 4.0,
            },
            right: gap,
            ..Padding::ZERO
        }))
        .into()
}

/// The full-width bar's own shade, from the window's foot.
const WIDE_SHADE: f32 = 200.0;

/// The menus' width; their distance from the window's edge where they step aside for the
/// subtitle; half a long subtitle line; the audio track's name in its row.
const MENU_W: f32 = 320.0;
const MENU_EDGE: f32 = 24.0;
const SUBTITLE_HALF: f32 = 260.0;
const AUDIO_ROOM: f32 = 130.0;

/// A menu row that is a control of its own: its name, then `control` at the end.
fn control_row<'a>(name: &'a str, control: Element<'a, Message>) -> Element<'a, Message> {
    dir::row(vec![
        container(text::text(Role::MENU, name))
            .width(Fill)
            .align_x(dir::start())
            .into(),
        control,
    ])
    .align_y(Center)
    .height(44)
    .padding([0.0, 10.0])
    .into()
}

/// Subtitle timing: earlier, the delay, later (0.1 s a press).
fn delay_row<'a>(v: &Video, s: &'static Strings) -> Element<'a, Message> {
    let _ltr = dir::scope(false);
    let step = |icon, later| ft::bare(Action::new(icon, "", "", Some(vm(Msg::SubDelay(later)))));
    let sign = match v.sub_delay {
        d if d > 0.0 => "+",
        d if d < 0.0 => "\u{2212}",
        _ => "",
    };
    let words = format!("{sign}{:.1} s", v.sub_delay.abs());
    let control = dir::row(vec![
        step(Icon::Minus, false),
        container(text::own(Role::FIGURE, words))
            .center_x(56)
            .into(),
        step(Icon::Plus, true),
    ])
    .align_y(Center);
    drop(_ltr);
    control_row(s.p_delay, control.into())
}

/// Subtitle size: S, M, L (letters everyone reads, not translated).
fn size_row<'a>(state: &State, s: &'static Strings) -> Element<'a, Message> {
    let now = state.settings.video.sub_size;
    let options = [
        (SubSize::Small, "S"),
        (SubSize::Medium, "M"),
        (SubSize::Large, "L"),
    ];
    let pick = segmented::inline(&options, now, now, 1.0, |x| vm(Msg::SubSize(x)));
    control_row(s.p_size, pick)
}

/// The speeds side by side.
fn speed_row<'a>(v: &Video) -> Element<'a, Message> {
    let options: Vec<(i32, &str)> = SPEEDS
        .iter()
        .map(|x| (x * 100.0).round() as i32)
        .zip(["0.5", "0.75", "1", "1.25", "1.5", "2"])
        .collect();
    let now = (v.speed * 100.0).round() as i32;
    let _ltr = dir::scope(false);
    let pick = segmented::spread(MENU_W - 40.0, &options, now, now, 1.0, |x| {
        vm(Msg::Speed(f64::from(x) / 100.0))
    });
    container(pick).padding([4.0, 10.0]).into()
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

/// The open menu, upward from its button, its end edge on the button's end edge.
fn menu_layer<'a>(
    menu: Menu,
    v: &'a Video,
    state: &'a State,
    s: &'static Strings,
) -> Element<'a, Message> {
    let window = state.window_size;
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
                rows.push(item(
                    s.off,
                    !v.subtitles_on(),
                    Some("C".into()),
                    Msg::Subtitle(None),
                ));
                for (t, label) in v.tracks.iter().zip(&v.labels) {
                    if t.kind == TrackKind::Subtitle {
                        rows.push(item(label, t.selected, None, Msg::Subtitle(Some(t.id))));
                    }
                }
                rows.push(item(s.p_load_file, false, None, Msg::LoadSubtitle));
                rows.push(option_list::floating_separator());
                rows.push(delay_row(v, s));
                rows.push(size_row(state, s));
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
            Menu::VideoSize => {
                let mut rows = vec![caption(s.p_video_size)];
                for size in [
                    VideoSize::Fit,
                    VideoSize::Fill,
                    VideoSize::Stretch,
                    VideoSize::Actual,
                ] {
                    rows.push(item(
                        size_label(size, s),
                        v.size == size,
                        None,
                        Msg::Size(size),
                    ));
                }
                rows
            }
            Menu::More => {
                let mut rows = vec![caption(s.p_speed), speed_row(v)];
                if v.narrow() {
                    // (what the narrow bar has no room for, AC-NV-5)
                    rows.push(option_list::floating_separator());
                    rows.push(
                        container(video_bar::volume(state, s, true))
                            .padding([2.0, 2.0])
                            .into(),
                    );
                    rows.push(option_list::floating_item(
                        s.up_next,
                        false,
                        None,
                        false,
                        false,
                        Message::Current(crate::current::Msg::Panel),
                    ));
                }
                rows.push(option_list::floating_separator());
                let audio = (v.tracks.iter().zip(&v.labels))
                    .find(|(t, _)| t.kind == TrackKind::Audio && t.selected)
                    .map(|(_, l)| {
                        let role = Role::MENU;
                        text::cut(l, text::size(role), text::font(role), AUDIO_ROOM)
                    });
                rows.push(item(
                    s.p_audio_track,
                    false,
                    audio.or(Some("A".into())),
                    Msg::Menu(Menu::Audio),
                ));
                rows.push(item(
                    s.p_video_size,
                    false,
                    Some(size_label(v.size, s).to_string()),
                    Msg::Menu(Menu::VideoSize),
                ));
                push_loop_rows(&mut rows);
                rows.push(option_list::floating_separator());
                rows.push(option_list::floating_item(
                    s.shortcuts_title,
                    false,
                    Some("?".into()),
                    false,
                    false,
                    Message::ToggleShortcuts,
                ));
                rows
            }
        }
    };
    // a long list scrolls under the top bar (breaker 6: 18+ subtitle tracks ran off the window)
    let room = window.height - (EDGE + CARD_H + MENU_GAP) - TOP_ROOM;
    let list = media::chrome_dark(|| chrome::menu_scrolling(MENU_W, room.max(120.0), rows()));
    let list: Element<'a, Message> = mouse_area(list)
        .on_enter(vm(Msg::Over(region::MENU, true)))
        .on_exit(vm(Msg::Over(region::MENU, false)))
        .into();
    // at the controls' end, or (where it would lie over the subtitle in the middle) nearer the
    // window's edge: a subtitle can be read while its timing and size are set
    let gap = geometry(state).1;
    let clear = window.width / 2.0 - gap - MENU_W >= SUBTITLE_HALF;
    let side = match clear {
        true => gap.max(MENU_EDGE),
        false => gap.clamp(EDGE, MENU_EDGE),
    };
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
                    shortcut(s.k_p_speed, &["<", ">"]),
                    shortcut(s.k_p_normal, &["\\"]),
                    shortcut(s.k_p_ab_loop, &["B"]),
                    shortcut(s.p_loop_video, &["Shift", "L"]),
                    shortcut(s.k_p_percent, &["0", "9"]),
                    shortcut(s.k_p_chapter, &["Ctrl", "←", "→"]),
                    shortcut(s.k_p_ends, &["Home", "End"]),
                    shortcut(s.k_p_step, &["P", "N"]),
                ],
            );
            let view = section(
                s.p_sec_sound,
                vec![
                    shortcut(s.k_p_volume, &["↑", "↓"]),
                    shortcut(s.w_mute, &["M"]),
                    shortcut(s.k_p_captions, &["C"]),
                    shortcut(s.k_p_sub_next, &["V"]),
                    shortcut(s.k_p_audio, &["A"]),
                    shortcut(s.p_fullscreen, &["F"]),
                    shortcut(s.m_hide_controls, &["H"]),
                    shortcut(s.k_p_mini, &["I"]),
                    shortcut(s.k_p_zoom, &["Ctrl", "Wheel"]),
                    shortcut(s.k_p_zoom_step, &["Alt", "=", "-"]),
                    shortcut(s.k_p_zoom_reset, &["Alt", "0"]),
                    shortcut(s.k_p_zoom_pan, &["Alt", "←", "→", "↑", "↓"]),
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
