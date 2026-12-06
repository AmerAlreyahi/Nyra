// SPDX-License-Identifier: GPL-3.0-or-later
//! Now playing on the Music page and the bar docked under the other pages
//! (docs/specs/audio-player.md AC-AUDIO-6/7): the kit's `now_playing` parts, fed by the app's
//! player state. Pure: no IO, no clock.
use iced::widget::{container, stack};
use iced::{Element, Fill, Padding};
use lucidra_core::settings::ReplayGain;
use lucidra_kit::dir;
use lucidra_kit::empty_state::{self, EmptyState};
use lucidra_kit::error_card::{self, ErrorCard};
use lucidra_kit::floating_card;
use lucidra_kit::icon::Icon;
use lucidra_kit::now_playing::{
    self, Dock, DockWords, Press, Queue, Repeat as KitRepeat, Row, Stage, Words,
};
use lucidra_kit::scrubber::{Hover, Scrubber};
use lucidra_kit::tokens::player as p;
use lucidra_kit::waveform::{Detail, Waveform};

use crate::app::{Message, State};
use crate::i18n::Strings;
use crate::player::{Failure, Msg, Player, Track};

fn on(press: Press) -> Message {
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

fn repeat(pl: &Player) -> KitRepeat {
    match pl.queue.repeat() {
        lucidra_player::Repeat::Off => KitRepeat::Off,
        lucidra_player::Repeat::All => KitRepeat::All,
        lucidra_player::Repeat::One => KitRepeat::One,
    }
}

/// The track shown: the current one, else the first.
fn shown(pl: &Player) -> Option<&Track> {
    pl.current().or_else(|| pl.queue.get(0))
}

/// The scrubber for the state (`--:--` until the length is known).
fn progress<'a>(pl: &Player) -> Scrubber<'a, Message> {
    let duration = pl.duration.unwrap_or(0.0) as f32;
    let mut sc = Scrubber::new(duration, pl.position as f32)
        .handle(pl.hover.is_some())
        .on_seek(|t| Message::Player(Msg::Seek(t)))
        .on_hover(|h| Message::Player(Msg::Hover(h)));
    if let Some(at) = pl.hover {
        sc = sc.hover(Hover {
            at,
            chapter: None,
            thumb: None,
        });
    }
    sc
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

/// The Music page in place of the content card: Now playing (stage + queue cards), or
/// nothing playing.
pub fn music<'a>(state: &'a State, s: &'static Strings) -> Element<'a, Message> {
    let pl = &state.player;
    let Some(track) = shown(pl) else {
        return nothing_playing(pl, s);
    };
    let narrow = state.window_size.width < p::NARROW_W;
    let stage_content: Element<'a, Message> = match &pl.failure {
        Some(f) => failure(f, pl.details, s),
        None => stage(state, track, s),
    };
    let stage_content = match narrow {
        false => stage_content,
        true => stack![
            stage_content,
            container(now_playing::queue_toggle(pl.queue_open, words(s), on))
                .width(Fill)
                .align_x(dir::end())
                .padding(p::TOGGLE_INSET),
        ]
        .into(),
    };
    let tint = track.art_key().and_then(|k| pl.row_art(k)).map(|a| a.tint);
    let stage_card = now_playing::stage_card(stage_content, tint);
    match (narrow, pl.queue_open) {
        (false, _) => now_playing::cards(stage_card, Some(queue(pl, state.window_size.height, s))),
        // ponytail: the narrow window swaps the stage for the queue instead of a slide-over;
        // make it the kit's slide_over once the Player window (video PR) has one.
        (true, true) => floating_card::floating_card(stack![
            queue(pl, state.window_size.height, s),
            container(now_playing::queue_toggle(true, words(s), on))
                .width(Fill)
                .align_x(dir::end())
                .padding(Padding {
                    top: p::TOGGLE_INSET,
                    right: p::TOGGLE_ROOM,
                    bottom: 0.0,
                    left: p::TOGGLE_ROOM,
                })
        ])
        .width(Fill)
        .height(Fill)
        .into(),
        (true, false) => now_playing::cards(stage_card, None),
    }
}

/// The art's side for the window (`ART`, `ART_WIDE` on a large window; never more than the
/// stage card leaves for it).
pub fn art_px(state: &State) -> f32 {
    let size = state.window_size;
    let want = match size.width >= p::WIDE.0 && size.height >= p::WIDE.1 {
        true => p::ART_WIDE,
        false => p::ART,
    };
    // the stage card: the window less the title bar and the gutter
    let card_h = size.height
        - lucidra_kit::tokens::settings::HEADER
        - 2.0 * lucidra_kit::tokens::settings::GUTTER;
    want.min(card_h - p::STAGE_ROOM).max(p::ART_MIN)
}

fn stage<'a>(state: &'a State, t: &'a Track, s: &'static Strings) -> Element<'a, Message> {
    let pl = &state.player;
    let art = pl
        .stage_art
        .as_ref()
        .and_then(|(k, h)| (t.art_key() == Some(k.as_str())).then(|| h.clone()));
    now_playing::stage(
        Stage {
            art,
            art_px: art_px(state),
            title: &t.title,
            artist: t.artist().unwrap_or(s.unknown_artist),
            album: t.album().unwrap_or(s.unknown_album),
            year: t.year.as_deref(),
            // the waveform (flat until its peaks are computed, or for a format without them)
            progress: Waveform::new(
                pl.wave(&t.path),
                pl.duration.unwrap_or(0.0) as f32,
                pl.position as f32,
            )
            .on_seek(|at| Message::Player(Msg::Seek(at)))
            .view(),
            details: details(state, t, s),
            playing: pl.playing(),
            shuffle: pl.queue.shuffle(),
            repeat: repeat(pl),
            favourite: t.favourite,
            volume: state.settings.player.volume(),
            previous: pl.has_previous(),
            words: words(s),
        },
        on,
    )
}

/// The queue card's content (`Up next` with the summary, the rows, Clear queue).
/// Only the rows on screen are built (a 10,000-track queue costs what a screenful does).
fn queue<'a>(pl: &'a Player, height: f32, s: &'static Strings) -> Element<'a, Message> {
    let total = pl.queue.len();
    let (start, count) = now_playing::visible_rows(pl.queue_scroll, height, total);
    let rows = (pl.queue.items()[start..start + count].iter())
        .map(|t| Row {
            art: t
                .art_key()
                .and_then(|k| pl.row_art(k))
                .map(|a| a.row.clone()),
            title: &t.title,
            artist: t.artist().unwrap_or(s.unknown_artist),
            seconds: t.seconds().unwrap_or(0.0).round() as u32,
            failed: t.failed,
        })
        .collect();
    now_playing::queue(
        Queue {
            rows,
            start,
            total,
            current: pl.queue.current().unwrap_or(usize::MAX),
            focused: pl.focus,
            summary: crate::player::summary(&pl.queue, s),
            words: words(s),
        },
        on,
    )
}

/// Nothing queued: the kit render's empty state (`player-now-playing-empty`). "Go to Music" is
/// left out: this is the Music page.
fn nothing_playing<'a>(pl: &'a Player, s: &'static Strings) -> Element<'a, Message> {
    let body: Element<'a, Message> = match &pl.failure {
        Some(f) => failure(f, pl.details, s),
        None => empty_state::placed(empty_state::empty_state(EmptyState {
            glyph: Icon::Music,
            headline: s.nothing_playing,
            body: s.nothing_playing_d,
            primary: Some((s.open_music, Message::Player(Msg::OpenFiles))),
            secondary: None,
            keys: &["Ctrl", "O"],
        })),
    };
    floating_card::floating_card(body)
        .width(Fill)
        .height(Fill)
        .into()
}

/// The error card (AC-AUDIO-10 / 11), centred in the stage.
fn failure<'a>(f: &'a Failure, open: bool, s: &'static Strings) -> Element<'a, Message> {
    let (hint, detail) = match f {
        Failure::Missing(why) => (s.err_missing_hint, why.as_str()),
        Failure::Start(why) => (s.err_start_hint, why.as_str()),
        Failure::Unplayable(why) => (s.err_unplayable_hint, why.as_str()),
    };
    let headline = match f {
        Failure::Unplayable(_) => s.err_unplayable,
        _ => s.err_audio,
    };
    let card = error_card::error_card(ErrorCard {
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

/// The bar docked at the bottom of the content card while something is queued (every page
/// but Music).
pub fn dock<'a>(state: &'a State, s: &'static Strings) -> Option<Element<'a, Message>> {
    let pl = &state.player;
    let t = shown(pl)?;
    Some(now_playing::dock(
        Dock {
            art: t
                .art_key()
                .and_then(|k| pl.row_art(k))
                .map(|a| a.row.clone()),
            title: &t.title,
            byline: t.byline.as_deref().unwrap_or(s.unknown_artist),
            progress: progress(pl),
            position: pl.position as f32,
            duration: pl.duration.unwrap_or(0.0) as f32,
            playing: pl.playing(),
            shuffle: pl.queue.shuffle(),
            repeat: repeat(pl),
            previous: pl.has_previous(),
            volume: state.settings.player.volume(),
            words: words(s),
            dock_words: DockWords {
                volume: s.volume,
                queue: s.w_queue,
                open: s.open_now_playing,
            },
        },
        on,
    ))
}
