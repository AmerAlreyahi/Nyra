// Composition ported from OpenCircle (https://github.com/AmerAlreyahi/OpenCircle), src/features/settings/window.rs and pages/appearance.rs. MIT License, Copyright (c) 2026 Amer Zuher Alreyahi — see LICENSES/MIT-OpenCircle.txt. Lucidra modifications: GPL-3.0-or-later.
//! The Player and Viewer pages (docs/specs/settings-v02.md).

use super::*;
use crate::prefs::Msg as Prefs;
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
