// SPDX-License-Identifier: GPL-3.0-or-later
//! The playback engine's contract (ADR 0010 §1): what the app asks of it, what it reports back.
//! No toolkit here; the app bridges [`Event`]s into its own loop.
use std::path::{Path, PathBuf};

/// ReplayGain: off, per track, per album (mpv `replaygain`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum ReplayGain {
    Off,
    Track,
    #[default]
    Album,
}

impl ReplayGain {
    pub fn mpv(self) -> &'static str {
        match self {
            ReplayGain::Off => "no",
            ReplayGain::Track => "track",
            ReplayGain::Album => "album",
        }
    }
}

/// The audio options the engine applies (mpv options, AC-AUDIO-4).
#[derive(Debug, Clone, PartialEq)]
pub struct AudioOptions {
    pub gapless: bool,
    pub replaygain: ReplayGain,
    /// 0–100 (%).
    pub volume: u8,
    pub muted: bool,
    /// mpv's audio output (`None`: its default). Tests and `--self-test-audio` use `"null"`.
    pub audio_out: Option<String>,
    /// Nothing playing this long: [`Event::IdleTimeout`] (ADR 0010 §3; 10 min; tests shorten it).
    pub idle_after: std::time::Duration,
}

impl Default for AudioOptions {
    fn default() -> Self {
        AudioOptions {
            gapless: true,
            replaygain: ReplayGain::Album,
            volume: 80,
            muted: false,
            audio_out: None,
            idle_after: std::time::Duration::from_secs(600),
        }
    }
}

/// What the engine reports (from its own thread, through the callback it was made with).
#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    /// A file the app loaded started playing (or is ready, paused); its length when known.
    Started {
        path: PathBuf,
        duration: Option<f64>,
    },
    /// The preloaded next file took over by itself (gapless, ADR 0010 §6).
    Advanced {
        path: PathBuf,
        duration: Option<f64>,
    },
    /// The length became known or changed.
    Duration(f64),
    /// The position (s): at most 4 a second while playing and wanted, once after a seek.
    Position(f64),
    /// Paused (`true`) or playing.
    Paused(bool),
    /// The last file ended and nothing was preloaded.
    Ended,
    /// A file could not be played (mpv's own message).
    Failed { path: PathBuf, message: String },
    /// Nothing played for the idle time: the owner may drop the engine (ADR 0010 §3).
    IdleTimeout,
}

/// A playback engine (mpv in the app; a recording fake in tests). Every call returns at once:
/// work is queued to the engine's own threads, results come back as [`Event`]s.
pub trait PlaybackEngine: Send + Sync {
    /// Plays `path` (replacing what plays), from `start` seconds, paused or not.
    fn load(&self, path: &Path, start: f64, paused: bool);
    /// The file to continue with when the current one ends (gapless preload); `None` clears it.
    fn set_next(&self, path: Option<&Path>);
    fn set_paused(&self, paused: bool);
    /// Seeks to `secs` from the start.
    fn seek(&self, secs: f64);
    fn set_volume(&self, percent: u8);
    fn set_muted(&self, muted: bool);
    /// Gapless and ReplayGain (applies from the next file).
    fn apply(&self, options: &AudioOptions);
    /// Whether position events are wanted (the Now playing page or the bar is visible).
    fn want_position(&self, wanted: bool);
    /// Stops playback (the engine stays, idle).
    fn stop(&self);
}
