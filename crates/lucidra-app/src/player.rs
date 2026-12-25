// SPDX-License-Identifier: GPL-3.0-or-later
//! The audio player's state and logic in the app (docs/specs/audio-player.md, ADR 0010): the
//! queue of tracks, the engine (created on the first play, dropped after a long idle), the
//! workers (dialogs, folder walks, tags, cover art: never on the UI thread) and the bridge from
//! the engine's thread to iced (one channel, one subscription, no timer).
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use iced::futures::Stream;
use iced::futures::channel::mpsc;
use iced::widget::image;
use iced::{Color, Subscription, Task};
use lucidra_core::settings;
use lucidra_kit::now_playing::Press;
use lucidra_player::mpv;
use lucidra_player::tags::{self, Art, Tags};
use lucidra_player::{Advance, AudioOptions, Event, PlaybackEngine, Queue};

/// "Previous" restarts the track once this much of it has played.
pub const RESTART_AFTER: f64 = 3.0;
/// Volume keys step.
pub const VOLUME_STEP: u8 = 5;
/// A folder walk's depth and size limits (AC-AUDIO-1).
pub const MAX_DEPTH: usize = 8;
pub const MAX_FILES: usize = 10_000;
/// Drops closer together than this are one drop (one file per OS event).
const DROP_BATCH: Duration = lucidra_kit::motion::DROP_BATCH;
/// Cover rows kept decoded (AC-AUDIO-5).
const ART_CACHE: usize = 32;
/// Waveforms kept (84 bytes each; the current track, the next and a few played ones).
const WAVE_CACHE: usize = 8;

/// A queued file.
#[derive(Debug, Clone)]
pub struct Track {
    pub path: PathBuf,
    /// The title shown: the tag's, else the file name (set when the tags arrive).
    pub title: String,
    /// `Artist · Album`, whichever of the two are known (`None`: neither).
    pub byline: Option<String>,
    /// `None` until the tag worker has read it.
    pub tags: Option<Tags>,
    /// The release year, as shown.
    pub year: Option<String>,
    art_key: Option<String>,
    /// mpv could not play it (skipped).
    pub failed: bool,
    /// The heart (this session only: favourites are stored once the library exists).
    pub favourite: bool,
}

impl Track {
    pub fn new(path: PathBuf) -> Track {
        Track {
            title: tags::file_title(&path),
            byline: None,
            path,
            tags: None,
            year: None,
            art_key: None,
            failed: false,
            favourite: false,
        }
    }

    /// The tags arrived: what the views show follows them.
    pub fn tagged(&mut self, t: Tags) {
        self.title = t.title_or(&self.path);
        self.byline = match (&t.artist, &t.album) {
            (Some(a), Some(b)) => Some(format!("{a} · {b}")),
            (Some(x), None) | (None, Some(x)) => Some(x.clone()),
            (None, None) => None,
        };
        self.art_key = art_key(&t);
        self.year = t.year.map(|y| y.to_string());
        self.tags = Some(t);
    }

    pub fn artist(&self) -> Option<&str> {
        self.tags.as_ref()?.artist.as_deref()
    }

    pub fn album(&self) -> Option<&str> {
        self.tags.as_ref()?.album.as_deref()
    }

    pub fn seconds(&self) -> Option<f64> {
        self.tags.as_ref()?.seconds
    }

    /// The key its cover is cached under (one per album folder, not per file).
    /// The key its cover is cached under (set when the tags arrive; one per album folder).
    pub fn art_key(&self) -> Option<&str> {
        self.art_key.as_deref()
    }
}

fn art_key(t: &Tags) -> Option<String> {
    Some(match t.art.as_ref()? {
        Art::Folder(p) => p.to_string_lossy().into_owned(),
        Art::Embedded(p) => {
            // (a server's song has a folder of its own in its album's)
            let up = if lucidra_core::remote::is_remote(p) {
                2
            } else {
                1
            };
            let dir = p.ancestors().nth(up).map(Path::to_string_lossy);
            let dir = dir.unwrap_or_default();
            match &t.album {
                Some(album) => format!("{dir}\u{0}{album}"),
                None => p.to_string_lossy().into_owned(),
            }
        }
    })
}

/// A cover, decoded: the row's small image and the art's colour (the stage card's tint).
#[derive(Debug, Clone)]
pub struct RowArt {
    pub row: image::Handle,
    pub tint: Color,
}

/// Why the player shows the error card.
#[derive(Debug, Clone, PartialEq)]
pub enum Failure {
    /// libmpv is not on this computer (what was tried).
    Missing(String),
    /// mpv would not start (its message).
    Start(String),
    /// The songs are on a server that is not there (what it was asked and said).
    Server(String),
    /// No track in the queue could be played (the last message).
    Unplayable(String),
}

/// The engine, as a message can carry it.
#[derive(Clone)]
pub struct Engine(pub Arc<dyn PlaybackEngine>);

impl std::fmt::Debug for Engine {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Engine")
    }
}

/// Player keys (`app::on_event` maps them; they act only with no dialog open).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Key {
    PlayPause,
    Next,
    Previous,
    SeekBack,
    SeekForward,
    /// ↑ / ↓: the queue's cursor when the queue has the keyboard, else the volume.
    Up,
    Down,
    Mute,
    Shuffle,
    Repeat,
    FocusQueue,
    /// Alt+↑ / Alt+↓: moves the queue's row.
    MoveUp,
    MoveDown,
    /// Del: removes the queue's row.
    Remove,
    /// Enter: plays the queue's row.
    Enter,
    /// Shift+Enter: the queue's row plays next.
    PlayNext,
}

#[derive(Debug, Clone)]
pub enum Msg {
    /// Ctrl+O / Ctrl+Shift+O / the empty state's button: the system dialog.
    OpenFiles,
    OpenFolder,
    /// Files and folders to queue (from the dialog or a drop); `play`: start at the first.
    Open(Vec<PathBuf>, bool),
    /// A song picked from a list (the library): the queue becomes that list and plays from its
    /// first (AC-UXF-6), instead of the list being appended to what is queued.
    PlayList(Vec<PathBuf>),
    /// A file dropped on the window (one event per file).
    Dropped(PathBuf),
    /// The drop burst is over: its files are opened together.
    DropDone,
    /// The audio files found (folders walked, sorted, filtered).
    Found(Vec<PathBuf>, bool),
    /// Tags read for these files (a batch): the row each was read for, its path, its tags.
    Tagged(Vec<(usize, PathBuf, Tags)>),
    /// A track's waveform peaks (`None`: it cannot be decoded here, or the job was cancelled).
    Wave(PathBuf, Option<Vec<u8>>),
    /// A cover decoded for its key: the row art, and the stage's image (for the current track).
    Cover(String, Option<(RowArt, image::Handle)>),
    /// The engine started (or why not).
    Started(Result<Engine, mpv::Error>),
    Engine(Event),
    Press(Press),
    Seek(f32),
    Hover(Option<f32>),
    Key(Key),
    /// The queue card's "Clear queue".
    Clear,
    /// The error card: show / hide the details, try again.
    Details,
    Retry,
    /// Settings › Player.
    Gapless(bool),
    ReplayGain(settings::ReplayGain),
    Volume(u8),
    Skip(u8),
}

/// What an update asks of the app beyond its task.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Effects {
    /// Save `settings.player` (debounced by the saver).
    pub save: bool,
    /// Show the Music page (something was opened, an error must be seen).
    pub go_music: bool,
}

/// What to do once the engine is there.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Pending {
    index: usize,
    start: f64,
    paused: bool,
}

/// A removed queue row, kept to be drawn leaving.
#[derive(Debug, Clone)]
pub struct Gone {
    pub art: Option<image::Handle>,
    pub title: String,
    pub artist: String,
    pub seconds: u32,
    pub failed: bool,
}

/// One change of the queue list still settling.
#[derive(Debug, Clone)]
pub struct ListStep {
    /// 0 to 1 as its rows settle.
    k: lucidra_kit::anim::Glide<1>,
    pub change: lucidra_kit::now_playing::Change,
    pub leaving: Option<(usize, Gone)>,
}

impl ListStep {
    /// How far its rows have settled at `now` (1 at rest).
    pub fn k(&self, now: std::time::Instant) -> f32 {
        self.k.get(0, now)
    }
}

/// The queue list's motion after moves and removals (`LIST`, AC-ML-5): the rows glide from where
/// they were drawn; a removed row leaves as a drawn copy. A held key makes several changes while
/// the first still settles: they all run (the newest on top of the older ones, so no row jumps
/// and no leaving copy is cut short), a few at most. At rest: nothing kept.
#[derive(Debug, Clone, Default)]
pub struct ListAnim {
    /// The oldest first.
    steps: Vec<ListStep>,
}

/// More changes than this in flight drop the oldest (a row may then jump by a place).
// ponytail: bounded at eight (240 ms springs at a 33 ms key repeat); a longer queue of changes
// loses its oldest, whose rows then finish at once.
const LIST_STEPS: usize = 8;

impl ListAnim {
    pub fn at_rest(_now: std::time::Instant) -> ListAnim {
        ListAnim::default()
    }

    /// The rows turn by `change` (a removed one is `gone`); with reduced motion, nothing moves.
    pub fn start(
        &mut self,
        change: lucidra_kit::now_playing::Change,
        gone: Option<(usize, Gone)>,
        now: std::time::Instant,
    ) {
        use lucidra_kit::motion::{self, Move};
        let mut k = lucidra_kit::anim::Glide::with([0.0], Move::spring(motion::LIST_OPEN), now);
        k.set([1.0], now);
        self.steps.push(ListStep {
            k,
            change,
            leaving: gone,
        });
        if self.steps.len() > LIST_STEPS {
            self.steps.remove(0);
        }
        self.prune(now);
    }

    /// The changes still settling, the oldest first.
    pub fn steps(&self) -> &[ListStep] {
        &self.steps
    }

    /// The queue was replaced: no row is where an old change says (a clear, a new list).
    pub fn reset(&mut self) {
        self.steps.clear();
    }

    /// Lets the motion go once it is over (call on a frame). Only the oldest finished ones go:
    /// a newer change still needs the older ones' places to map the rows by.
    pub fn prune(&mut self, now: std::time::Instant) {
        let done = self
            .steps
            .iter()
            .take_while(|s| !lucidra_kit::motion::Moving::moving(&s.k, now))
            .count();
        self.steps.drain(..done);
    }
}

impl lucidra_kit::motion::Moving for ListAnim {
    fn moving(&self, now: std::time::Instant) -> bool {
        self.steps
            .iter()
            .any(|s| lucidra_kit::motion::Moving::moving(&s.k, now))
    }
}

pub struct Player {
    /// The queue's rows gliding after a move or a removal.
    pub list: ListAnim,
    pub queue: Queue<Track>,
    engine: Option<Arc<dyn PlaybackEngine>>,
    /// The engine is being made (on a worker thread).
    pub starting: bool,
    /// The engine's generation (its event channel's id).
    generation: u64,
    pending: Option<Pending>,
    /// The current file is loaded in the engine (between `Started` and its end).
    loaded: bool,
    /// How many times a song has started (the same one again too).
    pub starts: u64,
    pub paused: bool,
    /// The queue played to its end (repeat off).
    pub ended: bool,
    pub position: f64,
    pub duration: Option<f64>,
    pub failure: Option<Failure>,
    pub details: bool,
    /// The queue row the keyboard is on (Q gives the queue the keyboard).
    pub focus: Option<usize>,
    /// A narrow window: the queue shown instead of the stage.
    pub queue_open: bool,
    /// The pointer over the scrubber (its handle shows).
    pub hover: Option<f32>,
    /// How far the queue list is scrolled (px): only its visible rows are built.
    pub queue_scroll: f32,
    /// Decoded covers, most recent first.
    art: Vec<(String, RowArt)>,
    /// When each cover arrived (it fades in: `THUMB_IN`).
    art_at: std::collections::HashMap<String, std::time::Instant>,
    /// The current track's stage image (only the current one is kept at that size).
    pub stage_art: Option<(String, image::Handle)>,
    art_asked: Vec<String>,
    /// Covers that did not decode (never asked again this session).
    art_failed: Vec<String>,
    /// The window's scale factor: covers are decoded for the pixels they fill.
    pub scale: f32,
    /// Waveform peaks by file, most recent first.
    waves: Vec<(PathBuf, Vec<u8>)>,
    /// Waveforms being computed, each with its cancel flag.
    wave_jobs: Vec<(PathBuf, Arc<std::sync::atomic::AtomicBool>)>,
    /// Files with no waveform here (Opus, broken): drawn flat, not asked again.
    wave_none: Vec<PathBuf>,
    /// Position events are wanted (told to the engine when it changes).
    wanted: bool,
    /// Files dropped in the current burst (one OS event each), queued together.
    dropping: Vec<PathBuf>,
    /// Where each queue row went in the saved queue (rebuilt only when the list changed).
    saved_at: Vec<Option<u32>>,
    queue_dirty: bool,
}

impl Default for Player {
    fn default() -> Self {
        Player {
            queue: Queue::new(),
            engine: None,
            starting: false,
            generation: 0,
            pending: None,
            loaded: false,
            starts: 0,
            paused: true,
            ended: false,
            position: 0.0,
            duration: None,
            failure: None,
            details: false,
            focus: None,
            queue_open: false,
            hover: None,
            queue_scroll: 0.0,
            list: ListAnim::at_rest(std::time::Instant::now()),
            art: Vec::new(),
            art_at: std::collections::HashMap::new(),
            stage_art: None,
            art_asked: Vec::new(),
            art_failed: Vec::new(),
            scale: 1.0,
            waves: Vec::new(),
            wave_jobs: Vec::new(),
            wave_none: Vec::new(),
            wanted: false,
            dropping: Vec::new(),
            saved_at: Vec::new(),
            queue_dirty: true,
        }
    }
}

/// The engine's event channel for the subscription to pick up: (generation, receiver).
static EVENTS: crate::jobs::Slot<Event> = crate::jobs::Slot::new();

/// The engine's options from Settings › Player.
pub fn options(p: &settings::Player) -> AudioOptions {
    AudioOptions {
        gapless: p.gapless,
        replaygain: p.replaygain,
        volume: p.volume(),
        muted: p.muted,
        // `LUCIDRA_AUDIO_OUT=null`: mpv's audio output by name (headless measurements, CI)
        audio_out: std::env::var("LUCIDRA_AUDIO_OUT")
            .ok()
            .filter(|ao| !ao.is_empty()),
        server: Some(crate::servers::song),
        ..AudioOptions::default()
    }
}

// One part of the music player per file (ADR 0019); the children see this file's items and imports.
mod art;
mod events;
mod files;
mod info;
mod keys;
mod play;
mod queue;
mod step;

use self::events::*;
pub use self::files::find_audio;
use self::files::*;
pub use self::queue::summary;
use self::queue::*;

#[cfg(test)]
#[path = "player_tests.rs"]
pub(crate) mod tests;

#[cfg(test)]
#[path = "player_cover_tests.rs"]
mod cover_tests;
