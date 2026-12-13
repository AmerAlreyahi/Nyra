// SPDX-License-Identifier: GPL-3.0-or-later
//! The user's settings file (`settings.toml` in the platform config dir), PLAN.md §5.3
//! "remember everything" and design spec §11.
//!
//! - **Load** once at startup, synchronously (one small file, before the first frame).
//!   A missing file, a missing dir or a file that does not parse gives the defaults, never a
//!   panic; a value of the wrong type falls back to its own default and keeps the rest.
//! - **Save** off the UI thread: [`Saver`] owns one thread that waits on a channel (no timer,
//!   no polling), keeps only the newest snapshot of a burst (debounce) and writes it
//!   atomically (temp file in the same folder, `fsync`, rename).
//!
//! The atomic write follows OpenCircle's `Config::save_to` (MIT, Copyright (c) 2026 Amer Zuher
//! Alreyahi, `LICENSES/MIT-OpenCircle.txt`).
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::time::Duration;

use serde::{Deserialize, Deserializer, Serialize};
use crate::zoom::Zoom;

/// Overrides the config folder (tests, a portable install).
pub const CONFIG_DIR_ENV: &str = "LUCIDRA_CONFIG_DIR";

/// `<platform config dir>/lucidra`: `$XDG_CONFIG_HOME/lucidra` (or `~/.config/lucidra`) on
/// Linux, `%APPDATA%\lucidra` on Windows, `~/Library/Application Support/lucidra` on macOS.
/// `LUCIDRA_CONFIG_DIR` wins when set. `None` when the OS reports no home at all.
pub fn config_dir() -> Option<PathBuf> {
    match std::env::var_os(CONFIG_DIR_ENV) {
        Some(dir) if !dir.is_empty() => Some(PathBuf::from(dir)),
        _ => dirs::config_dir().map(|d| d.join("lucidra")),
    }
}

/// The settings file: `config_dir()/settings.toml`.
pub fn settings_file() -> Option<PathBuf> {
    config_dir().map(|d| d.join("settings.toml"))
}

/// Appearance › Mode: Light, Dark, OLED (pure black, white accent, no borders: its own look) or
/// Auto (follows the OS). Light and Dark show their own colour theme (`Appearance::light_theme`,
/// `dark_theme`); Auto uses both. A file from before OLED says `system` for Auto.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ThemeMode {
    #[default]
    #[serde(alias = "system")]
    Auto,
    Light,
    Dark,
    Oled,
}

/// Density (design spec §7). Stored now; applied once the kit has a density scope.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Density {
    #[default]
    Comfortable,
    Compact,
}

/// How the chrome's glass looks (spec `docs/specs/glass-styles.md`); unknown values load as the
/// default.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum GlassStyle {
    /// Stained with the theme's accent.
    #[default]
    Tinted,
    /// The approved spike: full-resolution backdrop, today's material.
    Liquid,
    /// Near-black smoked glass with a lit rim.
    Smoked,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Appearance {
    #[serde(deserialize_with = "lenient")]
    pub mode: ThemeMode,
    /// The colour theme shown when it is light / dark (kit theme ids; the app falls back to
    /// Daylight / Sapphire for an id it does not know).
    #[serde(deserialize_with = "lenient_theme")]
    pub light_theme: String,
    #[serde(deserialize_with = "lenient_theme")]
    pub dark_theme: String,
    /// A UI language code (`en`, `ar`); the app falls back to English for one it lacks.
    #[serde(deserialize_with = "lenient")]
    pub language: String,
    #[serde(deserialize_with = "lenient")]
    pub reduce_motion: bool,
    #[serde(deserialize_with = "lenient")]
    pub density: Density,
    /// Interface size: Auto follows the screen (`scale::auto_percent`), else a percent.
    pub interface_size: crate::scale::InterfaceSize,
    /// The percent Auto gave on the last screen (the window opens at it: no jump at start).
    #[serde(deserialize_with = "lenient_auto")]
    pub auto_percent: u32,
    /// Reduce transparency: the chrome over media keeps its flat fill (no Liquid Glass).
    #[serde(deserialize_with = "lenient")]
    pub reduce_transparency: bool,
    /// Glass style (Settings › Appearance › Glass); unset until the user chooses one, then the
    /// theme's default (`glass_style`).
    #[serde(deserialize_with = "lenient", skip_serializing_if = "Option::is_none")]
    pub glass: Option<GlassStyle>,
}

impl Appearance {
    /// The glass look in use for the theme `theme_id`: the user's choice, else the theme's own
    /// (owner 2026-12-12: OLED, the theme of the OLED mode, is Smoked; every other theme is Tinted).
    pub fn glass_style(&self, theme_id: &str) -> GlassStyle {
        self.glass.unwrap_or(match theme_id {
            "oled" => GlassStyle::Smoked,
            _ => GlassStyle::Tinted,
        })
    }
}

/// A theme id; the three removed themes (themes-cleanup, 2026-12-12) read as their replacement, so
/// the next save writes the new name. Junk reads as "" (the app falls back to the default).
fn lenient_theme<'de, D: Deserializer<'de>>(d: D) -> Result<String, D::Error> {
    let id: String = lenient(d)?;
    Ok(match id.as_str() {
        "mica" => "sapphire".into(),
        "frost" => "daylight".into(),
        // (obsidian and midnight, the pure-black ids, are the OLED migration's: `migrate_oled`)
        _ if id.len() > MAX_THEME_ID => String::new(),
        _ => id,
    })
}

/// The longest theme id read back (the real ones are under 12 characters); a longer one is junk
/// and reads as "" instead of being written back on every save (review B8).
const MAX_THEME_ID: usize = 64;

/// Auto's last percent: junk reads as 100.
fn lenient_auto<'de, D: Deserializer<'de>>(d: D) -> Result<u32, D::Error> {
    let value = toml::Value::deserialize(d)?;
    Ok(u32::deserialize(value)
        .unwrap_or(100)
        .clamp(crate::scale::AUTO_MIN, crate::scale::AUTO_MAX))
}

impl Default for Appearance {
    fn default() -> Self {
        Appearance {
            mode: ThemeMode::Auto,
            light_theme: "daylight".into(),
            dark_theme: "sapphire".into(),
            language: "en".into(),
            reduce_motion: false,
            density: Density::Comfortable,
            interface_size: crate::scale::InterfaceSize::Auto,
            auto_percent: 100,
            reduce_transparency: false,
            glass: None,
        }
    }
}

/// The main window's last size (logical px) and position (screen px), and maximised state.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Window {
    #[serde(deserialize_with = "lenient")]
    pub width: f32,
    #[serde(deserialize_with = "lenient")]
    pub height: f32,
    #[serde(deserialize_with = "lenient")]
    pub x: Option<i32>,
    #[serde(deserialize_with = "lenient")]
    pub y: Option<i32>,
    #[serde(deserialize_with = "lenient")]
    pub maximized: bool,
}

impl Window {
    /// Design spec §10: the minimum window, and the review size as the default.
    pub const MIN: (f32, f32) = (720.0, 480.0);
    pub const DEFAULT: (f32, f32) = (1280.0, 800.0);
    /// Larger than any screen: a value past it is junk.
    const MAX: f32 = 16_384.0;

    /// The size to open at: the stored one when it is sane, else the default.
    pub fn size(&self) -> (f32, f32) {
        let ok = |v: f32, min: f32| v.is_finite() && (min..=Self::MAX).contains(&v);
        match ok(self.width, Self::MIN.0) && ok(self.height, Self::MIN.1) {
            true => (self.width, self.height),
            false => Self::DEFAULT,
        }
    }

    /// The position to open at, when both coordinates are stored and plausible.
    pub fn position(&self) -> Option<(i32, i32)> {
        let ok = |v: i32| (-(Self::MAX as i32)..=Self::MAX as i32).contains(&v);
        match (self.x, self.y) {
            (Some(x), Some(y)) if ok(x) && ok(y) => Some((x, y)),
            _ => None,
        }
    }
}

impl Default for Window {
    fn default() -> Self {
        Window {
            width: Self::DEFAULT.0,
            height: Self::DEFAULT.1,
            x: None,
            y: None,
            maximized: false,
        }
    }
}

/// The sidebar: collapsed to its icon rail, and the groups the user closed (by id).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Sidebar {
    #[serde(deserialize_with = "lenient")]
    pub collapsed: bool,
    #[serde(deserialize_with = "lenient")]
    pub closed_groups: Vec<String>,
}

/// The image viewer (docs/specs/image-viewer.md, AC-VIEW-8): the info panel open. (Its docked
/// mode was removed by the owner, 2026-12-07; an old file's `docked` key is ignored.)
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Viewer {
    #[serde(deserialize_with = "lenient")]
    pub info: bool,
    /// Next on the last photo goes to the first, and back (AC-UXF-4); on by default.
    #[serde(deserialize_with = "lenient_true")]
    pub loop_ends: bool,
    /// The zoom stays when the next / previous photo comes (AC-UXF-4).
    #[serde(deserialize_with = "lenient")]
    pub lock_zoom: bool,
}

impl Default for Viewer {
    fn default() -> Viewer {
        Viewer {
            info: false,
            loop_ends: true,
            lock_zoom: false,
        }
    }
}

/// The library grid's layout (docs/specs/library-1.md AC-LIB-10).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum GridLayout {
    #[default]
    Justified,
    Square,
}

/// The library (docs/specs/library-1.md): Settings › Library's scanning switch and cache size,
/// and the grid's layout. The library folders themselves live in the catalog (ADR 0013).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Library {
    /// Skip hidden and system folders while indexing (AC-LIB-3).
    #[serde(deserialize_with = "lenient_true")]
    pub skip_hidden: bool,
    /// The thumbnail cache's cap in GB (AC-LIB-6): one of [`Library::CACHE_GB`].
    #[serde(deserialize_with = "lenient_cache")]
    pub thumb_cache_gb: u8,
    #[serde(deserialize_with = "lenient")]
    pub layout: GridLayout,
    /// The Timeline's and the Videos page's zoom level (docs/specs/timeline-zoom.md AC-TZ-5).
    #[serde(deserialize_with = "lenient")]
    pub timeline_zoom: Zoom,
    #[serde(deserialize_with = "lenient")]
    pub videos_zoom: Zoom,
}

impl Library {
    /// The cache sizes Settings offers.
    pub const CACHE_GB: [u8; 5] = [1, 2, 4, 8, 16];

    /// The cap in bytes.
    pub fn cache_bytes(&self) -> u64 {
        u64::from(self.thumb_cache_gb) << 30
    }
}

impl Default for Library {
    fn default() -> Library {
        Library {
            skip_hidden: true,
            thumb_cache_gb: 4,
            layout: GridLayout::Justified,
            timeline_zoom: Zoom::Medium,
            videos_zoom: Zoom::Medium,
        }
    }
}

/// A cache size Settings offers, else the default 4 GB.
fn lenient_cache<'de, D: Deserializer<'de>>(d: D) -> Result<u8, D::Error> {
    let value = toml::Value::deserialize(d)?;
    Ok(u8::deserialize(value)
        .ok()
        .filter(|v| Library::CACHE_GB.contains(v))
        .unwrap_or(4))
}

/// Settings › Player › ReplayGain (mpv `replaygain`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ReplayGain {
    Off,
    Track,
    #[default]
    Album,
}

/// Repeat: off, the whole queue, one track (the player's and the settings file's).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Repeat {
    #[default]
    Off,
    All,
    One,
}

impl Repeat {
    /// Off → All → One → Off (the button and Alt+R).
    pub fn cycled(self) -> Repeat {
        match self {
            Repeat::Off => Repeat::All,
            Repeat::All => Repeat::One,
            Repeat::One => Repeat::Off,
        }
    }
}

/// The audio player (docs/specs/audio-player.md, AC-AUDIO-8): Settings › Player's audio
/// options, the volume, and where the queue was (restored paused at start).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Player {
    #[serde(deserialize_with = "lenient")]
    pub gapless: bool,
    #[serde(deserialize_with = "lenient")]
    pub replaygain: ReplayGain,
    /// The volume (0–100 %): where playback starts, and what the player's slider last set.
    /// (Junk gives the default 80, not a silent 0.)
    #[serde(deserialize_with = "lenient_volume")]
    pub volume: u8,
    #[serde(deserialize_with = "lenient")]
    pub muted: bool,
    /// ← / → and the skip keys: 5 or 10 s.
    #[serde(deserialize_with = "lenient")]
    pub skip_seconds: u8,
    #[serde(deserialize_with = "lenient")]
    pub shuffle: bool,
    #[serde(deserialize_with = "lenient")]
    pub repeat: Repeat,
    /// The queue's files (at most [`Player::MAX_QUEUE`]). An entry that is not text reads as
    /// "" (kept, so the index still points at the same track; the player skips it).
    /// ponytail: paths stored as UTF-8 text; a non-UTF-8 Linux file name is not remembered
    /// (it still plays). Store bytes once the library's database holds the queue.
    #[serde(deserialize_with = "lenient_paths")]
    pub queue: Vec<String>,
    /// The current track's index in `queue`, and how far into it (s).
    #[serde(deserialize_with = "lenient")]
    pub queue_index: Option<usize>,
    #[serde(deserialize_with = "lenient")]
    pub queue_position: f64,
    /// Settings › Player › Hardware decoding (video, AC-VIDEO-12).
    #[serde(deserialize_with = "lenient_true")]
    pub hwdec: bool,
    /// The bottom corner the floating player sits in (docs/specs/floating-player.md AC-FP-5).
    #[serde(deserialize_with = "lenient")]
    pub corner: Corner,
    /// The expanded player's Up next / Info panel is open (closed the first time, then
    /// remembered, like the Viewer's Info panel: AC-FP-8).
    #[serde(deserialize_with = "lenient")]
    pub panel: bool,
    /// × stopped the music: the restored queue does not show the floating player (AC-FP-4).
    #[serde(deserialize_with = "lenient")]
    pub stopped: bool,
    /// The songs played, newest first, at most [`Player::MAX_RECENT`]: the Music page's
    /// Recently played until the music library exists (owner 2026-12-12). Kept here, not in the
    /// catalog: this file is read before the first frame anyway, the list is small (~10 KB at
    /// most), and it works with the library off; the queue lives here too.
    #[serde(deserialize_with = "lenient_recent")]
    pub recent: Vec<Played>,
}

/// A song played (the Music page's Recently played).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Played {
    /// The file (UTF-8; see `Player::queue`'s note).
    pub path: String,
    /// The title shown (the tag's, else the file's name).
    #[serde(default)]
    pub title: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub artist: Option<String>,
    /// When it last started playing: seconds since 1970 (UTC).
    #[serde(default)]
    pub at: i64,
    /// The file its cover is read from (the song itself when the picture is embedded, else an
    /// image beside it) and the key the player caches covers under (one per album).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cover: Option<String>,
    #[serde(default)]
    pub embedded: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cover_key: Option<String>,
}

/// The floating player's bottom corner, in reading order: the end (bottom-right in LTR,
/// bottom-left in RTL) or the start.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Corner {
    #[default]
    End,
    Start,
}

impl Player {
    pub const MAX_QUEUE: usize = 2000;
    /// Songs Recently played keeps.
    pub const MAX_RECENT: usize = 50;

    /// Notes `played` as the newest (a song played before moves to the top; the oldest goes past
    /// the limit).
    pub fn played(&mut self, played: Played) {
        self.recent.retain(|r| r.path != played.path);
        self.recent.insert(0, played);
        self.recent.truncate(Self::MAX_RECENT);
    }

    /// A remembered position past this (s) is junk and starts the track at 0.
    pub const MAX_POSITION: f64 = 7.0 * 24.0 * 3600.0;
    pub const SKIPS: [u8; 2] = [5, 10];

    /// The skip interval (s), 5 for a value that is not one of [`Player::SKIPS`].
    pub fn skip(&self) -> u8 {
        match Self::SKIPS.contains(&self.skip_seconds) {
            true => self.skip_seconds,
            false => 5,
        }
    }

    /// The volume, at most 100.
    pub fn volume(&self) -> u8 {
        self.volume.min(100)
    }

    /// The remembered place in the queue: its index when it points into the queue, and a
    /// position that is a real, non-negative number.
    pub fn resume(&self) -> Option<(usize, f64)> {
        let i =
            (self.queue_index).filter(|&i| i < self.queue.len() && !self.queue[i].is_empty())?;
        // (a week is longer than any track: a larger number is junk)
        let at = match self.queue_position.is_finite()
            && (0.0..Self::MAX_POSITION).contains(&self.queue_position)
        {
            true => self.queue_position,
            false => 0.0,
        };
        Some((i, at))
    }
}

impl Default for Player {
    fn default() -> Self {
        Player {
            gapless: true,
            replaygain: ReplayGain::Album,
            volume: 80,
            muted: false,
            skip_seconds: 5,
            shuffle: false,
            repeat: Repeat::Off,
            queue: Vec::new(),
            queue_index: None,
            queue_position: 0.0,
            hwdec: true,
            corner: Corner::End,
            panel: false,
            stopped: false,
            recent: Vec::new(),
        }
    }
}

/// Where a film was left (AC-VIDEO-9).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Resume {
    /// The film's path (UTF-8; see `Player::queue`'s note).
    pub path: String,
    /// Seconds into it.
    pub at: f64,
}

/// The video player: where films were left, the newest first (AC-VIDEO-9). No network: one
/// list in this file, at most [`Video::MAX_RESUME`] films.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Video {
    #[serde(deserialize_with = "lenient_resume")]
    pub resume: Vec<Resume>,
    /// Subtitles were on at the last film (AC-UXF-5): the next one shows its preferred track.
    #[serde(deserialize_with = "lenient")]
    pub subtitles: bool,
    /// The preferred subtitle / audio language (the track's own code, `eng`; empty: none).
    #[serde(deserialize_with = "lenient")]
    pub sub_lang: String,
    #[serde(deserialize_with = "lenient")]
    pub audio_lang: String,
    /// The playback speed of the last film (0.25–4; junk reads as 1).
    #[serde(deserialize_with = "lenient_speed")]
    pub speed: f64,
}

impl Default for Video {
    fn default() -> Video {
        Video {
            resume: Vec::new(),
            subtitles: false,
            sub_lang: String::new(),
            audio_lang: String::new(),
            speed: 1.0,
        }
    }
}

impl Video {
    pub const MAX_RESUME: usize = 100;

    /// Where `path` was left (a real, non-negative number of seconds).
    pub fn resume_at(&self, path: &str) -> Option<f64> {
        self.resume
            .iter()
            .find(|r| r.path == path)
            .map(|r| r.at)
            .filter(|at| at.is_finite() && (0.0..Player::MAX_POSITION).contains(at))
    }

    /// Remembers `path` at `at` (newest first; the oldest goes past the limit), or forgets it
    /// (`None`).
    pub fn remember(&mut self, path: &str, at: Option<f64>) {
        self.resume.retain(|r| r.path != path);
        if let Some(at) = at.filter(|a| a.is_finite() && *a >= 0.0) {
            self.resume.insert(
                0,
                Resume {
                    path: path.to_string(),
                    at,
                },
            );
            self.resume.truncate(Self::MAX_RESUME);
        }
    }
}

/// Everything Lucidra remembers between runs (global scope, spec §11).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub appearance: Appearance,
    pub window: Window,
    pub sidebar: Sidebar,
    pub player: Player,
    pub viewer: Viewer,
    pub video: Video,
    pub library: Library,
    /// The last page shown (a route id; the app ignores one it does not know).
    #[serde(deserialize_with = "lenient")]
    pub last_route: String,
}

/// A value of the wrong type is its default; the rest of the file still counts.
fn lenient<'de, D: Deserializer<'de>, T: Deserialize<'de> + Default>(d: D) -> Result<T, D::Error> {
    let value = toml::Value::deserialize(d)?;
    Ok(T::deserialize(value).unwrap_or_default())
}

/// A flag that defaults to on (junk reads as on).
fn lenient_true<'de, D: Deserializer<'de>>(d: D) -> Result<bool, D::Error> {
    let value = toml::Value::deserialize(d)?;
    Ok(bool::deserialize(value).unwrap_or(true))
}

/// A playback speed: a real number within 0.25–4, else 1.
fn lenient_speed<'de, D: Deserializer<'de>>(d: D) -> Result<f64, D::Error> {
    let value = toml::Value::deserialize(d)?;
    Ok(f64::deserialize(value)
        .ok()
        .filter(|s| s.is_finite() && (0.25..=4.0).contains(s))
        .unwrap_or(1.0))
}

/// The resume list: entries that do not read are dropped; at most [`Video::MAX_RESUME`].
fn lenient_resume<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<Resume>, D::Error> {
    let value = toml::Value::deserialize(d)?;
    Ok(match value {
        toml::Value::Array(items) => (items.into_iter())
            .filter_map(|v| Resume::deserialize(v).ok())
            .take(Video::MAX_RESUME)
            .collect(),
        _ => Vec::new(),
    })
}

/// Recently played: entries that do not read (or have no path) are dropped; at most
/// [`Player::MAX_RECENT`].
fn lenient_recent<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<Played>, D::Error> {
    let value = toml::Value::deserialize(d)?;
    Ok(match value {
        toml::Value::Array(items) => (items.into_iter())
            .filter_map(|v| Played::deserialize(v).ok())
            .filter(|p| !p.path.is_empty())
            .take(Player::MAX_RECENT)
            .collect(),
        _ => Vec::new(),
    })
}

/// The queue's paths: an entry that is not text becomes "" (its place kept), at most
/// [`Player::MAX_QUEUE`]; anything that is not a list is an empty queue.
fn lenient_paths<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<String>, D::Error> {
    let value = toml::Value::deserialize(d)?;
    Ok(match value {
        toml::Value::Array(items) => (items.into_iter())
            .take(Player::MAX_QUEUE)
            .map(|v| match v {
                toml::Value::String(s) => s,
                _ => String::new(),
            })
            .collect(),
        _ => Vec::new(),
    })
}

/// The volume, or 80 for a value that is not a number 0–255.
fn lenient_volume<'de, D: Deserializer<'de>>(d: D) -> Result<u8, D::Error> {
    let value = toml::Value::deserialize(d)?;
    Ok(u8::deserialize(value).unwrap_or(Player::default().volume))
}

/// What `load` found.
#[derive(Debug, Clone, PartialEq)]
pub enum Found {
    /// The file was read.
    File,
    /// No file (first run) or no config dir: the defaults.
    Missing,
    /// The file is there but is not TOML: the defaults; the first save keeps a copy of it
    /// (`settings.toml.corrupt`) before writing over it.
    Corrupt(String),
}

/// Reads `path`: the settings and what was found. Never fails.
pub fn load(path: &Path) -> (Settings, Found) {
    let text = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return (Settings::default(), Found::Missing);
        }
        Err(e) => return (Settings::default(), Found::Corrupt(e.to_string())),
    };
    match toml::from_str::<Settings>(&text) {
        Ok(mut settings) => {
            settings.appearance.migrate_oled();
            (settings, Found::File)
        }
        Err(e) => {
            // a key or table written twice: the last value wins and the rest stays (B7), but the
            // file is still reported corrupt so the first save keeps its copy
            let why = e.message().to_string();
            match toml::from_str::<Settings>(&crate::settings_recover::last_wins(&text)) {
                Ok(mut settings) => {
                    settings.appearance.migrate_oled();
                    (settings, Found::Corrupt(why))
                }
                Err(_) => (Settings::default(), Found::Corrupt(why)),
            }
        }
    }
}

/// Writes `settings` to `path` atomically: a uniquely named temp file in the same folder
/// (made if missing), flushed to disk, then renamed over `path`. On failure the temp file is
/// removed and `path` is untouched.
pub fn save(path: &Path, settings: &Settings) -> std::io::Result<()> {
    let body = toml::to_string_pretty(settings).map_err(std::io::Error::other)?;
    let text = format!(
        "# Lucidra settings. A value that does not read falls back to its default.\n\n{body}"
    );
    let dir = path.parent().unwrap_or(Path::new("."));
    std::fs::create_dir_all(dir)?;
    static N: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let n = N.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let tmp = path.with_extension(format!("toml.tmp{}-{n}", std::process::id()));
    let written = std::fs::File::create(&tmp).and_then(|mut f| {
        f.write_all(text.as_bytes())?;
        f.sync_all()
    });
    written
        .and_then(|()| std::fs::rename(&tmp, path))
        .inspect_err(|_| {
            let _ = std::fs::remove_file(&tmp);
        })
}

/// Keeps a corrupt settings file as `settings.toml.corrupt` (replacing an older copy).
fn keep_corrupt(path: &Path) {
    let _ = std::fs::rename(path, path.with_extension("toml.corrupt"));
}

enum Job {
    Save(Box<Settings>),
    /// Write what is pending now, then answer.
    Flush(mpsc::Sender<()>),
}

/// Saves settings on its own thread, debounced: a burst of changes (a window drag, a theme
/// clicked through) becomes one write `delay` after the last change. The thread blocks on its
/// channel while nothing changes (no timer, no polling) and ends when the `Saver` drops,
/// writing what is pending first.
pub struct Saver {
    tx: mpsc::Sender<Job>,
}

/// The default quiet time before a write.
pub const DEBOUNCE: Duration = Duration::from_millis(400);

impl Saver {
    /// A saver for `path`. `corrupt`: the file there did not read (`Found::Corrupt`); its
    /// first write keeps a copy of it first.
    pub fn spawn(path: PathBuf, delay: Duration, corrupt: bool) -> Saver {
        let (tx, rx) = mpsc::channel::<Job>();
        let spawned = std::thread::Builder::new()
            .name("settings-saver".into())
            .spawn(move || run(&path, delay, corrupt, &rx));
        if let Err(e) = spawned {
            eprintln!("lucidra: settings will not be saved (no thread: {e})");
        }
        Saver { tx }
    }

    /// Queues `settings` to be written (the newest of a burst wins).
    pub fn save(&self, settings: &Settings) {
        let _ = self.tx.send(Job::Save(Box::new(settings.clone())));
    }

    /// Writes what is pending now and waits for it (at most `timeout`): on exit.
    pub fn flush(&self, timeout: Duration) {
        let (done, wait) = mpsc::channel();
        if self.tx.send(Job::Flush(done)).is_ok() {
            let _ = wait.recv_timeout(timeout);
        }
    }
}

fn run(path: &Path, delay: Duration, mut corrupt: bool, rx: &mpsc::Receiver<Job>) {
    let mut pending: Option<Box<Settings>> = None;
    let mut write = |pending: &mut Option<Box<Settings>>| {
        if let Some(s) = pending.take() {
            if std::mem::take(&mut corrupt) {
                keep_corrupt(path);
            }
            if let Err(e) = save(path, &s) {
                eprintln!("lucidra: could not save {}: {e}", path.display());
            }
        }
    };
    loop {
        // idle: block until something changes; then wait out the burst
        let job = match pending {
            None => rx.recv().map_err(|_| mpsc::RecvTimeoutError::Disconnected),
            Some(_) => rx.recv_timeout(delay),
        };
        match job {
            Ok(Job::Save(s)) => pending = Some(s),
            Ok(Job::Flush(done)) => {
                write(&mut pending);
                let _ = done.send(());
            }
            Err(mpsc::RecvTimeoutError::Timeout) => write(&mut pending),
            Err(mpsc::RecvTimeoutError::Disconnected) => {
                write(&mut pending);
                return;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "lucidra-settings-{name}-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    fn changed() -> Settings {
        let mut s = Settings::default();
        s.appearance.mode = ThemeMode::Light;
        s.appearance.light_theme = "sandstone".into();
        s.appearance.language = "ar".into();
        s.appearance.reduce_motion = true;
        s.appearance.density = Density::Compact;
        s.window = Window {
            width: 1500.0,
            height: 900.0,
            x: Some(-1200),
            y: Some(40),
            maximized: true,
        };
        s.sidebar.collapsed = true;
        s.sidebar.closed_groups = vec!["organise".into()];
        s.last_route = "music".into();
        s
    }

    /// AC-GS-1: the glass style is saved as `[appearance] glass`, round-trips, and a missing or
    /// unknown value is unset (the theme's default: Tinted). AC-GS-9: Midnight's default is Smoked;
    /// a choice wins on every theme.
    #[test]
    fn ac_gs_1_glass_style_round_trips_and_unknown_is_tinted() {
        let dir = temp("glass");
        let path = dir.join("settings.toml");
        assert_eq!(Settings::default().appearance.glass, None);
        for (style, word) in [
            (GlassStyle::Tinted, "tinted"),
            (GlassStyle::Liquid, "liquid"),
            (GlassStyle::Smoked, "smoked"),
        ] {
            let mut s = Settings::default();
            s.appearance.glass = Some(style);
            save(&path, &s).unwrap();
            let text = std::fs::read_to_string(&path).unwrap();
            assert!(text.contains(&format!("glass = \"{word}\"")), "{text}");
            assert_eq!(load(&path).0.appearance.glass, Some(style));
        }
        save(&path, &Settings::default()).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(!text.contains("glass"), "never chosen: not written\n{text}");
        for junk in ["glass = \"frosty\"", "glass = 3", ""] {
            std::fs::write(&path, format!("[appearance]\n{junk}\n")).unwrap();
            let a = load(&path).0.appearance;
            assert_eq!(a.glass, None, "{junk}");
            assert_eq!(a.glass_style("sapphire"), GlassStyle::Tinted, "{junk}");
        }
    }

    /// AC-GS-9 / AC-OLED-6: with no choice the OLED look renders Smoked and every other theme
    /// Tinted; a choice wins.
    #[test]
    fn ac_gs_9_oled_defaults_to_smoked_and_a_choice_wins() {
        let mut a = Appearance::default();
        for theme in ["sapphire", "daylight", "graphite", "unknown"] {
            assert_eq!(a.glass_style(theme), GlassStyle::Tinted, "{theme}");
        }
        assert_eq!(a.glass_style("oled"), GlassStyle::Smoked);
        for choice in [GlassStyle::Tinted, GlassStyle::Liquid, GlassStyle::Smoked] {
            a.glass = Some(choice);
            for theme in ["oled", "sapphire"] {
                assert_eq!(a.glass_style(theme), choice, "{theme}");
            }
        }
    }

    #[test]
    fn ac_video_9_resume_positions_round_trip_newest_first_and_capped() {
        let mut v = Video::default();
        for i in 0..Video::MAX_RESUME + 5 {
            v.remember(&format!("/f/{i}.mkv"), Some(100.0 + i as f64));
        }
        assert_eq!(v.resume.len(), Video::MAX_RESUME);
        assert_eq!(v.resume[0].path, "/f/104.mkv", "newest first");
        assert_eq!(v.resume_at("/f/0.mkv"), None, "the oldest went first");
        v.remember("/f/50.mkv", Some(7.0));
        assert_eq!(v.resume[0].path, "/f/50.mkv");
        assert_eq!(v.resume_at("/f/50.mkv"), Some(7.0));
        v.remember("/f/50.mkv", None);
        assert_eq!(v.resume_at("/f/50.mkv"), None);
        v.remember("/f/nan.mkv", Some(f64::NAN));
        assert_eq!(v.resume_at("/f/nan.mkv"), None);
        let dir = temp("resume");
        let path = dir.join("settings.toml");
        let s = Settings {
            video: v.clone(),
            ..Settings::default()
        };
        save(&path, &s).unwrap();
        assert_eq!(load(&path).0.video, v);
        // junk entries are dropped, the rest kept; hwdec junk reads as on
        std::fs::write(
            &path,
            "[player]\nhwdec = 3\n[video]\nresume = [{ path = \"/a.mkv\", at = 12.5 }, 7, { at = 1 }]\n",
        )
        .unwrap();
        let (s, _) = load(&path);
        assert!(s.player.hwdec);
        assert_eq!(s.video.resume_at("/a.mkv"), Some(12.5));
        assert_eq!(s.video.resume.len(), 1);
    }

    /// Owner 2026-12-12 (Music page = Recently played): the list keeps the newest first, moves a
    /// song played again to the top, is capped, round-trips, and drops junk entries.
    #[test]
    fn owner_2026_12_12_recently_played_round_trips_newest_first_and_capped() {
        let mut p = Player::default();
        let song = |i: usize| Played {
            path: format!("/m/{i}.flac"),
            title: format!("Song {i}"),
            artist: i.is_multiple_of(2).then(|| "Artist".to_string()),
            at: 1_000 + i as i64,
            cover: i.is_multiple_of(3).then(|| format!("/m/{i}.flac")),
            embedded: i.is_multiple_of(3),
            cover_key: i.is_multiple_of(3).then(|| format!("/m\u{0}Album {i}")),
        };
        for i in 0..Player::MAX_RECENT + 5 {
            p.played(song(i));
        }
        assert_eq!(p.recent.len(), Player::MAX_RECENT);
        assert_eq!(p.recent[0].path, "/m/54.flac", "newest first");
        assert!(
            p.recent.iter().all(|r| r.path != "/m/0.flac"),
            "the oldest went"
        );
        p.played(song(30));
        assert_eq!(p.recent[0].path, "/m/30.flac", "played again: on top");
        assert_eq!(p.recent.len(), Player::MAX_RECENT, "not twice");
        let dir = temp("recent");
        let path = dir.join("settings.toml");
        let s = Settings {
            player: p.clone(),
            ..Settings::default()
        };
        save(&path, &s).unwrap();
        assert_eq!(load(&path).0.player.recent, p.recent);
        std::fs::write(
            &path,
            "[player]\nrecent = [{ path = \"/a.flac\", title = \"A\", at = 5 }, 7, { title = \"no path\" }, { path = \"\" }]\n",
        )
        .unwrap();
        let (s, _) = load(&path);
        assert_eq!(s.player.recent.len(), 1);
        assert_eq!(
            (s.player.recent[0].title.as_str(), s.player.recent[0].at),
            ("A", 5)
        );
        std::fs::write(&path, "[player]\nrecent = \"junk\"\n").unwrap();
        assert!(load(&path).0.player.recent.is_empty());
    }

    #[test]
    fn ac_lib_6_library_settings_round_trip_and_junk_falls_back() {
        let dir = temp("library");
        let path = dir.join("settings.toml");
        let mut s = Settings::default();
        assert!(s.library.skip_hidden && s.library.thumb_cache_gb == 4);
        s.library = Library {
            skip_hidden: false,
            thumb_cache_gb: 16,
            layout: GridLayout::Square,
            ..Library::default()
        };
        save(&path, &s).unwrap();
        assert_eq!(load(&path).0.library, s.library);
        assert_eq!(s.library.cache_bytes(), 16 << 30);
        std::fs::write(
            &path,
            "[library]\nthumb_cache_gb = 3\nskip_hidden = \"x\"\nlayout = 7\n",
        )
        .unwrap();
        assert_eq!(load(&path).0.library, Library::default());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn save_then_load_round_trips() {
        let dir = temp("round");
        let path = dir.join("settings.toml");
        let s = changed();
        save(&path, &s).unwrap();
        assert_eq!(load(&path), (s, Found::File));
        // nothing left behind but the file
        let names: Vec<_> = std::fs::read_dir(&dir).unwrap().flatten().collect();
        assert_eq!(names.len(), 1, "{names:?}");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_missing_dir_or_file_gives_the_defaults_and_save_makes_the_dir() {
        let dir = temp("missing").join("nested/deeper");
        let path = dir.join("settings.toml");
        assert_eq!(load(&path), (Settings::default(), Found::Missing));
        save(&path, &Settings::default()).unwrap();
        assert_eq!(load(&path).1, Found::File);
        let _ = std::fs::remove_dir_all(temp("missing"));
    }

    #[test]
    fn a_corrupt_file_gives_the_defaults_never_a_panic() {
        let dir = temp("corrupt");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("settings.toml");
        for junk in [
            "this is [not toml",
            "\u{0}\u{1}\u{2}",
            "[appearance]\ntheme = = 3",
        ] {
            std::fs::write(&path, junk).unwrap();
            let (s, found) = load(&path);
            assert_eq!(s, Settings::default());
            assert!(matches!(found, Found::Corrupt(_)), "{junk:?}: {found:?}");
        }
        // bytes that are not UTF-8 at all
        std::fs::write(&path, [0xff, 0xfe, 0x00, 0x80]).unwrap();
        assert!(matches!(load(&path).1, Found::Corrupt(_)));
        let _ = std::fs::remove_dir_all(dir);
    }

    /// AC-TC-2: a saved removed theme loads as its replacement (either mode's slot), is written back
    /// under the new name, and an unknown id still loads as itself (the app falls back to the default).
    #[test]
    fn ac_tc_2_removed_themes_migrate() {
        // (obsidian: pure black, the OLED migration's, see `settings_oled`)
        for (old, new) in [("mica", "sapphire"), ("frost", "daylight")] {
            let text = format!("[appearance]\nlight_theme = \"{old}\"\ndark_theme = \"{old}\"\n");
            let s: Settings = toml::from_str(&text).unwrap();
            assert_eq!(s.appearance.dark_theme, new);
            assert_eq!(s.appearance.light_theme, new);
            let saved = toml::to_string(&s).unwrap();
            assert!(
                saved.contains(new) && !saved.contains(old),
                "{old}: {saved}"
            );
        }
        let s: Settings = toml::from_str("[appearance]\ndark_theme = \"neon\"\n").unwrap();
        assert_eq!(s.appearance.dark_theme, "neon");
    }

    #[test]
    fn a_wrong_value_falls_back_alone() {
        let dir = temp("lenient");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("settings.toml");
        std::fs::write(
            &path,
            "last_route = 7\n[appearance]\nmode = \"neon\"\ndark_theme = \"emerald\"\nlanguage = \"ar\"\nreduce_motion = \"yes\"\n\
             [window]\nwidth = \"wide\"\nheight = 700.0\n[sidebar]\ncollapsed = true\nunknown = 1\n",
        )
        .unwrap();
        let (s, found) = load(&path);
        assert_eq!(found, Found::File);
        assert_eq!(s.appearance.mode, ThemeMode::Auto);
        assert_eq!(s.appearance.dark_theme, "emerald");
        assert_eq!(s.appearance.light_theme, "daylight", "missing: the default");
        assert_eq!(s.appearance.language, "ar");
        assert!(!s.appearance.reduce_motion);
        assert_eq!(s.window.width, 0.0, "wrong type: its own default");
        assert_eq!(
            s.window.size(),
            Window::DEFAULT,
            "an insane size opens at the default"
        );
        assert!(s.sidebar.collapsed);
        assert_eq!(s.last_route, "");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn ac_view_8_the_info_panel_is_remembered_and_junk_falls_back() {
        let mut s = Settings::default();
        s.viewer.info = true;
        let text = toml::to_string(&s).unwrap();
        let back: Settings = toml::from_str(&text).unwrap();
        assert_eq!(back.viewer, s.viewer);
        // (an old file's `docked` is ignored: the docked mode is gone, owner 2026-12-07)
        // (AC-UXF-4 / 5: the new switches default as the spec says, and junk reads as the default)
        let d = Settings::default();
        assert!(d.viewer.loop_ends && !d.viewer.lock_zoom);
        assert_eq!((d.video.speed, d.video.subtitles), (1.0, false));
        let j: Settings = toml::from_str(
            "[viewer]\nloop_ends = 3\nlock_zoom = \"x\"\n[video]\nspeed = 99.0\nsub_lang = 4\n",
        )
        .unwrap();
        assert!(j.viewer.loop_ends && !j.viewer.lock_zoom);
        assert_eq!((j.video.speed, j.video.sub_lang.as_str()), (1.0, ""));
        let junk: Settings = toml::from_str("[viewer]\ninfo = \"yes\"\ndocked = true\n").unwrap();
        assert!(!junk.viewer.info);
    }

    #[test]
    fn ac_audio_8_the_player_round_trips_and_bad_values_fall_back() {
        let dir = temp("player");
        let path = dir.join("settings.toml");
        let mut s = Settings::default();
        s.player.volume = 35;
        s.player.replaygain = ReplayGain::Track;
        s.player.repeat = Repeat::One;
        s.player.queue = vec!["/music/a.flac".into(), "/موسيقى/ب.mp3".into()];
        s.player.queue_index = Some(1);
        s.player.queue_position = 61.5;
        save(&path, &s).unwrap();
        let (back, _) = load(&path);
        assert_eq!(back.player, s.player);
        assert_eq!(back.player.resume(), Some((1, 61.5)));
        // junk: each value alone falls back
        std::fs::write(
            &path,
            "[player]\nvolume = \"loud\"\nskip_seconds = 7\nqueue_index = 9\nqueue = [\"x\"]\nqueue_position = -3.0\n",
        )
        .unwrap();
        let (back, _) = load(&path);
        assert_eq!(back.player.volume(), 80);
        assert_eq!(back.player.skip(), 5);
        assert_eq!(back.player.resume(), None, "index past the queue");
        let mut p = back.player.clone();
        p.queue_index = Some(0);
        assert_eq!(
            p.resume(),
            Some((0, 0.0)),
            "a negative position starts at 0"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn ac_audio_8_odd_saved_queues_keep_their_place() {
        let dir = temp("player-odd");
        let path = dir.join("settings.toml");
        std::fs::create_dir_all(&dir).unwrap();
        // one entry that is not text: the rest and the index still line up
        std::fs::write(
            &path,
            "[player]\nqueue = [\"/a.flac\", 5, \"/c.flac\"]\nqueue_index = 2\nqueue_position = 1e300\n",
        )
        .unwrap();
        let (s, _) = load(&path);
        assert_eq!(s.player.queue, ["/a.flac", "", "/c.flac"]);
        assert_eq!(
            s.player.resume(),
            Some((2, 0.0)),
            "junk position starts at 0"
        );
        // 5000 entries: the first 2000 kept, an index past them forgotten
        let many = vec!["\"/x.mp3\""; 5000].join(",");
        std::fs::write(
            &path,
            format!("[player]\nqueue = [{many}]\nqueue_index = 4999\n"),
        )
        .unwrap();
        let (s, _) = load(&path);
        assert_eq!(s.player.queue.len(), Player::MAX_QUEUE);
        assert_eq!(s.player.resume(), None);
        // the index on a non-text entry: nothing to resume
        std::fs::write(
            &path,
            "[player]\nqueue = [1, \"/b.mp3\"]\nqueue_index = 0\n",
        )
        .unwrap();
        assert_eq!(load(&path).0.player.resume(), None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn window_values_are_checked() {
        let mut w = Window::default();
        assert_eq!(w.size(), Window::DEFAULT);
        assert_eq!(w.position(), None);
        w.width = 300.0;
        assert_eq!(w.size(), Window::DEFAULT, "below the minimum");
        w.width = f32::NAN;
        assert_eq!(w.size(), Window::DEFAULT);
        w.width = 2000.0;
        w.height = 1000.0;
        w.x = Some(10);
        assert_eq!(w.size(), (2000.0, 1000.0));
        assert_eq!(w.position(), None, "one coordinate is not a position");
        w.y = Some(20);
        assert_eq!(w.position(), Some((10, 20)));
    }

    #[test]
    fn the_saver_writes_the_last_of_a_burst_and_flushes() {
        let dir = temp("saver");
        let path = dir.join("settings.toml");
        let saver = Saver::spawn(path.clone(), Duration::from_secs(60), false);
        let mut s = Settings::default();
        for i in 0..50 {
            s.window.width = 800.0 + i as f32;
            saver.save(&s);
        }
        assert!(!path.exists(), "debounced: nothing written yet");
        saver.flush(Duration::from_secs(5));
        assert_eq!(load(&path).0.window.width, 849.0);
        // dropping the saver writes what is pending
        s.last_route = "videos".into();
        saver.save(&s);
        drop(saver);
        let deadline = std::time::Instant::now() + Duration::from_secs(5);
        while load(&path).0.last_route != "videos" && std::time::Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(load(&path).0.last_route, "videos");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn the_saver_keeps_a_corrupt_file_before_its_first_write() {
        let dir = temp("keep");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("settings.toml");
        std::fs::write(&path, "not [toml").unwrap();
        let saver = Saver::spawn(path.clone(), Duration::from_millis(1), true);
        saver.save(&changed());
        saver.flush(Duration::from_secs(5));
        assert_eq!(
            std::fs::read_to_string(path.with_extension("toml.corrupt")).unwrap(),
            "not [toml"
        );
        assert_eq!(load(&path), (changed(), Found::File));
        drop(saver);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn the_env_override_names_the_config_dir() {
        // (read only: setting the variable would race other tests)
        if let Some(d) = std::env::var_os(CONFIG_DIR_ENV) {
            assert_eq!(config_dir(), Some(PathBuf::from(d)));
        } else if let Some(d) = config_dir() {
            assert!(d.ends_with("lucidra"), "{d:?}");
        }
    }
}
