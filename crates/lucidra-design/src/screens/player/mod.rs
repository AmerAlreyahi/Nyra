// SPDX-License-Identifier: GPL-3.0-or-later
//! Player states (`docs/design/screens.md`, Review PR 1): the video Player with its floating
//! controls (shown, hidden, scrubber preview, menus, resume, A-B loop, error, narrow), the mini
//! player over a desktop, and the audio now-playing view.
use crate::{MIN, REVIEW, Screen, WIDE};

mod audio;
mod chrome;
mod mini;
mod video;

/// This group's screens, in review order.
pub fn screens() -> Vec<Screen> {
    vec![
        Screen::new("player", "controls", REVIEW, video::controls),
        Screen::new("player", "controls-wide", WIDE, video::controls_wide),
        Screen::new("player", "hidden", REVIEW, video::hidden),
        Screen::new("player", "scrub-hover", REVIEW, video::scrub_hover),
        Screen::new("player", "subtitles-menu", REVIEW, video::subtitles_menu),
        Screen::new("player", "audio-menu", REVIEW, video::audio_menu),
        Screen::new("player", "speed-menu", REVIEW, video::speed_menu),
        Screen::new("player", "resume", REVIEW, video::resume),
        Screen::new("player", "ab-loop", REVIEW, video::ab_loop),
        Screen::new("player", "error", REVIEW, video::error),
        Screen::new("player", "narrow", MIN, video::narrow),
        Screen::new("player", "mini-video", mini::DESKTOP_VIDEO, mini::video),
        Screen::new(
            "player",
            "mini-video-rest",
            mini::DESKTOP_VIDEO,
            mini::video_rest,
        ),
        Screen::new(
            "player",
            "mini-video-paused",
            mini::DESKTOP_VIDEO,
            mini::video_paused,
        ),
        Screen::new("player", "mini-audio", mini::DESKTOP_AUDIO, mini::audio),
        Screen::new("player", "now-playing", REVIEW, audio::now_playing),
        Screen::new("player", "now-playing-wide", WIDE, audio::now_playing_wide),
        Screen::new(
            "player",
            "now-playing-narrow",
            audio::NARROW,
            audio::now_playing_narrow,
        ),
        Screen::new(
            "player",
            "now-playing-empty",
            REVIEW,
            audio::now_playing_empty,
        ),
        Screen::new("player", "shortcuts", REVIEW, video::shortcuts),
    ]
}
