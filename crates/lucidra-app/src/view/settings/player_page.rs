// Composition ported from OpenCircle (https://github.com/AmerAlreyahi/OpenCircle), src/features/settings/window.rs and pages/appearance.rs. MIT License, Copyright (c) 2026 Amer Zuher Alreyahi — see LICENSES/MIT-OpenCircle.txt. Lucidra modifications: GPL-3.0-or-later.
//! The Player and Viewer pages (docs/specs/settings-v02.md).

use super::*;
use crate::prefs::Msg as Prefs;
use crate::sample::Output;
use crate::video::{Msg as VideoMsg, Tune};
use crate::view::video_menus::film_look;
use iced::widget::{column, stack};
use lucidra_core::film::SubStyle;
use lucidra_core::settings::{SLIDESHOW_INTERVALS, SlideshowTransition, ViewerZoom};
use lucidra_core::settings_v02::{BarStyle, ResumeMode};

/// Player (`SettingsPlayer-v02`, AC-SET2-1): Playback, Video, Subtitles and audio tracks, Music,
/// built from `settings_order::PLAYER`.
pub(super) fn player<'a>(
    state: &'a State,
    mark: Option<(Spot, f32)>,
    s: &'static Strings,
) -> Vec<Element<'a, Message>> {
    let p = &state.settings.player;
    let v = &state.settings.video;
    let pm = |m: PlayerMsg| Message::Player(m);
    let prefs = |m: Prefs| Message::Prefs(m);
    let line = |name: &'a str, desc: &'a str, control: Element<'a, Message>, spot: Spot| {
        setting_row(name, desc, control, spot, mark)
    };
    let langs = &state.prefs.langs;
    fn tune(t: Tune) -> Message {
        Message::Video(VideoMsg::Tune(t))
    }
    let style = v.sub_style;
    sections(crate::settings_order::PLAYER, s, |spot| match spot {
        Spot::Volume => line(
            s.default_volume,
            s.default_volume_d,
            lucidra_kit::slider::slider(0..=100, p.volume(), "%", move |v| {
                pm(PlayerMsg::Volume(v))
            }),
            spot,
        ),
        Spot::Skip => line(
            s.skip_interval,
            s.skip_interval_d,
            crate::lively::spread(
                state,
                crate::lively::Pick::Skip,
                &[(5u8, s.secs_5), (10u8, s.secs_10)],
                p.skip(),
                move |v| pm(PlayerMsg::Skip(v)),
            ),
            spot,
        ),
        Spot::MediaKeys => line(
            s.media_keys,
            s.media_keys_d,
            switch(s.media_keys, p.media_keys, s, Message::MediaKeys),
            spot,
        ),
        // hardware decoding, Auto (recommended) or Off (AC-VIDEO-12)
        Spot::Hwdec => line(
            s.hwdec,
            s.hwdec_d,
            control(lucidra_kit::dropdown::dropdown(
                &HWDEC,
                Some(match p.hwdec {
                    true => Hwdec::Auto,
                    false => Hwdec::Off,
                }),
                "",
                |h| Message::Hwdec(h == Hwdec::Auto),
            )),
            spot,
        ),
        // the next video starts by itself after the Up next card (AC-NV-2)
        Spot::AutoNext => line(
            s.nv_auto,
            s.nv_auto_d,
            switch(s.nv_auto, p.autoplay_next, s, |on| {
                Message::Video(crate::video::Msg::AutoNext(on))
            }),
            spot,
        ),
        Spot::BarStyle => line(
            s.bar_style,
            s.bar_style_d,
            crate::lively::spread(
                state,
                crate::lively::Pick::BarStyle,
                &[(BarStyle::Card, s.bar_card), (BarStyle::Wide, s.bar_wide)],
                p.bar,
                move |b| prefs(Prefs::BarStyle(b)),
            ),
            spot,
        ),
        Spot::ResumeMode => line(
            s.resume_mode,
            s.resume_mode_d,
            crate::lively::spread(
                state,
                crate::lively::Pick::ResumeMode,
                &[
                    (ResumeMode::Ask, s.resume_ask),
                    (ResumeMode::Always, s.resume_always),
                    (ResumeMode::Never, s.resume_never),
                ],
                v.resume_mode,
                move |m| prefs(Prefs::ResumeMode(m)),
            ),
            spot,
        ),
        Spot::KeepAwake => line(
            s.keep_awake,
            s.keep_awake_d,
            switch(s.keep_awake, v.keep_awake, s, move |on| {
                prefs(Prefs::KeepAwake(on))
            }),
            spot,
        ),
        Spot::SubLang => line(
            s.sub_lang,
            s.sub_lang_d,
            control(lucidra_kit::dropdown::dropdown(
                &langs.sub,
                crate::prefs::langs::chosen(&langs.sub, &v.sub_lang),
                "",
                move |l| prefs(Prefs::SubLang(l.stored())),
            )),
            spot,
        ),
        Spot::AudioLang => line(
            s.audio_lang,
            s.audio_lang_d,
            control(lucidra_kit::dropdown::dropdown(
                &langs.audio,
                crate::prefs::langs::chosen(&langs.audio, &v.audio_lang),
                "",
                move |l| prefs(Prefs::AudioLang(l.stored())),
            )),
            spot,
        ),
        Spot::Smooth => line(
            s.p_smooth,
            s.p_smooth_d,
            switch(s.p_smooth, v.smooth, s, |on| tune(Tune::Smooth(on))),
            spot,
        ),
        Spot::KeepLinks => line(
            s.lk_remember,
            s.lk_remember_d,
            switch(s.lk_remember, v.keep_links, s, |on| {
                Message::Link(crate::app::links::LinkMsg::Remember(on))
            }),
            spot,
        ),
        Spot::SubSize => column![
            container(preview(v, s)).padding(Padding::ZERO.top(8.0).bottom(4.0)),
            line(
                s.st_sub_size,
                s.st_sub_size_d,
                track(&film_look::SIZES, v.sub_size, |x| {
                    Message::Video(VideoMsg::SubSize(x))
                }),
                spot,
            ),
        ]
        .spacing(4)
        .into(),
        Spot::SubColour => line(
            s.st_sub_colour,
            s.st_sub_colour_d,
            control(
                container(film_look::colours(v.sub_style, s))
                    .width(Fill)
                    .align_x(dir::end()),
            ),
            spot,
        ),
        Spot::SubBehind => line(
            s.st_sub_behind,
            s.st_sub_behind_d,
            track(
                &[(false, s.p_outline), (true, s.p_box)],
                v.sub_style.boxed,
                move |boxed| tune(Tune::Style(SubStyle { boxed, ..style })),
            ),
            spot,
        ),
        Spot::SubPlace => line(
            s.st_sub_place,
            s.st_sub_place_d,
            track(
                &[(false, s.p_bottom), (true, s.p_top)],
                v.sub_style.top,
                move |top| tune(Tune::Style(SubStyle { top, ..style })),
            ),
            spot,
        ),
        Spot::Equaliser => column![
            line(
                s.p_equaliser,
                s.st_eq_d,
                switch(s.p_equaliser, v.equaliser.on, s, |on| {
                    tune(Tune::Equaliser(on))
                }),
                spot,
            ),
            equaliser(state, s),
        ]
        .spacing(4)
        .into(),
        Spot::Output => line(
            s.p_play_on,
            s.st_out_d,
            control(lucidra_kit::dropdown::dropdown(
                &state.sample.outputs,
                Some(Output {
                    name: v.audio_device.clone(),
                    words: match state.video.output_label(&v.audio_device) {
                        // (chosen before, not here now: what it was is all there is to say)
                        "" if !v.audio_device.is_empty() => v.audio_device.clone(),
                        "" => s.p_out_system.to_string(),
                        words => words.to_string(),
                    },
                }),
                "",
                |o: Output| tune(Tune::Output(o.name)),
            )),
            spot,
        ),
        Spot::Gapless => line(
            s.gapless,
            s.gapless_d,
            switch(s.gapless, p.gapless, s, move |on| {
                pm(PlayerMsg::Gapless(on))
            }),
            spot,
        ),
        Spot::ReplayGain => line(
            s.replaygain,
            s.replaygain_d,
            crate::lively::spread(
                state,
                crate::lively::Pick::ReplayGain,
                &[
                    (ReplayGain::Off, s.off),
                    (ReplayGain::Track, s.rg_track),
                    (ReplayGain::Album, s.rg_album),
                ],
                p.replaygain,
                move |rg| pm(PlayerMsg::ReplayGain(rg)),
            ),
            spot,
        ),
        _ => Space::new().into(),
    })
}

/// Choices side by side in a row's control column.
fn track<'a, T: Copy + PartialEq + 'a>(
    options: &[(T, &'a str)],
    now: T,
    on: impl Fn(T) -> Message + 'a,
) -> Element<'a, Message> {
    lucidra_kit::segmented::segmented(options, now, now, 1.0, on)
}

/// A subtitle as it will look, on a piece of sea and sky.
fn preview<'a>(v: &lucidra_core::settings::Video, s: &'static Strings) -> Element<'a, Message> {
    const H: f32 = 150.0;
    let style = v.sub_style;
    let [r, g, b] = style.colour.rgb();
    let role = lucidra_kit::tokens::Role {
        size: 19.0 * v.sub_size.scale() as f32,
        weight: iced::font::Weight::Bold,
        mono: false,
    };
    let words = |colour: Color| text::text(role, s.st_sub_preview).color(colour);
    let line = words(Color::from_rgb8(r, g, b));
    let shown: Element<'a, Message> = match style.boxed {
        true => container(line)
            .padding([2.0, 10.0])
            .style(|_| {
                container::Style::default()
                    .background(Color::from_rgba8(0, 0, 0, 0.6))
                    .border(Border::default().rounded(4))
            })
            .into(),
        // (iced draws no outline: the words in black round about, a step off each way)
        false => {
            let mut layers = stack![container(words(Color::TRANSPARENT)).padding(2)];
            for (x, y) in [
                (0, 0),
                (1, 0),
                (2, 0),
                (0, 1),
                (2, 1),
                (0, 2),
                (1, 2),
                (2, 2),
            ] {
                layers = layers.push(container(words(Color::BLACK)).padding(Padding {
                    left: x as f32,
                    top: y as f32,
                    ..Padding::ZERO
                }));
            }
            layers.push(container(line).padding(1)).into()
        }
    };
    let place = match style.top {
        true => iced::alignment::Vertical::Top,
        false => iced::alignment::Vertical::Bottom,
    };
    container(shown)
        .width(Fill)
        .height(H)
        .center_x(Fill)
        .align_y(place)
        .padding(14)
        .style(|_| {
            let sky = iced::gradient::Linear::new(iced::Radians(std::f32::consts::PI))
                .add_stop(0.0, Color::from_rgb8(120, 176, 214))
                .add_stop(0.49, Color::from_rgb8(201, 222, 232))
                .add_stop(0.5, Color::from_rgb8(58, 122, 158))
                .add_stop(1.0, Color::from_rgb8(22, 62, 92));
            container::Style::default()
                .background(iced::Background::Gradient(sky.into()))
                .border(Border::default().rounded(12))
        })
        .into()
}

/// The curve under the equaliser's switch, and the sea to hear it with.
fn equaliser<'a>(state: &'a State, s: &'static Strings) -> Element<'a, Message> {
    let on = state.sample.on;
    // (the row's own width at the usual window, less in a small one: the dialog, its list of pages and the
    // paddings take the rest)
    let width = (state.window_size.width - 640.0).clamp(280.0, 640.0);
    let hear = setting_line(
        s.st_sample,
        lucidra_kit::button::regular(
            if on {
                s.st_sample_stop
            } else {
                s.st_sample_play
            },
            false,
            Some(Message::Sample(crate::sample::Msg::Toggle)),
        ),
    );
    column![
        container(film_look::curve(state, s, width)).center_x(Fill),
        hear
    ]
    .spacing(4)
    .width(Fill)
    .into()
}

/// A quiet line of words and its button.
fn setting_line<'a>(words: &'a str, end: Element<'a, Message>) -> Element<'a, Message> {
    container(
        dir::row([
            container(sub(DESC, words))
                .width(Fill)
                .align_x(dir::start())
                .into(),
            end,
        ])
        .spacing(16)
        .align_y(Center),
    )
    .padding(MARK_PAD)
    .into()
}

/// Settings › Viewer (`SettingsViewer-v02`, AC-SET2-1): Browsing and Slideshow, built from
/// `settings_order::VIEWER`.
pub(super) fn viewer<'a>(
    state: &'a State,
    mark: Option<(Spot, f32)>,
    s: &'static Strings,
) -> Vec<Element<'a, Message>> {
    let v = &state.settings.viewer;
    let line = |name: &'a str, desc: &'a str, control: Element<'a, Message>, spot: Spot| {
        setting_row(name, desc, control, spot, mark)
    };
    sections(crate::settings_order::VIEWER, s, |spot| match spot {
        Spot::LoopEnds => line(
            s.loop_ends,
            s.loop_ends_d,
            switch(s.loop_ends, v.loop_ends, s, Message::ViewerLoop),
            spot,
        ),
        Spot::KeepZoom => line(
            s.keep_zoom,
            s.keep_zoom_d,
            switch(s.keep_zoom, v.lock_zoom, s, |on| {
                Message::Prefs(Prefs::KeepZoom(on))
            }),
            spot,
        ),
        Spot::OpeningSize => line(
            s.opening_size,
            s.opening_size_d,
            crate::lively::spread(
                state,
                crate::lively::Pick::OpeningSize,
                &[
                    (ViewerZoom::Fit, s.v_fit),
                    (ViewerZoom::Fill, s.v_fill),
                    (ViewerZoom::Actual, s.m_actual_size),
                ],
                v.zoom_mode,
                |z| Message::Prefs(Prefs::OpeningSize(z)),
            ),
            spot,
        ),
        Spot::SlideshowInterval => line(
            s.ss_interval,
            s.ss_interval_d,
            control(lucidra_kit::dropdown::dropdown(
                &INTERVALS,
                Some(Interval(v.slideshow_interval)),
                "",
                |i| Message::ViewerSlideshowInterval(i.0),
            )),
            spot,
        ),
        Spot::SlideshowShuffle => line(
            s.ss_shuffle,
            s.ss_shuffle_d,
            switch(
                s.ss_shuffle,
                v.slideshow_shuffle,
                s,
                Message::ViewerSlideshowShuffle,
            ),
            spot,
        ),
        Spot::SlideshowTransition => line(
            s.ss_transition,
            s.ss_transition_d,
            crate::lively::spread(
                state,
                crate::lively::Pick::SlideshowTransition,
                &[
                    (SlideshowTransition::Fade, s.ss_fade),
                    (SlideshowTransition::None, s.ss_none),
                ],
                v.slideshow_transition,
                Message::ViewerSlideshowTransition,
            ),
            spot,
        ),
        _ => Space::new().into(),
    })
}

/// Settings › Viewer › Slideshow interval choices (AC-SS-3).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Interval(u8);

const INTERVALS: [Interval; 5] = [
    Interval(SLIDESHOW_INTERVALS[0]),
    Interval(SLIDESHOW_INTERVALS[1]),
    Interval(SLIDESHOW_INTERVALS[2]),
    Interval(SLIDESHOW_INTERVALS[3]),
    Interval(SLIDESHOW_INTERVALS[4]),
];

impl std::fmt::Display for Interval {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(crate::view::viewer::interval_label(
            self.0,
            crate::i18n::s(),
        ))
    }
}

/// Settings › Player › Hardware decoding's choices (the canvas's dropdown).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Hwdec {
    Auto,
    Off,
}

pub(super) const HWDEC: [Hwdec; 2] = [Hwdec::Auto, Hwdec::Off];

impl std::fmt::Display for Hwdec {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let s = crate::i18n::s();
        f.write_str(match self {
            Hwdec::Auto => s.hwdec_auto,
            Hwdec::Off => s.off,
        })
    }
}

/// The kit theme a mode shows with the current picks.
pub(super) fn pick(state: &State, mode: themes::Mode, os_dark: bool) -> &'static Theme {
    let a = &state.settings.appearance;
    themes::resolve(mode, &a.dark_theme, &a.light_theme, os_dark)
}
