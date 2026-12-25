// SPDX-License-Identifier: GPL-3.0-or-later
//! Now-playing metadata, playback state, 1 s position throttling, and private temp cover files
//! (`docs/specs/media-keys.md`, AC-MK-2, AC-MK-5).

use std::collections::hash_map::RandomState;
use std::fs;
use std::hash::{BuildHasher, Hasher};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// Minimum interval between position-only updates while playing (AC-MK-2).
pub const POSITION_EVERY: Duration = Duration::from_secs(1);

/// No film or song is longer (a hundred years): a file may say any number, and the panels count in ticks.
const LONGEST: f64 = 3_155_760_000.0;

/// Converts a media timestamp in seconds, whatever a file says it is, to a [`Duration`].
#[allow(clippy::disallowed_methods)] // (held between nothing and `LONGEST`)
pub fn secs(seconds: f64) -> Duration {
    match seconds.is_finite() {
        true => Duration::from_secs_f64(seconds.clamp(0.0, LONGEST)),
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
    /// Monotonic play counter bumped on every new item or track restart so MPRIS `mpris:trackid`
    /// is unique even for repeat-one or tracks with identical tags (review3_mk_5).
    pub play_seq: u64,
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

/// Detects the image file extension from magic bytes (PNG, JPEG, WebP, GIF).
pub(crate) fn detect_ext(bytes: &[u8]) -> &'static str {
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        "png"
    } else if bytes.starts_with(b"\xFF\xD8\xFF") {
        "jpg"
    } else if bytes.len() >= 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        "webp"
    } else if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
        "gif"
    } else {
        "jpg"
    }
}

/// Generates an unpredictable 128-bit hex nonce using `RandomState` + timestamp + PID.
fn random_hex() -> String {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let pid = std::process::id();
    let mut h1 = RandomState::new().build_hasher();
    h1.write_u128(nanos);
    h1.write_u32(pid);
    let a = h1.finish();
    let mut h2 = RandomState::new().build_hasher();
    h2.write_u64(a);
    h2.write_usize(&a as *const u64 as usize);
    let b = h2.finish();
    format!("{a:016x}{b:016x}")
}

/// Returns whether a process id is known to be dead (used to sweep stale cover folders).
fn pid_is_dead(pid: u32) -> bool {
    if pid == std::process::id() {
        return false;
    }
    #[cfg(unix)]
    {
        // SAFETY: `kill(pid, 0)` only checks process existence without delivering a signal.
        let rc = unsafe { libc::kill(pid as libc::pid_t, 0) };
        rc == -1 && std::io::Error::last_os_error().raw_os_error() == Some(libc::ESRCH)
    }
    #[cfg(not(unix))]
    {
        let _ = pid;
        false
    }
}

/// Sweeps stale `lucidra-covers-<pid>-*` folders (from dead processes or > 24 h old) in `root`.
pub(crate) fn sweep_stale_in(root: &Path, my_pid: u32) {
    let Ok(entries) = fs::read_dir(root) else {
        return;
    };
    let cutoff = SystemTime::now().checked_sub(Duration::from_secs(24 * 3600));
    for entry in entries.flatten() {
        let name = entry.file_name();
        let Some(name) = name.to_str() else { continue };
        let Some(rest) = name.strip_prefix("lucidra-covers-") else {
            continue;
        };
        let pid = rest.split('-').next().and_then(|p| p.parse::<u32>().ok());
        if pid == Some(my_pid) {
            continue;
        }
        let dead = pid.is_some_and(pid_is_dead);
        let old = cutoff.is_some_and(|c| {
            entry
                .metadata()
                .ok()
                .and_then(|m| m.modified().ok())
                .is_some_and(|t| t < c)
        });
        if dead || old {
            let _ = fs::remove_dir_all(entry.path());
        }
    }
}

/// Returns (and lazily creates) this process's private `0o700` cover temp folder, sweeping stale
/// folders from previous runs once at start.
fn cover_dir() -> Option<&'static Path> {
    static DIR: OnceLock<Option<PathBuf>> = OnceLock::new();
    DIR.get_or_init(|| {
        let root = std::env::temp_dir();
        let pid = std::process::id();
        sweep_stale_in(&root, pid);
        for _ in 0..8 {
            let candidate = root.join(format!("lucidra-covers-{pid}-{}", random_hex()));
            #[cfg(unix)]
            let created = {
                use std::os::unix::fs::DirBuilderExt;
                fs::DirBuilder::new().mode(0o700).create(&candidate)
            };
            #[cfg(not(unix))]
            let created = fs::create_dir(&candidate);
            if created.is_ok() {
                return Some(candidate);
            }
        }
        None
    })
    .as_deref()
}

/// Writes `bytes` to an unpredictably named file inside the private `0o700` per-process cover
/// folder using exclusive creation (`create_new(true)`) on all platforms.
fn write_private_temp(bytes: &[u8]) -> Option<PathBuf> {
    let dir = cover_dir()?;
    let ext = detect_ext(bytes);
    for _ in 0..8 {
        let path = dir.join(format!("{}.{ext}", random_hex()));
        let mut opts = fs::OpenOptions::new();
        opts.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            opts.mode(0o600);
        }
        if let Ok(mut f) = opts.open(&path) {
            if f.write_all(bytes).is_ok() {
                return Some(path);
            }
            let _ = fs::remove_file(&path);
            return None;
        }
    }
    None
}

/// Minimal valid 1x1 transparent RGBA PNG (67 bytes), written once into the private `0o700`
/// per-process cover folder so Windows SMTC's `SetThumbnail` can clear a previous track's cover
/// when a new track's cover fails to load (review3_mk_3).
#[cfg(any(target_os = "windows", target_os = "macos", test))]
const TRANSPARENT_1X1_PNG: &[u8] = &[
    0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, // PNG signature
    0x00, 0x00, 0x00, 0x0D, 0x49, 0x48, 0x44, 0x52, // IHDR len + type
    0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, // 1x1
    0x08, 0x06, 0x00, 0x00, 0x00, 0x1F, 0x15, 0xC4, 0x89, // 8-bit RGBA + CRC
    0x00, 0x00, 0x00, 0x0A, 0x49, 0x44, 0x41, 0x54, // IDAT len + type
    0x78, 0x9C, 0x63, 0x00, 0x01, 0x00, 0x00, 0x05, 0x00, 0x01, // zlib 5 zero bytes
    0x0D, 0x0A, 0x2D, 0xB4, // IDAT CRC
    0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82, // IEND
];

/// Returns a `file://` URL to a private 1x1 transparent PNG written once into the per-process
/// `0o700` cover folder (used to clear stale thumbnails on Windows SMTC when cover loading fails).
#[cfg(any(target_os = "windows", target_os = "macos", test))]
pub fn blank_cover_url() -> Option<String> {
    static URL: OnceLock<Option<String>> = OnceLock::new();
    URL.get_or_init(|| {
        let path = write_private_temp(TRANSPARENT_1X1_PNG)?;
        file_url(&path)
    })
    .clone()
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
