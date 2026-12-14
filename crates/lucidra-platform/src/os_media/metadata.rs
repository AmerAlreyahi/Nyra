// SPDX-License-Identifier: GPL-3.0-or-later
//! Now-playing metadata, playback state, 1 s position throttling, and private temp cover files
//! (`docs/specs/media-keys.md`, AC-MK-2, AC-MK-5).

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

/// Minimum interval between position-only updates while playing (AC-MK-2).
pub const POSITION_EVERY: Duration = Duration::from_secs(1);

/// Converts a finite, non-negative media timestamp in seconds to a [`Duration`].
pub fn secs(seconds: f64) -> Duration {
    match seconds.is_finite() {
        true => Duration::from_secs_f64(seconds.max(0.0)),
        false => Duration::ZERO,
    }
}

/// Cover art payload sent to the OS now-playing panel (never fetched from the network).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Cover {
    /// Existing local file path (e.g. folder art `cover.jpg`); converted to a `file://` URL.
    Path(PathBuf),
    /// Encoded image bytes (PNG/JPEG) + a stable key; shared via `Arc<[u8]>` to avoid cloning
    /// cover buffers on updates, written to a private temp file off the UI thread.
    Bytes { key: String, bytes: Arc<[u8]> },
}

/// What the OS now-playing panel displays for the current media.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Metadata {
    pub title: String,
    pub artist: Option<String>,
    pub album: Option<String>,
    pub duration: Option<Duration>,
    /// Stable key identifying the cover art (so equality checks never hash pixels).
    pub cover_key: Option<String>,
}

/// Playback state and position published to the OS panel.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Playback {
    Playing(Duration),
    Paused(Duration),
    Stopped,
}

impl Playback {
    pub fn is_playing(self) -> bool {
        matches!(self, Playback::Playing(_))
    }

    pub fn position(self) -> Option<Duration> {
        match self {
            Playback::Playing(p) | Playback::Paused(p) => Some(p),
            Playback::Stopped => None,
        }
    }
}

/// What a [`Throttle::decide`] call says needs to be sent to the OS backend.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Push {
    pub metadata: bool,
    pub playback: bool,
}

impl Push {
    pub fn any(self) -> bool {
        self.metadata || self.playback
    }
}

/// Event-driven gate for OS panel updates (AC-MK-2):
/// - Metadata sends only when changed.
/// - Playback sends on state transitions (play/pause/stop), on a seek jump (> 1.5 s off expected
///   progress), or at most once per [`POSITION_EVERY`] (1 s) while playing.
/// - While paused, position-only ticks are never sent (zero polling).
#[derive(Debug, Default)]
pub struct Throttle {
    last_meta: Option<Metadata>,
    last_playback: Option<Playback>,
    last_pos_at: Option<Instant>,
}

impl Throttle {
    pub fn reset(&mut self) {
        self.last_meta = None;
        self.last_playback = None;
        self.last_pos_at = None;
    }

    pub fn decide(&mut self, meta: &Metadata, playback: Playback, now: Instant) -> Push {
        let meta_changed = self.last_meta.as_ref() != Some(meta);
        let playback_changed = match self.last_playback {
            None => true,
            Some(prev) => {
                let kind_changed =
                    std::mem::discriminant(&prev) != std::mem::discriminant(&playback);
                if kind_changed {
                    true
                } else {
                    match (prev, playback) {
                        (Playback::Playing(a), Playback::Playing(b)) => {
                            let jump = a.abs_diff(b) > Duration::from_millis(1500);
                            let elapsed = self
                                .last_pos_at
                                .is_none_or(|t| now.saturating_duration_since(t) >= POSITION_EVERY);
                            jump || (elapsed && a != b)
                        }
                        (Playback::Paused(a), Playback::Paused(b)) => {
                            // While paused, only forward an explicit seek (> 50 ms change), never
                            // poll on ticks.
                            a.abs_diff(b) > Duration::from_millis(50)
                        }
                        _ => false,
                    }
                }
            }
        };

        if meta_changed {
            self.last_meta = Some(meta.clone());
        }
        if playback_changed {
            self.last_playback = Some(playback);
            self.last_pos_at = Some(now);
        }
        Push {
            metadata: meta_changed,
            playback: playback_changed,
        }
    }
}

/// Private temp file holding encoded cover art for the OS now-playing panel. Cleaned up on drop
/// or replacement (AC-MK-2, AC-MK-5).
#[derive(Debug, Default)]
pub struct CoverFile {
    path: Option<PathBuf>,
    key: Option<String>,
}

impl CoverFile {
    /// Resolves `cover` into a `file://` URL acceptable to OS panels. Returns `None` if `cover`
    /// is `None` or cannot be written.
    pub fn resolve(&mut self, cover: Option<&Cover>) -> Option<String> {
        match cover {
            None => {
                self.clear();
                None
            }
            Some(Cover::Path(p)) => {
                self.clear();
                file_url(p)
            }
            Some(Cover::Bytes { key, bytes }) => {
                if self.key.as_deref() == Some(key.as_str())
                    && let Some(p) = &self.path
                    && p.exists()
                {
                    return file_url(p);
                }
                self.clear();
                let path = write_private_temp(bytes)?;
                let url = file_url(&path);
                self.path = Some(path);
                self.key = Some(key.clone());
                url
            }
        }
    }

    /// Deletes any temp cover file created by this handle.
    pub fn clear(&mut self) {
        if let Some(p) = self.path.take() {
            let _ = fs::remove_file(p);
        }
        self.key = None;
    }

    #[cfg(test)]
    pub(crate) fn temp_path(&self) -> Option<&Path> {
        self.path.as_deref()
    }
}

impl Drop for CoverFile {
    fn drop(&mut self) {
        self.clear();
    }
}

/// Writes `bytes` to a private temp file (0o600 on Unix) with an extension guessed from magic bytes.
fn write_private_temp(bytes: &[u8]) -> Option<PathBuf> {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    let ext = if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        "png"
    } else {
        "jpg"
    };
    let pid = std::process::id();
    let seq = NEXT.fetch_add(1, Ordering::Relaxed);
    let path = std::env::temp_dir().join(format!("lucidra-cover-{pid}-{seq}.{ext}"));
    #[cfg(unix)]
    {
        use std::io::Write;
        use std::os::unix::fs::OpenOptionsExt;
        let mut f = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&path)
            .ok()?;
        f.write_all(bytes).ok()?;
    }
    #[cfg(not(unix))]
    {
        fs::write(&path, bytes).ok()?;
    }
    Some(path)
}

/// Formats a Windows native path for `souvlaki`'s SMTC backend (`souvlaki` strips `"file://"` and
/// passes the rest verbatim to `StorageFile::GetFileFromPathAsync`, which requires an unencoded
/// native path with no leading slash).
pub fn file_url_windows(path: &str) -> String {
    format!("file://{path}")
}

/// Formats a Unix / macOS / MPRIS path as a standard percent-encoded `file://` URL.
pub fn file_url_unix(path: &str) -> String {
    let mut out = String::with_capacity(path.len() + 16);
    out.push_str("file://");
    for b in path.bytes() {
        let ch = b as char;
        let keep = ch.is_ascii_alphanumeric() || matches!(ch, '/' | '-' | '_' | '.' | '~' | ':');
        if keep {
            out.push(ch);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// Converts a local file path into the `file://` URL form accepted by the current OS's now-playing
/// backend.
pub fn file_url(path: &Path) -> Option<String> {
    let s = path.to_str()?;
    #[cfg(windows)]
    {
        Some(file_url_windows(s))
    }
    #[cfg(not(windows))]
    {
        Some(file_url_unix(s))
    }
}

#[cfg(test)]
#[path = "metadata_tests.rs"]
mod tests;
