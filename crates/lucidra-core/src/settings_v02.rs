// SPDX-License-Identifier: GPL-3.0-or-later
//! Settings v0.2 (docs/specs/settings-v02.md): the choices General, Player and Viewer gained, the
//! close-behaviour migration, and the one reset.
use serde::{Deserialize, Serialize};

use crate::settings::{Appearance, General, Library, Player, Settings, Video, Viewer};

/// General › When you close the window.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Close {
    /// ✕ hides the window while something keeps running (music); else it quits.
    #[default]
    Tray,
    /// ✕ always quits.
    Quit,
}

/// How long the Trash keeps what it takes (days): fixed, shown read-only in Settings › Library.
/// One source; the Trash page (TRASH-1) reads it too.
pub const TRASH_KEEP_DAYS: u32 = 30;

/// General › Open files in: where a photo or video opens from the file manager.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum OpenIn {
    #[default]
    Viewer,
    Library,
}

/// Player › Resume playback: what a film left half way does when it opens again.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ResumeMode {
    #[default]
    Ask,
    Always,
    Never,
}

/// Player › Player controls: how the bar over a film looks (owner 2026-12-23).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum BarStyle {
    /// A floating glass card, play in its middle.
    #[default]
    Card,
    /// Over the film's foot, the seek bar as wide as the window.
    Wide,
}

/// The size of a film's subtitles.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SubSize {
    Small,
    #[default]
    Medium,
    Large,
    XLarge,
}

impl SubSize {
    pub const ALL: [SubSize; 4] = [
        SubSize::Small,
        SubSize::Medium,
        SubSize::Large,
        SubSize::XLarge,
    ];

    /// Against the film's own (or mpv's) size.
    pub fn scale(self) -> f64 {
        match self {
            SubSize::Small => 0.75,
            SubSize::Medium => 1.0,
            SubSize::Large => 1.35,
            SubSize::XLarge => 1.75,
        }
    }
}

impl General {
    /// What ✕ does.
    pub fn close(&self) -> Close {
        self.close
    }
}

impl Settings {
    /// A file from before v0.2 has no `general.close`: the legacy "Keep playing music when the
    /// window is closed" (`player.background_music`) decides it (AC-SET2-2). `text` is the file
    /// as read. Nothing else reads `Player::background_music`.
    pub(crate) fn migrate_close(&mut self, text: &str) {
        let Ok(table) = text.parse::<toml::Table>() else {
            return;
        };
        let has = |t: &str, k: &str| table.get(t).and_then(|v| v.get(k));
        if has("general", "close").is_none() && !self.player.background_music {
            self.general.close = Close::Quit;
        }
    }

    /// Back to the defaults, keeping state and data (AC-SET2-5). Every field is named here with
    /// no `..`: a new settings field does not compile until it is classified as kept or reset.
    pub fn reset(&mut self) {
        let Settings {
            appearance,
            window: _,
            sidebar: _,
            player,
            viewer,
            video,
            library,
            general,
            last_route: _,
            // (the welcome guide's record is state: a reset does not bring the guide back)
            onboarding: _,
            smart,
            // (connected servers are data, as the library's folders)
            servers: _,
        } = self;
        *smart = Default::default();
        // (the language and Auto's last percent are kept)
        let Appearance {
            mode,
            light_theme,
            dark_theme,
            language: _,
            reduce_motion,
            density,
            interface_size,
            auto_percent: _,
            reduce_transparency,
            glass,
        } = appearance;
        let d = Appearance::default();
        *mode = d.mode;
        *light_theme = d.light_theme;
        *dark_theme = d.dark_theme;
        *reduce_motion = d.reduce_motion;
        *density = d.density;
        *interface_size = d.interface_size;
        *reduce_transparency = d.reduce_transparency;
        *glass = d.glass;
        // (the queue, where it was, the shuffle, the corner and the rest are state)
        let Player {
            gapless,
            replaygain,
            volume,
            muted: _,
            skip_seconds,
            shuffle: _,
            repeat: _,
            queue: _,
            queue_index: _,
            queue_position: _,
            hwdec,
            media_keys,
            background_music,
            autoplay_next,
            corner: _,
            panel: _,
            stopped: _,
            recent: _,
            bar,
        } = player;
        let d = Player::default();
        *gapless = d.gapless;
        *replaygain = d.replaygain;
        *volume = d.volume;
        *skip_seconds = d.skip_seconds;
        *hwdec = d.hwdec;
        *media_keys = d.media_keys;
        *background_music = d.background_music;
        *autoplay_next = d.autoplay_next;
        *bar = d.bar;
        *viewer = Viewer::default();
        let Video {
            resume: _,
            subtitles: _,
            resume_mode,
            keep_awake,
            sub_lang,
            audio_lang,
            speed: _,
            sub_size,
            sub_style,
            equaliser,
            audio_device,
            even,
            smooth,
            clips: _,
            keep_links,
            links: _,
        } = video;
        let d = Video::default();
        *resume_mode = d.resume_mode;
        *keep_awake = d.keep_awake;
        *sub_lang = d.sub_lang;
        *audio_lang = d.audio_lang;
        *sub_size = d.sub_size;
        *sub_style = d.sub_style;
        *equaliser = d.equaliser;
        *audio_device = d.audio_device;
        *even = d.even;
        *smooth = d.smooth;
        *keep_links = d.keep_links;
        *library = Library::default();
        let General {
            start_last,
            recent_searches: _,
            open_at_login,
            close,
            open_in,
            update_check,
            ask_trash,
            saver,
        } = general;
        let d = General::default();
        *start_last = d.start_last;
        *open_at_login = d.open_at_login;
        *close = d.close;
        *open_in = d.open_in;
        *update_check = d.update_check;
        *ask_trash = d.ask_trash;
        *saver = d.saver;
    }
}

#[cfg(test)]
#[path = "settings_v02_tests.rs"]
mod tests;
