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
use lucidra_core::settings_v02::BarStyle;
use lucidra_kit::error_card::{ErrorCard, Words, error_card};
use lucidra_kit::floating_toolbar::{self as ft, Action};
use lucidra_kit::header::{Caption, Event as Chrome};
use lucidra_kit::icon::Icon;
use lucidra_kit::media::{self, Stage};
use lucidra_kit::scrubber::timecode;
use lucidra_kit::themes::c;
use lucidra_kit::tokens::{Role, media as m};
use lucidra_kit::{button, chrome, dir, glass, keycap, modal, text};

use super::surface::Surface;
use super::video_bar;
use super::video_menus::menu_layer;
use super::video_zoom::zoom_pill;
use crate::app::{Message, State};
use crate::fades::{Fades, chrome as ride, faded};
use crate::i18n::{self, Strings};
use crate::video::tune::Wrote;
use crate::video::{Failure, Msg, Tune, Video, region};
use lucidra_kit::anim::Edge;
use lucidra_player::disc::Kind;

/// Controls card: width = window − 2 × 24, at most 1200; 16 above the bottom edge.
const CARD_MAX: f32 = 1200.0;
const CARD_SIDE: f32 = 24.0;
/// From the window's bottom edge: the chrome's one inset (`viewer::EDGE`, 2026-12-07).
pub(super) const EDGE: f32 = lucidra_kit::tokens::viewer::EDGE;
/// Card padding [top, side, bottom] and its rows (32 scrubber, 56 transport): 96 tall.
pub(super) const PAD: [f32; 3] = [8.0, 16.0, 0.0];
pub(super) const TRANSPORT_H: f32 = 56.0;
pub(super) const CARD_H: f32 = 96.0;
/// Room a menu leaves over itself: the top bar and a gap (design `player`).
pub(super) const TOP_ROOM: f32 = lucidra_kit::tokens::viewer::TOP_BAR + MENU_GAP;
/// Between the card and a menu that opens above it.
pub(super) const MENU_GAP: f32 = 8.0;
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
    // (the stage of a TV has its own)
    let casting = super::video_cast::alpha(state) > 0.0;
    let sign: Option<Element<'a, Message>> = (v.loading(state.now) && !casting)
        .then(|| media::chrome_dark(|| container(waits(state)).center(Fill).into()));
    let stage = match casting {
        true => stack![stage, super::video_cast::ground(state)].into(),
        false => stage,
    };
    if alpha <= 0.0 {
        // (a menu shows the chrome; the stage alone has no glass to draw it on)
        if menu.is_none()
            && sign.is_none()
            && !note_on_screen(state)
            && !casting
            && v.tv_note().is_none()
            && !state.notes.tv.visible(state.now)
            && v.saved.is_none()
            && v.marks.note.is_none()
            && v.rec.now().is_none()
        {
            return stage;
        }
        let none = || Space::new().into();
        return glass::scope(
            stack![
                stage,
                sign.unwrap_or_else(none),
                volume_note(state, s),
                super::video_record::pill(state, 1.0),
                saved_note(v, s),
                super::video_marks::noted(v, s),
                super::video_cast::noted(state, s),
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
        ride(alpha, Edge::Bottom, || match v.cutting() {
            true => super::video_cut::layer(v, state, s),
            false => bottom_of(state, video_bar::bar(v, state, s)),
        }),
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
    if casting {
        layers = layers.push(super::video_cast::stage(state, s));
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
    layers = layers.push(super::video_record::pill(state, 1.0 - alpha));
    layers = layers.push(volume_note(state, s));
    layers = layers.push(saved_note(v, s));
    layers = layers.push(super::video_marks::noted(v, s));
    layers = layers.push(super::video_cast::noted(state, s));
    // (one frame of glass per draw: the video surface registers what lies behind the chrome)
    glass::scope(layers)
}

/// The sign of a film that waits for its data.
pub(super) fn waits<'a>(state: &State) -> Element<'a, Message> {
    let turn = lucidra_kit::motion::spin(state.now.duration_since(state.video.wait_from()));
    let still = state.settings.appearance.reduce_motion;
    lucidra_kit::loading_ring::loading_ring(turn, still)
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
            let louder = v.said.is_none() && !v.silent && v.percent > 100;
            let words = match louder {
                true => format!("{words} · {}", s.p_louder),
                false => words,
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

/// "Picture saved", what it shows, where it is, and Show (AC-PF-8), for a moment.
// ponytail: comes and goes without a fade; give it an `Appear` in `notes` when it should.
fn saved_note<'a>(v: &Video, s: &'static Strings) -> Element<'a, Message> {
    let Some(saved) = &v.saved else {
        return Space::new().into();
    };
    let small: Element<'a, Message> = match &saved.picture {
        Some(p) => lucidra_kit::fade::picture(p.clone())
            .width(78)
            .height(44)
            .content_fit(iced::ContentFit::Cover)
            .border_radius(SAVED_CORNER)
            .into(),
        None => Space::new().width(4).into(),
    };
    let what = match saved.what {
        Wrote::Picture => s.p_picture_saved,
        Wrote::Clip => s.cv_clip_saved,
        Wrote::Sound => s.cv_sound_saved,
        Wrote::Recording { cut: true, .. } => s.rl_cut,
        Wrote::Recording { .. } => s.rl_saved,
    };
    let folder = || crate::video::cut::place_words(saved.path.parent().unwrap_or(&saved.path));
    let place = match saved.what {
        Wrote::Picture => format!("{} › Nyra", s.f_pictures),
        Wrote::Recording { secs, cut: true } => {
            i18n::fmt(s.rl_up_to, &[&super::video_record::lasted(secs, s)])
        }
        Wrote::Recording { secs, .. } => {
            format!("{} · {}", folder(), super::video_record::lasted(secs, s))
        }
        _ => folder(),
    };
    let note = media::chrome_dark(move || {
        let words = column![
            text::text(Role::ROW_TITLE, what).color(c().text),
            text::own(Role::META, place).color(c().text_sub),
        ]
        .spacing(2)
        .align_x(dir::start());
        let show = button::button(
            button::label(s.act_show),
            button::Kind::Quiet,
            Some(vm(Msg::Tune(Tune::ShowPicture))),
        );
        chrome::surface(
            container(
                dir::row(vec![small, words.into(), show])
                    .spacing(12)
                    .align_y(Center),
            )
            .padding(8),
        )
    });
    container(note)
        .width(Fill)
        .height(Fill)
        .center_x(Fill)
        .align_top(Fill)
        .padding(Padding::ZERO.top(TOP_ROOM))
        .into()
}

/// The saved picture's corners, inside its note's.
const SAVED_CORNER: f32 = 10.0;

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
    let mut headline = s.p_cant_play;
    let (hint, detail) = match f {
        Failure::Missing(tried) => (s.p_missing_hint, tried.clone()),
        Failure::Start(why) => (s.p_start_hint, why.clone()),
        Failure::Locked(kind, why) | Failure::NoDiscs(kind, why) => {
            let locked = matches!(f, Failure::Locked(..));
            let (name, hint) = disc_words(*kind, locked, cfg!(target_os = "macos"), s);
            headline = name;
            (hint, format!("{} · {why}", v.title()))
        }
        Failure::Unplayable(why) if crate::video::page::hint(why, s).is_some() => (
            crate::video::page::hint(why, s).unwrap_or_default(),
            why.clone(),
        ),
        Failure::Unplayable(why) => (
            match v.online() {
                _ if why.contains("WrongKey") && why.starts_with("server:") => s.srv_wrong_key,
                _ if why.starts_with("server:") => s.srv_unreachable,
                true => s.p_cant_link_hint,
                false => s.p_cant_play_hint,
            },
            format!("{} · {why}", v.title()),
        ),
    };
    // (trying a locked disc again changes nothing)
    let disc = matches!(f, Failure::Locked(..) | Failure::NoDiscs(..));
    let (mark, press, name) = match disc {
        true => (Icon::Disc, Msg::Close, s.close),
        false => (Icon::Alert, Msg::Retry, s.p_retry),
    };
    let open = v.details;
    media::chrome_dark(move || {
        chrome::surface(
            container(error_card(ErrorCard {
                mark,
                headline: headline.into(),
                hint: hint.into(),
                detail,
                width: ERROR_W,
                open,
                on_details: vm(Msg::Details),
                // ponytail: "Open with system player" waits for a per-OS Open-with chooser (out of
                // scope 7: the default player may be Lucidra itself)
                fix: None,
                retry: Some(vm(press)),
                words: Words {
                    show: s.show_details,
                    hide: s.hide_details,
                    retry: name,
                },
            }))
            .padding(6)
            .width(ERROR_W + 12.0),
        )
    })
}

/// Why a disc does not play, and what does.
pub(crate) fn disc_words(
    kind: Kind,
    locked: bool,
    mac: bool,
    s: &'static Strings,
) -> (&'static str, &'static str) {
    match (kind, locked) {
        (Kind::BluRay, true) => (s.d_bd_locked, s.d_bd_locked_d),
        (Kind::Dvd, true) => (s.d_dvd_locked, s.d_dvd_locked_d),
        (Kind::Dvd, false) if mac => (s.d_mac, s.d_mac_d),
        _ => (s.d_none, s.d_none_d),
    }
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
                    shortcut(s.p_go_to, &["Ctrl", "T"]),
                    shortcut(s.p_mark_here, &["Shift", "B"]),
                    shortcut(s.cv_menu, &["X"]),
                    shortcut(s.rl_record, &["Ctrl", "R"]),
                    shortcut(s.d_menu, &["G"]),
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
                    shortcut(s.p_on_top, &["T"]),
                    shortcut(s.p_turn, &["R"]),
                    shortcut(s.p_save_picture, &["Shift", "S"]),
                    shortcut(s.p_link, &["Ctrl", "N"]),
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
