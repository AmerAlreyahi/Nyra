// Composition ported from OpenCircle (https://github.com/AmerAlreyahi/OpenCircle), src/features/settings/window.rs and pages/appearance.rs. MIT License, Copyright (c) 2026 Amer Zuher Alreyahi — see LICENSES/MIT-OpenCircle.txt. Lucidra modifications: GPL-3.0-or-later.
//! The Player and Viewer pages.

use super::*;
use iced::widget::column;

/// Player (AC-AUDIO-8, AC-VIDEO-12): the canvas `SettingsModal-Player`'s Video group (hardware
/// decoding) and its Audio group (gapless, ReplayGain, the volume, the skip interval), a row
/// each.
pub(super) fn player<'a>(
    state: &'a State,
    mark: Option<(Spot, f32)>,
    s: &'static Strings,
) -> Vec<Element<'a, Message>> {
    let p = &state.settings.player;
    let pm = |m: PlayerMsg| Message::Player(m);
    let line = |name: &'a str, desc: &'a str, control: Element<'a, Message>, spot: Spot| {
        markable(
            dir::row([
                column![text::text(CHOICE, name), lines(sub(DESC, desc))]
                    .spacing(2)
                    .width(Fill)
                    .align_x(dir::start())
                    .into(),
                control,
            ])
            .spacing(16)
            .align_y(Center),
            marked_by(mark, spot),
        )
    };
    let gapless = line(
        s.gapless,
        s.gapless_d,
        container(segmented::boolean(
            s.gapless,
            [s.off, s.on],
            p.gapless,
            move |on| pm(PlayerMsg::Gapless(on)),
        ))
        .width(56)
        .into(),
        Spot::Gapless,
    );
    let gain = line(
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
        Spot::ReplayGain,
    );
    let volume = line(
        s.default_volume,
        s.default_volume_d,
        lucidra_kit::slider::slider(0..=100, p.volume(), "%", move |v| pm(PlayerMsg::Volume(v))),
        Spot::Volume,
    );
    let skip = line(
        s.skip_interval,
        s.skip_interval_d,
        crate::lively::spread(
            state,
            crate::lively::Pick::Skip,
            &[(5u8, s.secs_5), (10u8, s.secs_10)],
            p.skip(),
            move |v| pm(PlayerMsg::Skip(v)),
        ),
        Spot::Skip,
    );
    let heading = |words: &'a str| {
        container(text::text(H2, words))
            .width(Fill)
            .align_x(dir::start())
            .padding(MARK_PAD)
    };
    // Video (AC-VIDEO-12): hardware decoding, Auto (recommended) or Off, as the canvas's
    // dropdown; resume, skip and keep-awake options of the canvas arrive with later PRs
    let hwdec = line(
        s.hwdec,
        s.hwdec_d,
        container(lucidra_kit::dropdown::dropdown(
            &HWDEC,
            Some(match p.hwdec {
                true => Hwdec::Auto,
                false => Hwdec::Off,
            }),
            "",
            |h| Message::Hwdec(h == Hwdec::Auto),
        ))
        .width(lucidra_kit::tokens::size::CONTROL_COLUMN)
        .into(),
        Spot::Hwdec,
    );
    vec![
        column![heading(s.sec_video), hwdec].spacing(4).into(),
        column![heading(s.sec_audio), gapless, gain, volume, skip]
            .spacing(4)
            .into(),
    ]
}

/// Settings › Viewer (AC-UXF-4): Loop at folder ends.
pub(super) fn viewer<'a>(
    state: &'a State,
    mark: Option<(Spot, f32)>,
    s: &'static Strings,
) -> Vec<Element<'a, Message>> {
    let on = state.settings.viewer.loop_ends;
    vec![markable(
        dir::row([
            column![
                text::text(CHOICE, s.loop_ends),
                lines(sub(DESC, s.loop_ends_d))
            ]
            .spacing(2)
            .width(Fill)
            .align_x(dir::start())
            .into(),
            container(segmented::boolean(
                s.loop_ends,
                [s.off, s.on],
                on,
                Message::ViewerLoop,
            ))
            .width(56)
            .into(),
        ])
        .spacing(16)
        .align_y(Center),
        marked_by(mark, Spot::LoopEnds),
    )]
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
