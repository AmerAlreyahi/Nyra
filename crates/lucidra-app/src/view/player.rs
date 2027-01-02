// SPDX-License-Identifier: GPL-3.0-or-later
//! The player's shared view parts (the song view, `song.rs`, and its Up next panel): the kit's
//! `now_playing` words and queue rows, the format line, the error card, fed by the app's player
//! state. The Music page's Now playing (AC-AUDIO-6) gave way to Recently played (owner
//! 2026-12-12, `music.rs`); the full-window song view is Now playing. Pure: no IO, no clock.
use iced::widget::container;
use iced::{Element, Fill};
use lucidra_core::settings::ReplayGain;
use lucidra_kit::error_card::{self, ErrorCard};
use lucidra_kit::now_playing::{self, ListMotion, Press, Queue, Repeat as KitRepeat, Row, Words};
use lucidra_kit::tokens::player as p;
use lucidra_kit::waveform::Detail;

use crate::app::{Message, State};
use crate::i18n::Strings;
use crate::player::{Failure, Msg, Player, Track};

pub(super) fn on(press: Press) -> Message {
    Message::Player(Msg::Press(press))
}

/// The kit's words in the UI language.
pub fn words(s: &'static Strings) -> Words {
    Words {
        shuffle: s.w_shuffle,
        previous: s.w_previous,
        play: s.w_play,
        pause: s.w_pause,
        next: s.w_next,
        repeat: s.w_repeat,
        mute: s.w_mute,
        favourite: s.w_favourite,
        up_next: s.up_next,
        more: s.w_more,
        queue: s.w_queue,
        clear: s.clear_queue,
    }
}

pub(super) fn repeat(pl: &Player) -> KitRepeat {
    match pl.queue.repeat() {
        lucidra_player::Repeat::Off => KitRepeat::Off,
        lucidra_player::Repeat::All => KitRepeat::All,
        lucidra_player::Repeat::One => KitRepeat::One,
    }
}

/// The track shown: the current one, else the first.
pub(super) fn shown(pl: &Player) -> Option<&Track> {
    pl.shown()
}

/// The format line (canvas NowPlaying.dc.html): `FLAC 24-bit · 96 kHz · ● Gapless · ReplayGain
/// album −6.2 dB`, each part only when known / on.
pub fn details(state: &State, t: &Track, s: &'static Strings) -> Vec<Detail> {
    let mut out = Vec::new();
    let Some(tags) = &t.tags else {
        return out;
    };
    let lossless = matches!(tags.codec, Some("FLAC" | "ALAC" | "WAV" | "AIFF"));
    match (tags.codec, tags.bit_depth.filter(|_| lossless)) {
        (Some(codec), Some(bits)) => {
            let bits = s.wf_bits.replacen("{}", &bits.to_string(), 1);
            out.push(Detail::Text(format!("{codec} {bits}")));
        }
        (Some(codec), None) => out.push(Detail::Text(codec.to_string())),
        _ => {}
    }
    if let Some(rate) = tags.sample_rate.filter(|r| *r > 0) {
        let khz = match rate % 1000 {
            0 => (rate / 1000).to_string(),
            _ => format!("{:.1}", f64::from(rate) / 1000.0),
        };
        out.push(Detail::Text(s.wf_khz.replacen("{}", &khz, 1)));
    }
    let p = &state.settings.player;
    if p.gapless {
        out.push(Detail::On(s.wf_gapless.to_string()));
    }
    // what mpv applies: the chosen mode's gain, album falling back to track
    let gain = match p.replaygain {
        ReplayGain::Off => None,
        ReplayGain::Track => tags.gain_track.map(|g| (s.wf_rg_track, g)),
        ReplayGain::Album => (tags.gain_album.map(|g| (s.wf_rg_album, g)))
            .or_else(|| tags.gain_track.map(|g| (s.wf_rg_track, g))),
    };
    if let Some((words, g)) = gain {
        let db = match g < 0.0 {
            true => format!("\u{2212}{:.1} dB", -g),
            false => format!("+{g:.1} dB"),
        };
        out.push(Detail::Text(words.replacen("{}", &db, 1)));
    }
    out
}

/// The queue in the floating panel: its tab already says "Up next", so the list's own head keeps
/// only the summary.
pub(super) fn queue_in_panel<'a>(
    pl: &'a Player,
    height: f32,
    now: std::time::Instant,
    s: &'static Strings,
) -> Element<'a, Message> {
    let w = Words {
        up_next: "",
        ..words(s)
    };
    queue_with(pl, height, now, s, w)
}

fn queue_with<'a>(
    pl: &'a Player,
    height: f32,
    now: std::time::Instant,
    s: &'static Strings,
    words: Words,
) -> Element<'a, Message> {
    // (rows: the list, or with shuffle on the play order from the playing song)
    let total = pl.queue.rows();
    let (start, count) = now_playing::visible_rows(pl.queue_scroll, height, total);
    let rows = (pl.queue.row_items().skip(start).take(count))
        .map(|t| Row {
            art: crate::covers::of_track(pl, t).cloned(),
            title: &t.title,
            artist: t.artist().unwrap_or(s.unknown_artist),
            seconds: t.seconds().unwrap_or(0.0).round() as u32,
            failed: t.failed,
        })
        .collect();
    let list = ListMotion {
        steps: (pl.list.steps().iter())
            .map(|st| now_playing::Step {
                k: st.k(now),
                change: st.change,
                leaving: st.leaving.as_ref().map(|(at, g)| {
                    (
                        *at,
                        Row {
                            art: g.art.clone(),
                            title: &g.title,
                            artist: &g.artist,
                            seconds: g.seconds,
                            failed: g.failed,
                        },
                    )
                }),
            })
            .collect(),
    };
    now_playing::queue_moving(
        Queue {
            rows,
            start,
            total,
            current: pl.queue.current_row().unwrap_or(usize::MAX),
            focused: pl.focus,
            summary: crate::player::summary(&pl.queue, s),
            words,
        },
        list,
        on,
    )
}

/// The error card (AC-AUDIO-10 / 11), centred in the stage.
pub(super) fn failure<'a>(f: &'a Failure, open: bool, s: &'static Strings) -> Element<'a, Message> {
    let (hint, detail) = match f {
        Failure::Missing(why) => (s.err_missing_hint, why.as_str()),
        Failure::Start(why) => (s.err_start_hint, why.as_str()),
        Failure::Server(why) => (s.srv_unreachable, why.as_str()),
        Failure::Unplayable(why) => (s.err_unplayable_hint, why.as_str()),
        // (said by a card over the page: `view::cd::trouble`)
        Failure::Disc { .. } => return iced::widget::Space::new().into(),
    };
    let headline = match f {
        Failure::Unplayable(_) | Failure::Server(_) => s.err_unplayable,
        _ => s.err_audio,
    };
    let card = error_card::error_card(ErrorCard {
        mark: lucidra_kit::icon::Icon::Alert,
        headline: headline.to_string(),
        hint: hint.to_string(),
        detail: detail.to_string(),
        width: p::ERROR_CARD_W,
        open,
        on_details: Message::Player(Msg::Details),
        fix: Some((s.try_again, Message::Player(Msg::Retry))),
        retry: None,
        words: error_card::Words {
            show: s.show_details,
            hide: s.hide_details,
            retry: s.try_again,
        },
    });
    container(container(card).width(p::ERROR_CARD_W))
        .center(Fill)
        .into()
}
