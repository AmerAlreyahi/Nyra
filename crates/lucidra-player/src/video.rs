// SPDX-License-Identifier: GPL-3.0-or-later
//! The video engine's contract (ADR 0012, docs/specs/video-player.md): what the app asks of it,
//! what it reports back, and [`Frames`], where the render thread leaves the newest frame for the
//! app's video surface. No toolkit here (PLAN.md §3 dependency rule).
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};

/// Video file extensions (lower case) the Player opens (AC-VIDEO-1). The installers and the
/// `.desktop` file declare the same list (a test keeps them equal).
pub const EXTENSIONS: &[&str] = &[
    "mkv", "mp4", "m4v", "mov", "webm", "avi", "wmv", "flv", "ts", "m2ts", "mts", "mpg", "mpeg",
    "ogv", "3gp",
];

/// The MIME type of a video extension in [`EXTENSIONS`] (the `.desktop` file's list).
pub fn mime(ext: &str) -> &'static str {
    match ext {
        "mkv" => "video/x-matroska",
        "mp4" => "video/mp4",
        "m4v" => "video/x-m4v",
        "mov" => "video/quicktime",
        "webm" => "video/webm",
        "avi" => "video/x-msvideo",
        "wmv" => "video/x-ms-wmv",
        "flv" => "video/x-flv",
        "ts" | "m2ts" | "mts" => "video/mp2t",
        "mpg" | "mpeg" => "video/mpeg",
        "ogv" => "video/ogg",
        "3gp" => "video/3gpp",
        _ => "application/octet-stream",
    }
}

/// Subtitle file extensions (a drop of one on the Player adds it, AC-VIDEO-7).
pub const SUBTITLE_EXTENSIONS: &[&str] = &["srt", "ass", "ssa", "vtt", "sub", "sup", "idx"];

fn has_extension(path: &Path, list: &[&str]) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| list.iter().any(|x| e.eq_ignore_ascii_case(x)))
}

/// A video file by its extension (no read).
pub fn is_video(path: &Path) -> bool {
    has_extension(path, EXTENSIONS)
}

/// A subtitle file by its extension (no read).
pub fn is_subtitle(path: &Path) -> bool {
    has_extension(path, SUBTITLE_EXTENSIONS)
}

/// The options the video engine starts with (and that Settings › Player changes).
#[derive(Debug, Clone, PartialEq)]
pub struct VideoOptions {
    /// Hardware decoding (AC-VIDEO-12): copy-back decoders on the software render path.
    pub hwdec: bool,
    /// 0–100 (%).
    pub volume: u8,
    pub muted: bool,
    /// mpv's audio output (`None`: its default). Tests and `--self-test-video` use `"null"`.
    pub audio_out: Option<String>,
}

impl Default for VideoOptions {
    fn default() -> Self {
        VideoOptions {
            hwdec: true,
            volume: 80,
            muted: false,
            audio_out: None,
        }
    }
}

/// mpv's `hwdec` for the setting on the software render path (ADR 0012 §4).
pub fn hwdec_value(on: bool) -> &'static str {
    match on {
        true => "auto-copy-safe",
        false => "no",
    }
}

/// A track's kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrackKind {
    Video,
    Audio,
    Subtitle,
}

/// One of the file's tracks (mpv's `track-list`).
#[derive(Debug, Clone, PartialEq)]
pub struct Track {
    pub kind: TrackKind,
    /// mpv's id for its kind (`aid` / `sid`).
    pub id: i64,
    pub title: Option<String>,
    pub lang: Option<String>,
    pub codec: Option<String>,
    /// Audio: its channel count.
    pub channels: Option<i64>,
    /// A file beside the video (auto-loaded or added), not inside it.
    pub external: bool,
    pub selected: bool,
}

/// What the engine reports (from its own threads, through the callback it was made with).
#[derive(Debug, Clone, PartialEq)]
pub enum VideoEvent {
    /// The file the app loaded is open (paused or playing); its length when known.
    Loaded {
        path: PathBuf,
        duration: Option<f64>,
    },
    /// The length became known or changed.
    Duration(f64),
    /// The position (s): about once a second while playing and wanted, once after a seek.
    Position(f64),
    Paused(bool),
    /// The playback speed changed (1.0 = normal).
    Speed(f64),
    /// The file's tracks (and which are selected) changed.
    Tracks(Vec<Track>),
    /// The file played to its end (the last frame stays, paused).
    Ended,
    /// The file could not be played (mpv's own message).
    Failed {
        path: PathBuf,
        message: String,
    },
    /// A new frame is in [`Frames`] (at most one outstanding: see [`Frames::take`]).
    Frame,
}

/// A video engine (mpv in the app; a recording fake in tests). Every call returns at once: work
/// is queued to the engine's threads, results come back as [`VideoEvent`]s.
pub trait VideoEngine: Send + Sync {
    /// Plays `path` (replacing what plays) from `start` seconds, paused or not.
    fn load(&self, path: &Path, start: f64, paused: bool);
    fn set_paused(&self, paused: bool);
    /// Seeks to `secs`; `exact` (a click, a key, the drag's release) or to a keyframe (while
    /// dragging: fast).
    fn seek(&self, secs: f64, exact: bool);
    /// One frame forward (`true`) or back; pauses.
    fn frame_step(&self, forward: bool);
    fn set_speed(&self, speed: f64);
    fn set_volume(&self, percent: u8);
    fn set_muted(&self, muted: bool);
    /// The audio track (`None`: no audio).
    fn set_audio(&self, id: Option<i64>);
    /// The subtitle track (`None`: off).
    fn set_subtitle(&self, id: Option<i64>);
    /// Adds a subtitle file and selects it.
    fn add_subtitle(&self, path: &Path);
    fn set_hwdec(&self, on: bool);
    /// The subtitles' place, % of the picture's height from its top (mpv `sub-pos`; 100 = its
    /// default, at the bottom): raised over the controls card while it shows.
    fn set_subtitle_position(&self, percent: u32);
    /// Whether position events are wanted (the chrome is shown).
    fn want_position(&self, wanted: bool);
    /// Stops playback (the engine stays).
    fn stop(&self);
    /// Where the frames arrive.
    fn frames(&self) -> Arc<Frames>;
}

/// One rendered frame: `rgb0` rows (`R, G, B, x` bytes), `stride` bytes apart.
#[derive(Debug, Default)]
pub struct Frame {
    pub width: u32,
    pub height: u32,
    pub stride: usize,
    /// Increases with every published frame (the surface uploads a frame once).
    pub seq: u64,
    pub data: Vec<u8>,
}

impl Frame {
    /// Makes room for `w × h` (rows of 64-byte multiples); reuses the buffer when it fits.
    pub fn reserve(&mut self, w: u32, h: u32) {
        let stride = (w as usize * 4).next_multiple_of(64);
        let len = stride * h as usize;
        self.width = w;
        self.height = h;
        self.stride = stride;
        if self.data.len() != len {
            // (only when the size changes: a resize, another film; never per frame)
            self.data.resize(len, 0);
            // a much smaller size (fullscreen 4K left) gives the rest back
            if self.data.capacity() > len.saturating_mul(2) {
                self.data.shrink_to_fit();
            }
        }
    }
}

/// What the video surface uploaded last: which [`Frames`] (each engine makes its own) and its
/// frame's `seq`. A new `Frames` starts its `seq` again, so the pair is what says "seen".
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Seen {
    frames: u64,
    seq: u64,
}

#[derive(Default)]
struct Wake {
    /// mpv asked for a render (its update callback).
    update: bool,
    /// The target size changed: render the current frame again.
    resized: bool,
    stop: bool,
}

/// The hand-over between the render thread and the app's video surface (ADR 0012 §4): the
/// newest frame (the front of two reused buffers), the size the surface wants, and the render
/// thread's wake-up. The surface reads under the lock; the render thread only swaps under it.
pub struct Frames {
    /// This instance's id (process-unique): the surface's [`Seen`] belongs to one `Frames`.
    id: u64,
    /// Frames were rendered at 2 × 2 while nobody took them (minimised): the next take asks the
    /// render thread for the current frame again, so a paused film shows its real picture.
    unseen: AtomicBool,
    /// A file is loading: frames still rendered from the file it replaces are not published
    /// (set with the blank frame under the `front` lock; cleared when the new file loaded).
    loading: AtomicBool,
    front: Mutex<Frame>,
    /// The surface's size in physical px (`w << 32 | h`; 0: not drawn yet).
    target: AtomicU64,
    /// The video's display size (`w << 32 | h`; 0: no video yet), from mpv's `dwidth`/`dheight`.
    video: AtomicU64,
    /// A [`VideoEvent::Frame`] is out and no frame was taken since (one wake-up at a time).
    pending: AtomicBool,
    /// Published frames, ever (`--self-test-video`, the perf numbers).
    published: AtomicU64,
    /// The shortest time between two published frames (µs; 0: every frame). The floating
    /// player's small card and a hidden window ask for fewer (each published frame costs the app
    /// an update, a view and a redraw).
    gap_us: AtomicU64,
    wake: Mutex<Wake>,
    cv: Condvar,
}

impl Default for Frames {
    fn default() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        Frames {
            id: NEXT.fetch_add(1, Ordering::Relaxed),
            loading: AtomicBool::new(false),
            unseen: AtomicBool::new(false),
            front: Mutex::default(),
            target: AtomicU64::default(),
            video: AtomicU64::default(),
            pending: AtomicBool::default(),
            published: AtomicU64::default(),
            gap_us: AtomicU64::default(),
            wake: Mutex::default(),
            cv: Condvar::new(),
        }
    }
}

fn pack(w: u32, h: u32) -> u64 {
    (u64::from(w) << 32) | u64::from(h)
}

fn unpack(v: u64) -> (u32, u32) {
    ((v >> 32) as u32, v as u32)
}

impl Frames {
    pub fn new() -> Arc<Frames> {
        Arc::new(Frames::default())
    }

    /// Publishes at most `fps` frames a second (`None`: every frame mpv makes). Frames in
    /// between are still rendered (mpv needs them taken) but at 2 × 2 and not published.
    pub fn set_max_rate(&self, fps: Option<u32>) {
        let gap = fps
            .filter(|f| *f > 0)
            .map_or(0, |f| 1_000_000 / u64::from(f));
        self.gap_us.store(gap, Ordering::Relaxed);
    }

    /// The shortest time between two published frames (zero: no limit).
    pub fn gap(&self) -> std::time::Duration {
        std::time::Duration::from_micros(self.gap_us.load(Ordering::Relaxed))
    }

    /// The surface's size (physical px): the next render fits the video into it.
    pub fn set_target(&self, w: u32, h: u32) {
        let v = pack(w, h);
        if self.target.swap(v, Ordering::Relaxed) != v {
            self.signal(|w| w.resized = true);
        }
    }

    pub fn target(&self) -> (u32, u32) {
        unpack(self.target.load(Ordering::Relaxed))
    }

    /// The video's display size (the engine's event thread; tests).
    pub fn set_video(&self, w: u32, h: u32) {
        let v = pack(w, h);
        if self.video.swap(v, Ordering::Relaxed) != v {
            self.signal(|w| w.resized = true);
        }
    }

    pub fn video(&self) -> (u32, u32) {
        unpack(self.video.load(Ordering::Relaxed))
    }

    /// The newest frame, locked, if it is newer than `seen`; taking it allows the next wake-up.
    pub fn take(&self, seen: u64) -> Option<MutexGuard<'_, Frame>> {
        self.taken();
        let f = self.front.lock().unwrap_or_else(|e| e.into_inner());
        (f.seq > seen).then_some(f)
    }

    /// The newest frame for the surface, if it has not uploaded it yet. A `Frames` other than
    /// the one `seen` belongs to (the Player was closed and opened again: a new engine) gives
    /// its front at once, blank or not, so the old film's texture is never drawn again.
    pub fn take_new(&self, seen: &mut Seen) -> Option<MutexGuard<'_, Frame>> {
        self.taken();
        let f = self.front.lock().unwrap_or_else(|e| e.into_inner());
        let other = seen.frames != self.id;
        if !(other || f.seq > seen.seq) {
            return None;
        }
        *seen = Seen {
            frames: self.id,
            seq: f.seq,
        };
        Some(f)
    }

    /// A take: the next wake-up may come; after unseen renders, the current frame again.
    fn taken(&self) {
        self.pending.store(false, Ordering::Release);
        if self.unseen.swap(false, Ordering::AcqRel) {
            self.signal(|w| w.resized = true);
        }
    }

    /// The render thread rendered a frame at 2 × 2 that nobody will see (see `unseen`).
    pub(crate) fn mark_unseen(&self) {
        self.unseen.store(true, Ordering::Release);
    }

    /// A wake-up is out and no frame was taken since (the window does not draw: minimised).
    pub fn waiting(&self) -> bool {
        self.pending.load(Ordering::Acquire)
    }

    /// Frames published so far.
    pub fn published(&self) -> u64 {
        self.published.load(Ordering::Relaxed)
    }

    /// Nothing to show (a new file is loading): the surface draws the black stage.
    pub fn blank(&self) {
        let mut f = self.front.lock().unwrap_or_else(|e| e.into_inner());
        f.width = 0;
        f.height = 0;
        f.seq += 1;
    }

    /// A new file is loading (AC-VIDEO-2): the stage goes black, the old video's size is
    /// forgotten (a resize does not render its frame again), and nothing is published until
    /// [`Frames::loaded`] — frames mpv still renders from the file being replaced never show.
    pub fn begin_load(&self) {
        {
            let mut f = self.front.lock().unwrap_or_else(|e| e.into_inner());
            self.loading.store(true, Ordering::Release);
            f.width = 0;
            f.height = 0;
            f.seq += 1;
        }
        self.video.store(0, Ordering::Relaxed);
    }

    /// The file loaded: its frames are published again (and the current one rendered again,
    /// in case it came while the gate was shut).
    pub fn loaded(&self) {
        if self.loading.swap(false, Ordering::AcqRel) {
            self.signal(|w| w.resized = true);
        }
    }

    /// Swaps `back` in as the newest frame (no copy, no allocation); `true` when the app should
    /// be woken (no wake-up is outstanding). While a file loads nothing is published.
    pub fn publish(&self, back: &mut Frame) -> bool {
        {
            let mut f = self.front.lock().unwrap_or_else(|e| e.into_inner());
            if self.loading.load(Ordering::Acquire) {
                return false;
            }
            back.seq = f.seq + 1;
            std::mem::swap(&mut *f, back);
        }
        self.published.fetch_add(1, Ordering::Relaxed);
        !self.pending.swap(true, Ordering::AcqRel)
    }

    /// mpv's update callback (any thread; must not call mpv).
    pub(crate) fn mpv_update(&self) {
        self.signal(|w| w.update = true);
    }

    pub(crate) fn stop(&self) {
        self.signal(|w| w.stop = true);
    }

    fn signal(&self, f: impl FnOnce(&mut Wake)) {
        let mut w = self.wake.lock().unwrap_or_else(|e| e.into_inner());
        f(&mut w);
        self.cv.notify_one();
    }

    /// The render thread's wait (no timeout: it sleeps until mpv or the surface asks):
    /// `None` = stop, `Some(resized)` = render (`resized`: even without a new frame).
    pub(crate) fn wait(&self) -> Option<bool> {
        let w = self.wake.lock().unwrap_or_else(|e| e.into_inner());
        let mut w = self
            .cv
            .wait_while(w, |w| !(w.update || w.resized || w.stop))
            .unwrap_or_else(|e| e.into_inner());
        if w.stop {
            return None;
        }
        let resized = w.resized;
        w.update = false;
        w.resized = false;
        Some(resized)
    }
}

/// The render size: the video's display size fitted into the target, never larger than the
/// video (`None` while either is unknown).
pub fn fit(video: (u32, u32), target: (u32, u32)) -> Option<(u32, u32)> {
    let (vw, vh) = video;
    if vw == 0 || vh == 0 {
        return None;
    }
    // (before the surface has drawn: the video's own size, capped at 1920 × 1080)
    let (tw, th) = match target {
        (0, _) | (_, 0) => (1920, 1080),
        t => t,
    };
    let s = (f64::from(tw) / f64::from(vw))
        .min(f64::from(th) / f64::from(vh))
        .min(1.0);
    let w = ((f64::from(vw) * s).round() as u32).max(1);
    let h = ((f64::from(vh) * s).round() as u32).max(1);
    Some((w, h))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ac_video_1_video_and_subtitle_files_by_extension() {
        assert!(is_video(Path::new("/m/Film.MKV")));
        assert!(is_video(Path::new("a.mp4")));
        assert!(!is_video(Path::new("a.mp3")));
        assert!(!is_video(Path::new("mkv")));
        assert!(is_subtitle(Path::new("a.en.srt")));
        assert!(!is_subtitle(Path::new("a.mkv")));
    }

    #[test]
    fn ac_video_2_the_render_size_fits_and_never_upscales() {
        assert_eq!(fit((1920, 1080), (1280, 800)), Some((1280, 720)));
        assert_eq!(fit((3840, 2160), (2560, 1600)), Some((2560, 1440)));
        assert_eq!(fit((640, 360), (2560, 1600)), Some((640, 360)));
        assert_eq!(fit((3840, 2160), (0, 0)), Some((1920, 1080)));
        assert_eq!(fit((0, 0), (100, 100)), None);
    }

    #[test]
    fn ac_video_2_frames_swap_without_allocating_and_wake_once() {
        let frames = Frames::new();
        let mut back = Frame::default();
        back.reserve(64, 36);
        let first = back.data.as_ptr();
        assert!(frames.publish(&mut back), "the first frame wakes the app");
        back.reserve(64, 36);
        assert!(
            !frames.publish(&mut back),
            "one wake-up outstanding at a time"
        );
        // the two buffers alternate: the second publish handed the first buffer back
        assert_eq!(back.data.as_ptr(), first);
        let seq = {
            let f = frames.take(0).expect("a frame");
            assert_eq!((f.width, f.height, f.stride), (64, 36, 256));
            f.seq
        };
        assert!(
            frames.take(seq).is_none(),
            "an uploaded frame is not given twice"
        );
        back.reserve(64, 36);
        assert!(
            frames.publish(&mut back),
            "taking a frame allows the next wake-up"
        );
        frames.blank();
        let f = frames.take(seq).unwrap();
        assert_eq!(f.width, 0, "a blank frame draws the stage");
    }

    /// Review blocker: a Player closed and opened again makes a new engine whose `Frames`
    /// starts its `seq` again; the surface must not keep the old film's frame until the new
    /// one has published more frames than the old one had.
    #[test]
    fn blocker_reopen_shows_no_old_frame() {
        let old = Frames::new();
        let mut back = Frame::default();
        let mut seen = Seen::default();
        for _ in 0..100 {
            back.reserve(64, 36);
            old.publish(&mut back);
        }
        assert_eq!(old.take_new(&mut seen).unwrap().width, 64);
        assert!(old.take_new(&mut seen).is_none(), "uploaded once");
        // the next film's engine: its blank front is taken at once (the stage goes black)
        let new = Frames::new();
        let f = new
            .take_new(&mut seen)
            .expect("another Frames is never 'seen'");
        assert_eq!((f.width, f.seq), (0, 0));
        drop(f);
        // and its first frame (seq 1) is newer than nothing
        back.reserve(32, 18);
        new.publish(&mut back);
        assert_eq!(new.take_new(&mut seen).unwrap().width, 32);
    }

    /// Review: frames mpv renders from the file being replaced must not show after `load()`.
    #[test]
    fn review_frames_of_the_replaced_file_are_not_published_while_loading() {
        let frames = Frames::new();
        let mut back = Frame::default();
        back.reserve(64, 36);
        frames.publish(&mut back);
        frames.set_video(64, 36);
        let mut seen = Seen::default();
        drop(frames.take_new(&mut seen));
        frames.begin_load();
        assert_eq!(frames.video(), (0, 0), "the old size is forgotten");
        back.reserve(64, 36);
        assert!(!frames.publish(&mut back), "an old frame wakes nobody");
        let f = frames.take_new(&mut seen).expect("the blank");
        assert_eq!(
            f.width, 0,
            "the stage stays black, the old frame is not published"
        );
        drop(f);
        frames.loaded();
        assert_eq!(
            frames.wait(),
            Some(true),
            "loaded: render the current frame again"
        );
        back.reserve(32, 18);
        assert!(frames.publish(&mut back));
        assert_eq!(frames.take_new(&mut seen).unwrap().width, 32);
    }

    /// Re-review 5: after frames rendered at 2 × 2 while minimised, the first take asks for the
    /// current (perhaps paused) frame again at full size.
    #[test]
    fn rereview5_the_first_take_after_unseen_renders_re_renders() {
        let frames = Frames::new();
        frames.mark_unseen();
        drop(frames.take_new(&mut Seen::default()));
        assert_eq!(frames.wait(), Some(true), "render the current frame again");
        frames.mpv_update();
        assert_eq!(frames.wait(), Some(false), "once only");
    }

    /// Review nit: leaving 4K fullscreen gives the big buffer back.
    #[test]
    fn review_frame_buffers_shrink_when_the_size_drops() {
        let mut f = Frame::default();
        f.reserve(3840, 2160);
        f.reserve(640, 360);
        assert!(f.data.capacity() < 3840 * 4 * 2160 / 2);
        assert_eq!(f.data.len(), f.stride * 360);
    }

    #[test]
    fn ac_video_12_hwdec_maps_to_copy_back_or_off() {
        assert_eq!(hwdec_value(true), "auto-copy-safe");
        assert_eq!(hwdec_value(false), "no");
    }

    #[test]
    fn ac_video_2_the_render_wait_wakes_on_resize_and_stops() {
        let frames = Frames::new();
        frames.set_target(100, 50);
        assert_eq!(frames.wait(), Some(true));
        frames.set_target(100, 50); // same size: no wake-up
        frames.mpv_update();
        assert_eq!(frames.wait(), Some(false));
        frames.stop();
        assert_eq!(frames.wait(), None);
    }
}

/// A frame ready at `now` is held back: the last one was published less than `gap` before
/// (`Frames::set_max_rate`).
pub fn throttled(
    last: Option<std::time::Instant>,
    now: std::time::Instant,
    gap: std::time::Duration,
) -> bool {
    !gap.is_zero() && last.is_some_and(|t| now.saturating_duration_since(t) < gap)
}

#[cfg(test)]
mod rate_tests {
    use super::*;
    use std::time::{Duration, Instant};

    /// Review (film card cost): a rate limit holds frames back until its gap passed; none
    /// limits nothing.
    #[test]
    fn review_card_rate_limit_holds_frames_back() {
        let f = Frames::default();
        assert_eq!(f.gap(), Duration::ZERO);
        f.set_max_rate(Some(24));
        assert_eq!(f.gap(), Duration::from_micros(41_666));
        let t0 = Instant::now();
        assert!(
            !throttled(None, t0, f.gap()),
            "the first frame always shows"
        );
        assert!(throttled(Some(t0), t0 + Duration::from_millis(16), f.gap()));
        assert!(!throttled(
            Some(t0),
            t0 + Duration::from_millis(42),
            f.gap()
        ));
        f.set_max_rate(None);
        assert!(!throttled(Some(t0), t0 + Duration::from_millis(1), f.gap()));
    }
}
