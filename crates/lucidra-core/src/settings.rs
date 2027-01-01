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

pub use crate::settings_guide::{Onboarding, Smart};
use crate::sorting::Sort;
use crate::zoom::Zoom;
use serde::{Deserialize, Deserializer, Serialize};

/// Overrides the config folder (tests, a portable install).
pub const CONFIG_DIR_ENV: &str = "LUCIDRA_CONFIG_DIR";

/// `<platform config dir>/nyra`: `$XDG_CONFIG_HOME/nyra` (or `~/.config/nyra`) on
/// Linux, `%APPDATA%\nyra` on Windows, `~/Library/Application Support/nyra` on macOS (moved
/// there from `lucidra` by [`crate::migrate`]).
/// `LUCIDRA_CONFIG_DIR` wins when set. `None` when the OS reports no home at all.
pub fn config_dir() -> Option<PathBuf> {
    match std::env::var_os(CONFIG_DIR_ENV) {
        Some(dir) if !dir.is_empty() => Some(PathBuf::from(dir)),
        _ => dirs::config_dir().map(|d| d.join("nyra")),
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

/// Density (design spec §7). Kept in the file; no page offers it until something follows it.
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
        match Self::fits(self.width, self.height) {
            true => (self.width, self.height),
            false => Self::DEFAULT,
        }
    }

    /// A size worth keeping and opening at: the one rule for saving it and for reading it.
    pub fn fits(width: f32, height: f32) -> bool {
        let ok = |v: f32, min: f32| v.is_finite() && (min..=Self::MAX).contains(&v);
        ok(width, Self::MIN.0) && ok(height, Self::MIN.1)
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

/// Valid slideshow interval choices in seconds (AC-SS-3).
pub const SLIDESHOW_INTERVALS: [u8; 5] = [2, 3, 5, 10, 20];
/// Default slideshow interval in seconds (AC-SS-3).
pub const SLIDESHOW_INTERVAL_DEFAULT: u8 = 5;

/// Whether `secs` is one of the supported slideshow intervals.
pub fn valid_slideshow_interval(secs: u8) -> bool {
    SLIDESHOW_INTERVALS.contains(&secs)
}

/// Slideshow transition between photos (AC-SS-4).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SlideshowTransition {
    #[default]
    Fade,
    None,
}

fn lenient_slideshow_interval<'de, D: serde::Deserializer<'de>>(d: D) -> Result<u8, D::Error> {
    let value = toml::Value::deserialize(d)?;
    let n = u8::deserialize(value).unwrap_or(SLIDESHOW_INTERVAL_DEFAULT);
    Ok(if valid_slideshow_interval(n) {
        n
    } else {
        SLIDESHOW_INTERVAL_DEFAULT
    })
}

/// How the Viewer fits a newly opened photo (Fit default, Fill window, or Actual size).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ViewerZoom {
    #[default]
    Fit,
    Fill,
    Actual,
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
    /// Seconds per photo during a slideshow: 2, 3, 5 (default), 10, 20 (AC-SS-3).
    #[serde(deserialize_with = "lenient_slideshow_interval")]
    pub slideshow_interval: u8,
    /// Random order per round during a slideshow (AC-SS-3); off by default.
    #[serde(deserialize_with = "lenient")]
    pub slideshow_shuffle: bool,
    /// Slideshow transition: Fade (default) or None (AC-SS-4).
    #[serde(deserialize_with = "lenient")]
    pub slideshow_transition: SlideshowTransition,
    /// Remembered initial zoom mode: Fit (default), Fill window, or Actual size (AC-FW-3).
    #[serde(deserialize_with = "lenient")]
    pub zoom_mode: ViewerZoom,
}

impl Viewer {
    /// The clamped slideshow interval as a `Duration`.
    pub fn slideshow_duration(&self) -> std::time::Duration {
        let secs = if valid_slideshow_interval(self.slideshow_interval) {
            self.slideshow_interval
        } else {
            SLIDESHOW_INTERVAL_DEFAULT
        };
        std::time::Duration::from_secs(u64::from(secs))
    }
}

impl Default for Viewer {
    fn default() -> Viewer {
        Viewer {
            info: false,
            loop_ends: true,
            lock_zoom: false,
            slideshow_interval: SLIDESHOW_INTERVAL_DEFAULT,
            slideshow_shuffle: false,
            slideshow_transition: SlideshowTransition::Fade,
            zoom_mode: ViewerZoom::Fit,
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
    /// The Music page's view, the size of its covers (one of the four tile levels:
    /// `music_view::cover_size`) and how its song list is sorted (docs/specs/music-views.md).
    #[serde(deserialize_with = "lenient")]
    pub music_view: crate::music_view::MusicView,
    #[serde(deserialize_with = "lenient_cover")]
    pub cover_size: Zoom,
    pub songs_sort: crate::music_view::SongsSort,
    /// How the Timeline, the Videos page and the folders are sorted (docs/specs/sorting.md).
    #[serde(deserialize_with = "lenient")]
    pub timeline_sort: Sort,
    #[serde(deserialize_with = "lenient")]
    pub videos_sort: Sort,
    #[serde(deserialize_with = "lenient")]
    pub folders_sort: Sort,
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
            music_view: Default::default(),
            cover_size: Zoom::Medium,
            songs_sort: Default::default(),
            timeline_sort: Sort::default(),
            videos_sort: Sort::default(),
            folders_sort: Sort::default(),
        }
    }
}

/// A cover size: one of the four tile levels, else Medium.
fn lenient_cover<'de, D: Deserializer<'de>>(d: D) -> Result<Zoom, D::Error> {
    let value = toml::Value::deserialize(d)?;
    Ok(Zoom::deserialize(value)
        .ok()
        .filter(|z| !z.is_overview())
        .unwrap_or(Zoom::Medium))
}

/// A choice that may be absent: junk reads as none (`pub(crate)`: `music_view` uses it).
pub(crate) fn lenient_opt<'de, D: Deserializer<'de>, T: Deserialize<'de>>(
    d: D,
) -> Result<Option<T>, D::Error> {
    let value = toml::Value::deserialize(d)?;
    Ok(T::deserialize(value).ok())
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
    /// The volume (0–100 %, a film's up to 200): where playback starts, and what the player's slider last set.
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
    /// Settings › Player › Media keys and system controls (AC-MK-4; on by default).
    #[serde(deserialize_with = "lenient_true")]
    pub media_keys: bool,
    /// Legacy (v0.2 moved it to `general.close`): read once by `migrate_close`, never written
    /// back. Nothing else reads it (guard `ac_set2_2_background_music_is_legacy`).
    #[serde(deserialize_with = "lenient_true", skip_serializing)]
    pub background_music: bool,
    /// Settings › Player › Play the next video automatically (AC-NV-2): at a film's end the next
    /// one in its folder starts after the Up next card's 5 s. On by default.
    #[serde(deserialize_with = "lenient_true")]
    pub autoplay_next: bool,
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
    /// Settings › Player › Player controls: the look of the bar over a film.
    #[serde(deserialize_with = "lenient")]
    pub bar: crate::settings_v02::BarStyle,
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

    /// The volume, at most 100 (music; a film's may be louder: [`Player::film_volume`]).
    pub fn volume(&self) -> u8 {
        self.volume.min(100)
    }

    /// A film can be played louder than it is, up to twice (AC-PF-7).
    pub const FILM_VOLUME: u8 = 200;

    /// A film's volume.
    pub fn film_volume(&self) -> u8 {
        self.volume.min(Self::FILM_VOLUME)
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
            media_keys: true,
            background_music: true,
            autoplay_next: true,
            corner: Corner::End,
            bar: Default::default(),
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
    /// Settings › Player › Resume playback (AC-SET2-6).
    #[serde(deserialize_with = "lenient")]
    pub resume_mode: crate::settings_v02::ResumeMode,
    /// Settings › Player › Keep the screen awake while playing (AC-SET2-6; on by default).
    #[serde(deserialize_with = "lenient_true")]
    pub keep_awake: bool,
    /// The playback speed of the last film (0.25–4; junk reads as 1).
    #[serde(deserialize_with = "lenient_speed")]
    pub speed: f64,
    /// The subtitles' size (the Player's subtitle menu), for every film.
    #[serde(deserialize_with = "lenient")]
    pub sub_size: crate::settings_v02::SubSize,
    /// The Player's menus (docs/specs/player-features.md): the subtitles' style, the equaliser, where the
    /// sound plays (mpv's name of it; empty: the system's choice), clean-up of interlaced video.
    #[serde(deserialize_with = "lenient")]
    pub sub_style: crate::film::SubStyle,
    #[serde(deserialize_with = "lenient")]
    pub equaliser: crate::film::Equaliser,
    #[serde(deserialize_with = "lenient")]
    pub audio_device: String,
    /// Quiet voices lifted and loud scenes softened (AC-PF-21).
    #[serde(deserialize_with = "lenient")]
    pub even: bool,
    #[serde(deserialize_with = "lenient_true")]
    pub smooth: bool,
    /// Where a part cut from a film goes (empty: Videos › Nyra; docs/specs/cut-convert.md).
    #[serde(deserialize_with = "lenient")]
    pub clips: std::path::PathBuf,
    /// Settings › Player › Remember links (docs/specs/links.md).
    #[serde(deserialize_with = "lenient_true")]
    pub keep_links: bool,
    /// The links the user opened, the newest first.
    #[serde(deserialize_with = "crate::settings_links::lenient")]
    pub links: Vec<crate::settings_links::Opened>,
}

impl Default for Video {
    fn default() -> Video {
        Video {
            resume: Vec::new(),
            subtitles: false,
            sub_lang: String::new(),
            audio_lang: String::new(),
            resume_mode: Default::default(),
            keep_awake: true,
            speed: 1.0,
            sub_size: Default::default(),
            sub_style: Default::default(),
            equaliser: Default::default(),
            audio_device: String::new(),
            even: false,
            smooth: true,
            clips: Default::default(),
            keep_links: true,
            links: Vec::new(),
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

/// Settings › General (docs/specs/settings-pages.md AC-SET-1).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct General {
    /// Start on the page that was open last time (the default); off: start on the Timeline.
    #[serde(deserialize_with = "lenient_true")]
    pub start_last: bool,
    /// The last searches, newest first, at most [`General::MAX_SEARCHES`] (the search window's
    /// "Recent searches"; stored here only, never sent anywhere).
    #[serde(deserialize_with = "lenient_searches")]
    pub recent_searches: Vec<String>,
    /// Open Nyra when you log in (AC-SET2-2). The OS entry is the effect; this is the truth.
    #[serde(deserialize_with = "lenient")]
    pub open_at_login: bool,
    /// When you close the window. A file from before v0.2 has no such key: `load` fills it from
    /// the legacy `player.background_music` (`migrate_close`).
    #[serde(deserialize_with = "lenient")]
    pub close: crate::settings_v02::Close,
    /// Where a photo or video opens from the file manager (AC-SET2-3).
    #[serde(deserialize_with = "lenient")]
    pub open_in: crate::settings_v02::OpenIn,
    /// Check for updates automatically (ADR 0026; on by default, owner 2026-12-17): the daily
    /// check against GitHub Releases. Off = no network call for updates at all. One setting,
    /// shown in General › Updates and in Network & privacy.
    #[serde(deserialize_with = "lenient_true")]
    pub update_check: bool,
    /// Ask before moving to Trash (AC-SET2-3): one flag for every confirm and its "Don't ask again".
    #[serde(deserialize_with = "lenient_true")]
    pub ask_trash: bool,
    /// Saver mode (docs/specs/saver-mode.md): Auto follows the OS battery saver, On / Off are
    /// the user's own word. A value that is not one of the three reads as Auto.
    #[serde(deserialize_with = "lenient")]
    pub saver: SaverMode,
}

/// Settings › General › Saver mode: glass off, indexing and looping animations paused. The rule
/// that turns this and the OS saver into one flag is `lucidra-app`'s `saver::decide`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SaverMode {
    /// On while the OS battery saver is on.
    #[default]
    Auto,
    On,
    Off,
}

impl General {
    pub const MAX_SEARCHES: usize = 8;

    /// Remembers `query` as the newest search (trimmed; an older copy of it goes; blank is not
    /// kept).
    pub fn remember_search(&mut self, query: &str) {
        let q = query.trim();
        if q.is_empty() {
            return;
        }
        self.recent_searches.retain(|r| r != q);
        self.recent_searches.insert(0, q.to_string());
        self.recent_searches.truncate(General::MAX_SEARCHES);
    }
}

impl Default for General {
    fn default() -> General {
        General {
            start_last: true,
            recent_searches: Vec::new(),
            open_at_login: false,
            close: crate::settings_v02::Close::Tray,
            open_in: Default::default(),
            update_check: true,
            saver: SaverMode::Auto,
            ask_trash: true,
        }
    }
}

/// The recent searches: entries that are not text (or are blank) are dropped; at most
/// [`General::MAX_SEARCHES`].
fn lenient_searches<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<String>, D::Error> {
    let value = toml::Value::deserialize(d)?;
    Ok(match value {
        toml::Value::Array(items) => (items.into_iter())
            .filter_map(|v| v.as_str().map(|s| s.trim().to_string()))
            .filter(|s| !s.is_empty())
            .take(General::MAX_SEARCHES)
            .collect(),
        _ => Vec::new(),
    })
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
    pub general: General,
    /// The welcome guide's record (`settings_guide`).
    pub onboarding: Onboarding,
    /// Smart organising (`[smart]`, docs/specs/tagging.md): what the welcome guide's step 3 sets.
    pub smart: Smart,
    /// The connected servers (docs/specs/immich.md).
    #[serde(deserialize_with = "lenient")]
    pub servers: Vec<crate::settings_servers::Server>,
    /// The last page shown (a route id; the app ignores one it does not know).
    #[serde(deserialize_with = "lenient")]
    pub last_route: String,
}

/// A value of the wrong type is its default; the rest of the file still counts.
pub(crate) fn lenient<'de, D: Deserializer<'de>, T: Deserialize<'de> + Default>(
    d: D,
) -> Result<T, D::Error> {
    let value = toml::Value::deserialize(d)?;
    Ok(T::deserialize(value).unwrap_or_default())
}

/// A flag that defaults to on (junk reads as on).
pub(crate) fn lenient_true<'de, D: Deserializer<'de>>(d: D) -> Result<bool, D::Error> {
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
            settings.migrate_close(&text);
            (settings, Found::File)
        }
        Err(e) => {
            // a key or table written twice: the last value wins and the rest stays (B7), but the
            // file is still reported corrupt so the first save keeps its copy
            let why = e.message().to_string();
            let text = crate::settings_recover::last_wins(&text);
            match toml::from_str::<Settings>(&text) {
                Ok(mut settings) => {
                    settings.appearance.migrate_oled();
                    settings.migrate_close(&text);
                    (settings, Found::Corrupt(why))
                }
                Err(_) => (Settings::default(), Found::Corrupt(why)),
            }
        }
    }
}

/// Writes `settings` to `path`, as [`write_private`] does.
pub fn save(path: &Path, settings: &Settings) -> std::io::Result<()> {
    let body = toml::to_string_pretty(settings).map_err(std::io::Error::other)?;
    let text =
        format!("# Nyra settings. A value that does not read falls back to its default.\n\n{body}");
    write_private(path, &text)
}

/// Writes `text` to `path` atomically, for this user's eyes alone: a uniquely named temp file in the
/// same folder (made if missing), flushed to disk, then renamed over `path`. On failure the temp file
/// is removed and `path` is untouched.
pub(crate) fn write_private(path: &Path, text: &str) -> std::io::Result<()> {
    let dir = path.parent().unwrap_or(Path::new("."));
    std::fs::create_dir_all(dir)?;
    static N: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let n = N.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let tmp = path.with_extension(format!("toml.tmp{}-{n}", std::process::id()));
    // (what is played and opened is in it: this user's alone to read)
    let mut new = std::fs::OpenOptions::new();
    new.write(true).create(true).truncate(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut new, 0o600);
    let written = new.open(&tmp).and_then(|mut f| {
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
            eprintln!("nyra: settings will not be saved (no thread: {e})");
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
                eprintln!("nyra: could not save {}: {e}", path.display());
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
#[path = "settings_tests.rs"]
mod tests;
