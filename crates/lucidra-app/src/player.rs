// SPDX-License-Identifier: GPL-3.0-or-later
//! The audio player's state and logic in the app (docs/specs/audio-player.md, ADR 0010): the
//! queue of tracks, the engine (created on the first play, dropped after a long idle), the
//! workers (dialogs, folder walks, tags, cover art: never on the UI thread) and the bridge from
//! the engine's thread to iced (one channel, one subscription, no timer).
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use iced::futures::channel::{mpsc, oneshot};
use iced::futures::{Stream, StreamExt};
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
            let dir = p.parent().map(|d| d.to_string_lossy()).unwrap_or_default();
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
static EVENTS: Mutex<Option<(u64, mpsc::UnboundedReceiver<Event>)>> = Mutex::new(None);

/// Runs `f` on a thread of its own once awaited, and resolves to its result (blocking work
/// stays off iced's executor threads).
async fn blocking<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> Option<T> {
    let (to, from) = oneshot::channel();
    std::thread::Builder::new()
        .name("lucidra-player-job".into())
        .spawn(move || {
            let _ = to.send(f());
        })
        .ok()?;
    from.await.ok()
}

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
        ..AudioOptions::default()
    }
}

impl Player {
    /// The player as the last run left it: the queue, the track and the place, paused, no
    /// engine (AC-AUDIO-8). The task reads the tags.
    pub fn restore(p: &settings::Player) -> (Player, Task<Msg>) {
        let mut player = Player::default();
        player.queue.seed(seed());
        player.queue.set_repeat(p.repeat);
        // (an entry that did not read as text is "": skipped, the index follows the others)
        let resume = p.resume();
        let mut current = None;
        let mut paths = Vec::with_capacity(p.queue.len());
        for (i, entry) in p.queue.iter().enumerate() {
            if entry.is_empty() {
                continue;
            }
            if resume.is_some_and(|(at, _)| at == i) {
                current = Some(paths.len());
            }
            paths.push(PathBuf::from(entry));
        }
        player.queue.add(paths.iter().cloned().map(Track::new));
        if let (Some(i), Some((_, at))) = (current, resume) {
            player.queue.play(i);
            player.position = at;
        }
        player.queue.set_shuffle(p.shuffle);
        let task = read_tags(paths, 0);
        (player, task)
    }

    /// The dropped burst, in name order (AC-AUDIO-1).
    fn take_drops(&mut self) -> Vec<PathBuf> {
        let mut paths = std::mem::take(&mut self.dropping);
        paths.sort_by_cached_key(|p| natural_key(p));
        paths
    }

    /// A player driving `engine` (tests: a recording fake).
    pub fn with_engine(engine: Arc<dyn PlaybackEngine>) -> Player {
        Player {
            engine: Some(engine),
            ..Player::default()
        }
    }

    pub fn has_engine(&self) -> bool {
        self.engine.is_some()
    }

    pub fn playing(&self) -> bool {
        self.loaded && !self.paused
    }

    pub fn current(&self) -> Option<&Track> {
        self.queue.current_item()
    }

    /// Previous is live: more of the track played than `RESTART_AFTER`, or a track before it.
    pub fn has_previous(&self) -> bool {
        self.position > RESTART_AFTER || self.queue.has_previous()
    }

    /// The waveform peaks of `path`, if computed.
    pub fn wave(&self, path: &Path) -> Option<&[u8]> {
        self.waves
            .iter()
            .find(|(p, _)| p == path)
            .map(|(_, w)| w.as_slice())
    }

    /// Waveforms for the current track and the preloaded next one, computed on worker threads
    /// (only while Now playing is on screen: the app calls this then); jobs for anything else
    /// are cancelled.
    // ponytail: nothing shows the waveform while the Music page is Recently played (owner
    // 2026-12-12), so the app does not ask; it comes back with the music library's Now playing.
    pub fn ask_waves(&mut self) -> Task<Msg> {
        use std::sync::atomic::{AtomicBool, Ordering};
        let mut wanted: Vec<PathBuf> = Vec::with_capacity(2);
        for i in [self.queue.current(), self.next_playable(Advance::Auto)]
            .into_iter()
            .flatten()
        {
            if let Some(t) = self.queue.get(i)
                && !wanted.contains(&t.path)
            {
                wanted.push(t.path.clone());
            }
        }
        // (a job for a track that is no longer current or next: stopped)
        self.wave_jobs.retain(|(p, flag)| {
            let keep = wanted.contains(p);
            if !keep {
                flag.store(true, Ordering::Relaxed);
            }
            keep
        });
        let mut tasks = Vec::new();
        for path in wanted {
            if self.wave(&path).is_some()
                || self.wave_none.contains(&path)
                || self.wave_jobs.iter().any(|(p, _)| *p == path)
            {
                continue;
            }
            let cancel = Arc::new(AtomicBool::new(false));
            self.wave_jobs.push((path.clone(), cancel.clone()));
            tasks.push(Task::perform(
                blocking({
                    let path = path.clone();
                    move || {
                        lucidra_media::waveform::peaks(
                            &path,
                            lucidra_media::waveform::BARS,
                            &cancel,
                        )
                    }
                }),
                move |peaks| Msg::Wave(path, peaks.flatten()),
            ));
        }
        Task::batch(tasks)
    }

    /// The current track started playing: it goes on top of Recently played (owner
    /// 2026-12-12), saved with the settings.
    fn note_played(&self, p: &mut settings::Player, fx: &mut Effects) {
        if let Some(entry) = self.current().and_then(|t| played(t, now_s())) {
            p.played(entry);
            fx.save = true;
        }
    }

    /// The covers of Recently played's songs not decoded yet (the Music page shows them: the app
    /// asks while it is on screen). The same cache and worker as the queue's rows.
    pub fn ask_recent_art(&mut self, recent: &[settings::Played]) -> Task<Msg> {
        let mut wanted: Vec<(String, Art, bool)> = Vec::new();
        for r in recent {
            let (Some(key), Some(cover)) = (&r.cover_key, &r.cover) else {
                continue;
            };
            if self.row_art(key).is_some()
                || self.art_asked.contains(key)
                || self.art_failed.contains(key)
                || wanted.iter().any(|(k, ..)| k == key)
            {
                continue;
            }
            let art = match r.embedded {
                true => Art::Embedded(PathBuf::from(cover)),
                false => Art::Folder(PathBuf::from(cover)),
            };
            wanted.push((key.clone(), art, false));
        }
        self.fetch_art(wanted)
    }

    /// How much of `key`'s cover shows at `now` (0..1): it fades in over `THUMB_IN` as it arrives.
    pub fn art_alpha(&self, key: &str, now: std::time::Instant) -> f32 {
        match self.art_at.get(key) {
            Some(at) => {
                lucidra_kit::motion::Shown::opening(lucidra_kit::motion::THUMB, *at).alpha(now)
            }
            None => 1.0,
        }
    }

    /// Forgets the covers that have finished fading in (a cover not listed shows in full).
    pub fn prune_art(&mut self, now: std::time::Instant) {
        self.art_at.retain(|_, at| {
            lucidra_kit::motion::Shown::opening(lucidra_kit::motion::THUMB, *at).moving(now)
        });
    }

    /// Some cover is still fading in at `now` (the frame clock is wanted).
    pub fn art_moving(&self, now: std::time::Instant) -> bool {
        self.art_at.values().any(|at| {
            lucidra_kit::motion::Shown::opening(lucidra_kit::motion::THUMB, *at).moving(now)
        })
    }

    /// A decoded cover's row art.
    pub fn row_art(&self, key: &str) -> Option<&RowArt> {
        self.art.iter().find(|(k, _)| k == key).map(|(_, a)| a)
    }

    /// The engine's events, while there is an engine (no timer; idle is idle).
    pub fn subscription(&self) -> Option<Subscription<Msg>> {
        (self.engine.is_some() || self.starting)
            .then(|| Subscription::run_with(self.generation, events).map(Msg::Engine))
    }

    /// Position events are wanted (Now playing or the bar is on screen).
    /// Pauses at once (× and the hand-over to a film): never starts anything, unlike Play/Pause
    /// with no engine. `true`: it was playing.
    pub fn pause_now(&mut self) -> bool {
        if !self.playing() {
            return false;
        }
        self.paused = true;
        if let Some(e) = &self.engine {
            e.set_paused(true);
        }
        true
    }

    /// Positions are asked of the engine (about once a second).
    pub fn positions_wanted(&self) -> bool {
        self.wanted
    }

    pub fn want_position(&mut self, wanted: bool) {
        if wanted != self.wanted {
            self.wanted = wanted;
            if let Some(e) = &self.engine {
                e.want_position(wanted);
            }
        }
    }

    /// Writes where the queue is into the settings (saved by the caller).
    /// The saved list is rebuilt only when the queue's list changed; a long queue keeps the
    /// `MAX_QUEUE` rows around the current one; a row whose path is not text is left out and
    /// the index still names the current track.
    pub fn remember(&mut self, p: &mut settings::Player) {
        let n = self.queue.len();
        if self.queue_dirty || self.saved_at.len() != n {
            self.queue_dirty = false;
            let max = settings::Player::MAX_QUEUE;
            let current = self.queue.current().unwrap_or(0);
            let start = match n > max {
                true => current.saturating_sub(max / 2).min(n - max),
                false => 0,
            };
            p.queue.clear();
            self.saved_at.clear();
            self.saved_at.resize(n, None);
            for (i, t) in self.queue.items().iter().enumerate().skip(start).take(max) {
                if let Some(text) = t.path.to_str() {
                    self.saved_at[i] = Some(p.queue.len() as u32);
                    p.queue.push(text.to_string());
                }
            }
        }
        p.queue_index = (self.queue.current())
            .and_then(|i| self.saved_at.get(i).copied().flatten())
            .map(|i| i as usize);
        p.queue_position = match self.ended {
            true => 0.0,
            false => self.position,
        };
        p.shuffle = self.queue.shuffle();
        p.repeat = self.queue.repeat();
    }

    pub fn update(&mut self, msg: Msg, p: &mut settings::Player) -> (Task<Msg>, Effects) {
        let mut fx = Effects::default();
        let task = self.step(msg, p, &mut fx);
        if fx.save {
            self.remember(p);
        }
        (task, fx)
    }

    fn step(&mut self, msg: Msg, p: &mut settings::Player, fx: &mut Effects) -> Task<Msg> {
        match msg {
            Msg::OpenFiles => return pick(false),
            Msg::OpenFolder => return pick(true),
            Msg::Open(paths, play) => {
                return Task::perform(blocking(move || find_audio(&paths)), move |found| {
                    Msg::Found(found.unwrap_or_default(), play)
                });
            }
            Msg::PlayList(paths) => {
                if paths.is_empty() {
                    return Task::none();
                }
                self.queue.clear();
                self.list.reset();
                // (a row focused in the old list is not a row of this one)
                self.focus = None;
                return self.step(Msg::Found(paths, true), p, fx);
            }
            Msg::Dropped(path) => {
                // one OS event per file: the burst is gathered, then opened as one, in name
                // order (the first audio file in it plays)
                self.dropping.push(path);
                if self.dropping.len() == 1 {
                    // (one short wait per drop, not a timer: nothing runs when nothing drops)
                    return Task::perform(blocking(|| std::thread::sleep(DROP_BATCH)), |_| {
                        Msg::DropDone
                    });
                }
            }
            Msg::DropDone => {
                let paths = self.take_drops();
                return self.step(Msg::Open(paths, true), p, fx);
            }
            Msg::Found(paths, play) => {
                if paths.is_empty() {
                    return Task::none();
                }
                let added = self.queue.add(paths.iter().cloned().map(Track::new));
                self.queue_dirty = true;
                fx.save = true;
                fx.go_music = play;
                let tags = read_tags(paths, added.start);
                let start = match play {
                    true => {
                        self.queue.play(added.start);
                        self.play_index(added.start, 0.0, false, p)
                    }
                    false => {
                        self.relink();
                        Task::none()
                    }
                };
                return Task::batch([tags, start]);
            }
            Msg::Tagged(batch) => {
                for (i, path, t) in batch {
                    // (the row it was read for; if the queue changed meanwhile, the row with
                    // that path)
                    let at = match self.queue.get(i) {
                        Some(track) if track.path == path => Some(i),
                        _ => (0..self.queue.len())
                            .find(|&j| self.queue.get(j).is_some_and(|t| t.path == path)),
                    };
                    // (Recently played shows the tags once they are read)
                    if let Some(r) = p.recent.iter_mut().find(|r| Path::new(&r.path) == path) {
                        let mut track = Track::new(path.clone());
                        track.tagged(t.clone());
                        if let Some(new) = played(&track, r.at)
                            && *r != new
                        {
                            *r = new;
                            fx.save = true;
                        }
                    }
                    if let Some(track) = at.and_then(|j| self.queue.get_mut(j)) {
                        track.tagged(t);
                    }
                }
                if !self.loaded && self.duration.is_none() {
                    self.duration = self.current().and_then(Track::seconds);
                }
                return self.ask_art();
            }
            Msg::Wave(path, peaks) => {
                let cancelled = !self.wave_jobs.iter().any(|(p, _)| *p == path);
                self.wave_jobs.retain(|(p, _)| *p != path);
                match peaks {
                    Some(peaks) => {
                        self.waves.retain(|(p, _)| *p != path);
                        self.waves.insert(0, (path, peaks));
                        self.waves.truncate(WAVE_CACHE);
                    }
                    None if !cancelled => self.wave_none.push(path),
                    None => {}
                }
            }
            Msg::Cover(key, images) => {
                self.art_asked.retain(|k| *k != key);
                if images.is_none() && !self.art_failed.contains(&key) {
                    self.art_failed.push(key.clone());
                }
                if let Some((row, stage)) = images {
                    if self
                        .current()
                        .and_then(|t| t.art_key().map(String::from))
                        .as_deref()
                        == Some(&key)
                    {
                        self.stage_art = Some((key.clone(), stage));
                    }
                    self.art.retain(|(k, _)| *k != key);
                    self.art_at.insert(key.clone(), std::time::Instant::now());
                    self.art.insert(0, (key, row));
                    self.art.truncate(ART_CACHE);
                }
            }
            Msg::Started(Ok(Engine(engine))) => {
                self.starting = false;
                engine.want_position(self.wanted);
                self.engine = Some(engine);
                if let Some(go) = self.pending.take() {
                    return self.play_index(go.index, go.start, go.paused, p);
                }
            }
            Msg::Started(Err(e)) => {
                self.starting = false;
                self.pending = None;
                self.failure = Some(match e {
                    mpv::Error::Missing(_) | mpv::Error::TooOld(_) => {
                        Failure::Missing(e.to_string())
                    }
                    mpv::Error::Init(why) => Failure::Start(why),
                });
                fx.go_music = true;
            }
            Msg::Engine(e) => return self.engine_event(e, p, fx),
            Msg::Press(press) => return self.press(press, p, fx),
            Msg::Seek(to) => self.seek(f64::from(to)),
            Msg::Hover(at) => self.hover = at,
            Msg::Key(k) => return self.key(k, p, fx),
            Msg::Clear => {
                self.list.reset();
                self.queue.clear();
                self.queue_dirty = true;
                self.focus = None;
                self.stop_engine();
                self.position = 0.0;
                self.duration = None;
                self.ended = false;
                self.failure = None;
                self.stage_art = None;
                fx.save = true;
            }
            Msg::Details => self.details ^= true,
            Msg::Retry => {
                self.failure = None;
                self.details = false;
                for i in 0..self.queue.len() {
                    if let Some(t) = self.queue.get_mut(i) {
                        t.failed = false;
                    }
                }
                return self.play_pause(p, fx);
            }
            Msg::Gapless(on) => {
                p.gapless = on;
                self.apply(p);
                fx.save = true;
            }
            Msg::ReplayGain(rg) => {
                p.replaygain = rg;
                self.apply(p);
                fx.save = true;
            }
            Msg::Volume(v) => {
                p.volume = v.min(100);
                if let Some(e) = &self.engine {
                    e.set_volume(p.volume);
                }
                fx.save = true;
            }
            Msg::Skip(s) => {
                p.skip_seconds = s;
                fx.save = true;
            }
        }
        Task::none()
    }

    /// The volume and mute changed elsewhere (the video Player shares them, AC-VIDEO-5).
    pub fn sync_volume(&self, p: &settings::Player) {
        if let Some(e) = &self.engine {
            e.set_volume(p.volume());
            e.set_muted(p.muted);
        }
    }

    fn apply(&self, p: &settings::Player) {
        if let Some(e) = &self.engine {
            e.apply(&options(p));
        }
    }

    fn press(&mut self, press: Press, p: &mut settings::Player, fx: &mut Effects) -> Task<Msg> {
        match press {
            Press::PlayPause => return self.play_pause(p, fx),
            Press::Previous => return self.key(Key::Previous, p, fx),
            Press::Next => return self.key(Key::Next, p, fx),
            Press::Shuffle => return self.key(Key::Shuffle, p, fx),
            Press::Repeat => return self.key(Key::Repeat, p, fx),
            Press::Mute => return self.key(Key::Mute, p, fx),
            Press::Volume(v) => return self.step(Msg::Volume(v), p, fx),
            Press::Favourite => {
                if let Some(i) = self.queue.current()
                    && let Some(t) = self.queue.get_mut(i)
                {
                    t.favourite ^= true;
                }
            }
            Press::Queue => {
                self.queue_open ^= true;
                fx.go_music = true;
            }
            Press::Open => fx.go_music = true,
            Press::Clear => return self.step(Msg::Clear, p, fx),
            // (no ⋯ menu in the design: play next is Shift+Enter, remove is Del)
            Press::More => {}
            // (the app opens the row's menu before it comes here)
            Press::RowMenu(..) => {}
            Press::Scrolled(y) => {
                self.queue_scroll = y as f32;
                return self.ask_art();
            }
            Press::Row(i) => {
                self.focus = Some(i);
                fx.save = true;
                self.queue.play(i);
                return self.play_index(i, 0.0, false, p);
            }
        }
        Task::none()
    }

    fn key(&mut self, key: Key, p: &mut settings::Player, fx: &mut Effects) -> Task<Msg> {
        let skip = f64::from(p.skip());
        match key {
            Key::PlayPause => return self.play_pause(p, fx),
            Key::Next => {
                fx.save = true;
                return match self.next_playable(Advance::User) {
                    Some(i) => self.play_index(i, 0.0, false, p),
                    // the end (repeat off): stop on the last track, which stays current
                    None => {
                        self.finish(true);
                        Task::none()
                    }
                };
            }
            Key::Previous => {
                if self.position > RESTART_AFTER {
                    self.seek(0.0);
                    return Task::none();
                }
                if let Some(i) = self.queue.peek_previous() {
                    fx.save = true;
                    return self.play_index(i, 0.0, false, p);
                }
            }
            Key::SeekBack => self.seek((self.position - skip).max(0.0)),
            Key::SeekForward => {
                let to = self.position + skip;
                match self.duration {
                    Some(d) if to >= d => return self.key(Key::Next, p, fx),
                    _ => self.seek(to),
                }
            }
            Key::Up | Key::Down => {
                let down = key == Key::Down;
                match self.focus {
                    Some(f) if !self.queue.is_empty() => {
                        let last = self.queue.len() - 1;
                        self.focus = Some(match down {
                            true => (f + 1).min(last),
                            false => f.saturating_sub(1),
                        });
                    }
                    _ => {
                        let v = match down {
                            true => p.volume().saturating_sub(VOLUME_STEP),
                            false => (p.volume() + VOLUME_STEP).min(100),
                        };
                        return self.step(Msg::Volume(v), p, fx);
                    }
                }
            }
            Key::Mute => {
                p.muted ^= true;
                if let Some(e) = &self.engine {
                    e.set_muted(p.muted);
                }
                fx.save = true;
            }
            Key::Shuffle => {
                let on = !self.queue.shuffle();
                self.queue.set_shuffle(on);
                self.relink();
                fx.save = true;
            }
            Key::Repeat => {
                self.queue.set_repeat(self.queue.repeat().cycled());
                self.relink();
                fx.save = true;
            }
            Key::FocusQueue => {
                if !self.queue.is_empty() {
                    self.focus = Some(self.queue.current().unwrap_or(0));
                    self.queue_open = true;
                    fx.go_music = true;
                }
            }
            Key::MoveUp | Key::MoveDown => {
                if let Some(f) = self.focus {
                    let by = if key == Key::MoveUp { -1 } else { 1 };
                    self.focus = self.queue.move_by(f, by);
                    if let Some(to) = self.focus.filter(|to| *to != f) {
                        let change = lucidra_kit::now_playing::Change::Moved { from: f, to };
                        self.list.start(change, None, std::time::Instant::now());
                    }
                    self.queue_dirty = true;
                    self.relink();
                    fx.save = true;
                }
            }
            Key::Remove => {
                if let Some(f) = self.focus
                    && let Some((gone, was_current)) = self.queue.remove(f)
                {
                    let gone = Gone {
                        art: (gone.art_key())
                            .and_then(|k| self.row_art(k))
                            .map(|a| a.row.clone()),
                        title: gone.title.clone(),
                        artist: gone.artist().unwrap_or("").to_string(),
                        seconds: gone.seconds().unwrap_or(0.0).round() as u32,
                        failed: gone.failed,
                    };
                    let change = lucidra_kit::now_playing::Change::Removed { at: f };
                    self.list
                        .start(change, Some((f, gone)), std::time::Instant::now());
                    self.queue_dirty = true;
                    self.focus = match self.queue.len() {
                        0 => None,
                        n => Some(f.min(n - 1)),
                    };
                    fx.save = true;
                    if was_current {
                        return match self.queue.current() {
                            Some(i) => self.play_index(i, 0.0, self.paused, p),
                            None => {
                                self.stop_engine();
                                self.position = 0.0;
                                self.duration = None;
                                Task::none()
                            }
                        };
                    }
                    self.relink();
                }
            }
            Key::Enter => {
                if let Some(f) = self.focus {
                    fx.save = true;
                    self.queue.play(f);
                    return self.play_index(f, 0.0, false, p);
                }
            }
            Key::PlayNext => {
                if let Some(f) = self.focus
                    && let Some(at) = self.queue.play_next(f)
                {
                    if at != f {
                        let change = lucidra_kit::now_playing::Change::Moved { from: f, to: at };
                        self.list.start(change, None, std::time::Instant::now());
                    }
                    self.queue_dirty = true;
                    self.focus = Some(at);
                    self.relink();
                    fx.save = true;
                }
            }
        }
        Task::none()
    }

    /// Play / pause; from nothing (or the end) the queue starts; without an engine it is made.
    fn play_pause(&mut self, p: &mut settings::Player, fx: &mut Effects) -> Task<Msg> {
        if self.queue.is_empty() {
            return Task::none();
        }
        if self.ended || self.queue.current().is_none() {
            let first = self.queue.play_order().first().copied().unwrap_or(0);
            fx.save = true;
            return self.play_index(first, 0.0, false, p);
        }
        match (&self.engine, self.loaded) {
            (Some(e), true) => {
                self.paused = !self.paused;
                e.set_paused(self.paused);
                if self.paused {
                    fx.save = true;
                }
                Task::none()
            }
            _ => {
                let i = self.queue.current().unwrap_or(0);
                self.play_index(i, self.position, false, p)
            }
        }
    }

    /// Plays row `i` from `start` (paused or not); makes the engine first when there is none.
    fn play_index(
        &mut self,
        i: usize,
        start: f64,
        paused: bool,
        p: &settings::Player,
    ) -> Task<Msg> {
        // (the play order is kept: a row the user picks was `queue.play`ed by the caller)
        if !self.queue.set_current(i) {
            return Task::none();
        }
        self.ended = false;
        self.position = start;
        self.loaded = false;
        self.paused = paused;
        self.duration = self.current().and_then(Track::seconds);
        let key = self.current().and_then(|t| t.art_key().map(String::from));
        if self.stage_art.as_ref().map(|(k, _)| k) != key.as_ref() {
            self.stage_art = None;
        }
        let art = self.ask_art();
        let Some(engine) = self.engine.clone() else {
            self.pending = Some(Pending {
                index: i,
                start,
                paused,
            });
            return Task::batch([art, self.start_engine(p)]);
        };
        if let Some(t) = self.current() {
            engine.load(&t.path, start, paused);
        }
        self.relink();
        art
    }

    /// Makes the engine on a worker thread (the first play, or after an idle shutdown).
    fn start_engine(&mut self, p: &settings::Player) -> Task<Msg> {
        if self.starting {
            return Task::none();
        }
        self.starting = true;
        self.generation += 1;
        let (to, from) = mpsc::unbounded();
        *EVENTS.lock().unwrap_or_else(|e| e.into_inner()) = Some((self.generation, from));
        let options = options(p);
        Task::perform(
            blocking(move || {
                mpv::Mpv::new(&options, move |e| {
                    let _ = to.unbounded_send(e);
                })
                .map(|m| Engine(Arc::new(m) as Arc<dyn PlaybackEngine>))
            }),
            |made| {
                Msg::Started(made.unwrap_or_else(|| {
                    Err(mpv::Error::Init("the engine's thread did not start".into()))
                }))
            },
        )
    }

    /// The next track for gapless (mpv's playlist of two), after any change.
    fn relink(&self) {
        if let Some(e) = &self.engine
            && self.queue.current().is_some()
        {
            let next = (self.next_playable(Advance::Auto))
                .and_then(|n| self.queue.get(n))
                .map(|t| t.path.as_path());
            e.set_next(next);
        }
    }

    fn seek(&mut self, to: f64) {
        let to = match self.duration {
            Some(d) => to.clamp(0.0, d),
            None => to.max(0.0),
        };
        self.position = to;
        self.ended = false;
        match (&self.engine, self.loaded) {
            (Some(e), true) => e.seek(to),
            // not loaded yet: it starts there
            _ => {
                if let Some(go) = &mut self.pending {
                    go.start = to;
                }
            }
        }
    }

    /// The next row that can play (failed rows skipped; repeat all wraps once around).
    fn next_playable(&self, why: Advance) -> Option<usize> {
        self.queue.peek_next_matching(why, |t| !t.failed)
    }

    /// The end of the queue: stopped on the last track, its progress full. `stop`: the user
    /// asked (Next at the end); after mpv's own end there is nothing to stop — a `stop` then
    /// could cut the audio still in the output's buffer.
    fn finish(&mut self, stop: bool) {
        self.ended = true;
        self.paused = true;
        self.loaded = false;
        if let Some(d) = self.duration {
            self.position = d;
        }
        if stop && let Some(e) = &self.engine {
            e.stop();
        }
    }

    fn stop_engine(&mut self) {
        self.loaded = false;
        self.paused = true;
        self.pending = None;
        if let Some(e) = &self.engine {
            e.stop();
        }
    }

    fn engine_event(&mut self, e: Event, p: &mut settings::Player, fx: &mut Effects) -> Task<Msg> {
        match e {
            Event::Started { path, duration } => {
                if self.current().is_some_and(|t| t.path == path) {
                    self.loaded = true;
                    self.ended = false;
                    if duration.is_some() {
                        self.duration = duration;
                    }
                    // (loaded paused, as a restored queue is: played once it plays)
                    if !self.paused {
                        self.note_played(p, fx);
                    }
                }
            }
            Event::Advanced { path, duration } => {
                let i = match self.next_playable(Advance::Auto) {
                    Some(i) if self.queue.get(i).is_some_and(|t| t.path == path) => Some(i),
                    _ => (0..self.queue.len())
                        .find(|&i| self.queue.get(i).is_some_and(|t| t.path == path)),
                };
                if let Some(i) = i {
                    self.queue.set_current(i);
                }
                self.loaded = true;
                self.position = 0.0;
                self.duration = duration.or_else(|| self.current().and_then(Track::seconds));
                self.relink();
                fx.save = true;
                self.note_played(p, fx);
                return self.ask_art();
            }
            Event::Duration(d) => self.duration = Some(d),
            Event::Position(t) if t.is_finite() => self.position = t.max(0.0),
            Event::Position(_) => {}
            Event::Paused(paused) => {
                if self.loaded && paused != self.paused {
                    self.paused = paused;
                    fx.save = true;
                    // (a song loaded paused that now plays; a resume of the song on top of
                    // Recently played changes nothing there)
                    let on_top = p.recent.first().map(|r| Path::new(&r.path));
                    if !paused && self.current().map(|t| t.path.as_path()) != on_top {
                        self.note_played(p, fx);
                    }
                }
            }
            Event::Ended => {
                self.finish(false);
                fx.save = true;
            }
            Event::Failed { path, message } => {
                for i in 0..self.queue.len() {
                    if let Some(t) = self.queue.get_mut(i)
                        && t.path == path
                    {
                        t.failed = true;
                    }
                }
                if !self.current().is_some_and(|t| t.path == path) {
                    self.relink();
                    return Task::none();
                }
                // skip to the next playable one; none: the error card
                if let Some(i) = self.next_playable(Advance::User) {
                    return self.play_index(i, 0.0, false, p);
                }
                self.stop_engine();
                self.failure = Some(Failure::Unplayable(message));
                fx.go_music = true;
            }
            // (a resume that raced the idle timeout: keep the engine)
            Event::IdleTimeout if self.playing() || self.pending.is_some() => {}
            Event::IdleTimeout => {
                // drop mpv (its reaper thread closes it); the next play makes a new one
                self.engine = None;
                self.loaded = false;
                self.paused = true;
                fx.save = true;
            }
        }
        Task::none()
    }

    /// Asks for the covers not yet decoded: the current track's (stage size too), the rows
    /// around it and the rows the queue is scrolled to.
    fn ask_art(&mut self) -> Task<Msg> {
        let current = self.queue.current().unwrap_or(0);
        let n = self.queue.len();
        let (shown, count) = lucidra_kit::now_playing::visible_rows(self.queue_scroll, 1200.0, n);
        let near = current.saturating_sub(4)..(current + 24).min(n);
        let rows = near.chain(
            (shown..shown + count)
                .filter(|i| !(current.saturating_sub(4)..current + 24).contains(i)),
        );
        let mut wanted: Vec<(String, Art, bool)> = Vec::new();
        for i in rows {
            let Some(t) = self.queue.get(i) else { continue };
            let Some(tags) = &t.tags else { continue };
            let (Some(key), Some(art)) = (art_key(tags), tags.art.clone()) else {
                continue;
            };
            let is_current = i == current;
            let have_row = self.row_art(&key).is_some();
            let have_stage = self.stage_art.as_ref().is_some_and(|(k, _)| *k == key);
            if (have_row && (!is_current || have_stage))
                || self.art_asked.contains(&key)
                || self.art_failed.contains(&key)
                || wanted.iter().any(|(k, ..)| *k == key)
            {
                continue;
            }
            wanted.push((key, art, is_current));
        }
        self.fetch_art(wanted)
    }

    /// Decodes the covers `wanted` (key, where, for the stage too) on a worker thread.
    fn fetch_art(&mut self, wanted: Vec<(String, Art, bool)>) -> Task<Msg> {
        if wanted.is_empty() {
            return Task::none();
        }
        self.art_asked
            .extend(wanted.iter().map(|(k, ..)| k.clone()));
        let (to, from) = mpsc::unbounded();
        let scale = self.scale;
        let _ = std::thread::Builder::new()
            .name("lucidra-cover".into())
            .spawn(move || {
                for (key, art, _) in wanted {
                    let images = tags::cover(&art)
                        .and_then(|bytes| lucidra_media::cover::decode(&bytes, scale))
                        .map(|c| {
                            let handle = |r: lucidra_media::cover::Rgba| {
                                image::Handle::from_rgba(r.width, r.height, r.pixels)
                            };
                            let [r, g, b] = c.mean;
                            (
                                RowArt {
                                    row: handle(c.row),
                                    tint: Color::from_rgb8(r, g, b),
                                },
                                handle(c.stage),
                            )
                        });
                    if to.unbounded_send((key, images)).is_err() {
                        return;
                    }
                }
            });
        Task::run(from, |(key, images)| Msg::Cover(key, images))
    }
}

/// The engine's events for the subscription of `generation` (the receiver the engine's
/// callback sends into; an empty stream when it was taken already).
fn events(generation: &u64) -> impl Stream<Item = Event> + use<> {
    let mut slot = EVENTS.lock().unwrap_or_else(|e| e.into_inner());
    let rx = match slot.take() {
        Some((g, rx)) if g == *generation => Some(rx),
        other => {
            *slot = other;
            None
        }
    };
    iced::futures::stream::iter(rx).flatten()
}

/// The system's file or folder dialog (rfd: a portal / zenity on Linux, the native one on
/// Windows and macOS), then the picks to queue and play.
// ponytail: the dialog has no parent window (not modal to Lucidra's); pass the window handle
// once iced exposes it to tasks without a window id round trip.
fn pick(folder: bool) -> Task<Msg> {
    let s = crate::i18n::s();
    let dialog = rfd::AsyncFileDialog::new();
    Task::perform(
        async move {
            match folder {
                true => (dialog.set_title(s.dialog_folder).pick_folders().await)
                    .map(|h| h.into_iter().map(|h| h.path().to_path_buf()).collect()),
                false => (dialog.set_title(s.dialog_files))
                    .add_filter(s.dialog_filter, tags::EXTENSIONS)
                    .pick_files()
                    .await
                    .map(|h| h.into_iter().map(|h| h.path().to_path_buf()).collect()),
            }
        },
        |picked: Option<Vec<PathBuf>>| Msg::Open(picked.unwrap_or_default(), true),
    )
}

/// The audio files among `paths`: files as they are (if audio), folders walked (depth ≤
/// `MAX_DEPTH`, ≤ `MAX_FILES`), each folder's files in name order, sub-folders after.
pub fn find_audio(paths: &[PathBuf]) -> Vec<PathBuf> {
    let mut out = Vec::new();
    for path in paths {
        if out.len() >= MAX_FILES {
            break;
        }
        if path.is_dir() {
            walk(path, 0, &mut out);
        } else if path.is_file() && tags::is_audio(path) {
            // (regular files only: a FIFO or a device named .mp3 would block the readers)
            out.push(path.clone());
        }
    }
    out
}

fn walk(dir: &Path, depth: usize, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let (mut files, mut dirs) = (Vec::new(), Vec::new());
    for e in entries.flatten() {
        let Ok(kind) = e.file_type() else { continue };
        // (symlinked folders are not followed: no loops; a symlinked file counts when it points
        // at a regular file; FIFOs, sockets and devices never)
        let path = e.path();
        if kind.is_dir() {
            dirs.push(path);
        } else if tags::is_audio(&path) && (kind.is_file() || (kind.is_symlink() && path.is_file()))
        {
            files.push(path);
        }
    }
    files.sort_by_cached_key(|p| natural_key(p));
    dirs.sort_by_cached_key(|p| natural_key(p));
    for f in files {
        if out.len() >= MAX_FILES {
            return;
        }
        out.push(f);
    }
    if depth < MAX_DEPTH {
        for d in dirs {
            walk(&d, depth + 1, out);
        }
    }
}

/// A file name for sorting: case-folded, numbers by value ("2 x" before "10 x").
fn natural_key(p: &Path) -> Vec<(u64, String)> {
    let name = p
        .file_name()
        .map(|n| n.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    let mut key = Vec::new();
    let mut digits = String::new();
    let mut rest = String::new();
    for ch in name.chars() {
        if ch.is_ascii_digit() {
            if !rest.is_empty() {
                key.push((u64::MAX, std::mem::take(&mut rest)));
            }
            digits.push(ch);
        } else {
            if !digits.is_empty() {
                key.push((digits.parse().unwrap_or(u64::MAX), String::new()));
                digits.clear();
            }
            rest.push(ch);
        }
    }
    if !digits.is_empty() {
        key.push((digits.parse().unwrap_or(u64::MAX), String::new()));
    }
    if !rest.is_empty() {
        key.push((u64::MAX, rest));
    }
    key
}

/// Reads the tags of `paths` on one worker thread, in order, in batches (one folder lookup
/// for cover images per folder).
fn read_tags(paths: Vec<PathBuf>, first: usize) -> Task<Msg> {
    if paths.is_empty() {
        return Task::none();
    }
    let (to, from) = mpsc::unbounded();
    let _ = std::thread::Builder::new()
        .name("lucidra-tags".into())
        .spawn(move || {
            let mut folder: Option<(PathBuf, Option<PathBuf>)> = None;
            let mut batch = Vec::with_capacity(32);
            for (k, path) in paths.into_iter().enumerate() {
                let dir = path.parent().map(Path::to_path_buf).unwrap_or_default();
                if folder.as_ref().is_none_or(|(d, _)| *d != dir) {
                    let cover = lucidra_core::folder_art::shared().get(&dir);
                    folder = Some((dir, cover));
                }
                let cover = folder.as_ref().and_then(|(_, c)| c.as_deref());
                let t = tags::read(&path, cover);
                batch.push((first + k, path, t));
                if batch.len() == 32 && to.unbounded_send(std::mem::take(&mut batch)).is_err() {
                    return;
                }
            }
            if !batch.is_empty() {
                let _ = to.unbounded_send(batch);
            }
        });
    Task::run(from, Msg::Tagged)
}

/// `t` as Recently played keeps it, played at `at` (s since 1970, UTC). `None`: its path is
/// not UTF-8 text.
// ponytail: a non-UTF-8 Linux file name is not remembered (as the queue's); store bytes once the
// music library's catalog keeps what was played.
fn played(t: &Track, at: i64) -> Option<settings::Played> {
    let art = t.tags.as_ref().and_then(|g| g.art.as_ref());
    Some(settings::Played {
        path: t.path.to_str()?.to_string(),
        title: t.title.clone(),
        artist: t.artist().map(String::from),
        at,
        cover: art.and_then(|a| a.source().to_str()).map(String::from),
        embedded: matches!(art, Some(Art::Embedded(_))),
        cover_key: t.art_key().map(String::from),
    })
}

/// Now, in seconds since 1970 (UTC).
fn now_s() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64)
}

/// A shuffle seed from the clock.
fn seed() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(1, |d| d.as_nanos() as u64)
}

/// `Album · N tracks · M min` (the queue card's header; the album is the current track's,
/// left out when unknown).
pub fn summary(q: &Queue<Track>, s: &crate::i18n::Strings) -> String {
    let n = q.len();
    let secs: f64 = q.items().iter().filter_map(Track::seconds).sum();
    let mins = (secs / 60.0) as u64; // whole minutes, as the design counts
    let (hours_minutes, minutes) = (s.hours_minutes, s.minutes);
    let length = match mins >= 60 {
        true => hours_minutes
            .replacen("{}", &(mins / 60).to_string(), 1)
            .replacen("{}", &(mins % 60).to_string(), 1),
        false => minutes.replacen("{}", &mins.to_string(), 1),
    };
    let tracks = match n {
        1 => s.tracks_one,
        _ => s.tracks_many,
    };
    let count = tracks.replacen("{}", &n.to_string(), 1);
    match q.current_item().and_then(Track::album) {
        Some(album) => format!("{album} · {count} · {length}"),
        None => format!("{count} · {length}"),
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::sync::Mutex as StdMutex;

    /// An engine that records what it was asked.
    #[derive(Default)]
    pub struct Fake {
        pub calls: StdMutex<Vec<String>>,
    }

    impl Fake {
        pub fn take(&self) -> Vec<String> {
            std::mem::take(&mut self.calls.lock().unwrap())
        }
        fn log(&self, s: String) {
            self.calls.lock().unwrap().push(s);
        }
    }

    impl PlaybackEngine for Fake {
        fn load(&self, path: &Path, start: f64, paused: bool) {
            self.log(format!("load {} {start} {paused}", name(path)));
        }
        fn set_next(&self, path: Option<&Path>) {
            self.log(format!("next {}", path.map_or("-".into(), name)));
        }
        fn set_paused(&self, paused: bool) {
            self.log(format!("paused {paused}"));
        }
        fn seek(&self, secs: f64) {
            self.log(format!("seek {secs}"));
        }
        fn set_volume(&self, percent: u8) {
            self.log(format!("volume {percent}"));
        }
        fn set_muted(&self, muted: bool) {
            self.log(format!("muted {muted}"));
        }
        fn apply(&self, o: &AudioOptions) {
            self.log(format!("apply {} {:?}", o.gapless, o.replaygain));
        }
        fn want_position(&self, wanted: bool) {
            self.log(format!("want {wanted}"));
        }
        fn stop(&self) {
            self.log("stop".into());
        }
    }

    fn name(p: &Path) -> String {
        p.file_name().unwrap().to_string_lossy().into_owned()
    }

    fn player(n: usize) -> (Player, Arc<Fake>, settings::Player) {
        let fake = Arc::new(Fake::default());
        let mut pl = Player::with_engine(fake.clone());
        pl.queue
            .add((0..n).map(|i| Track::new(PathBuf::from(format!("/m/{i}.flac")))));
        (pl, fake, settings::Player::default())
    }

    fn go(pl: &mut Player, p: &mut settings::Player, m: Msg) -> Effects {
        pl.update(m, p).1
    }

    #[test]
    fn ac_audio_3_play_loads_the_track_and_links_the_next_for_gapless() {
        let (mut pl, fake, mut p) = player(3);
        go(&mut pl, &mut p, Msg::Press(Press::Row(1)));
        assert_eq!(fake.take(), ["load 1.flac 0 false", "next 2.flac"]);
        go(
            &mut pl,
            &mut p,
            Msg::Engine(Event::Started {
                path: "/m/1.flac".into(),
                duration: Some(100.0),
            }),
        );
        assert!(pl.playing());
        // space pauses, the place is saved
        let fx = go(&mut pl, &mut p, Msg::Key(Key::PlayPause));
        assert!(fx.save);
        assert_eq!(fake.take(), ["paused true"]);
        assert_eq!(p.queue_index, Some(1));
        // gapless: mpv moved on by itself
        go(
            &mut pl,
            &mut p,
            Msg::Engine(Event::Advanced {
                path: "/m/2.flac".into(),
                duration: Some(50.0),
            }),
        );
        assert_eq!(pl.queue.current(), Some(2));
        assert_eq!(fake.take(), ["next -"], "the last one: nothing to preload");
        go(&mut pl, &mut p, Msg::Engine(Event::Ended));
        assert!(pl.ended && !pl.playing());
        assert_eq!(pl.position, 50.0, "the progress stays full");
    }

    /// Owner 2026-12-12 (Music page = Recently played): a song that starts playing goes on top
    /// of the list (saved), gapless moves add the next one, a song loaded paused counts once it
    /// plays, a resume of the song on top changes nothing, and tags read later fill its words.
    #[test]
    fn owner_2026_12_12_songs_that_play_go_on_top_of_recently_played() {
        let (mut pl, _fake, mut p) = player(3);
        let started = |i: usize| {
            Msg::Engine(Event::Started {
                path: format!("/m/{i}.flac").into(),
                duration: Some(100.0),
            })
        };
        go(&mut pl, &mut p, Msg::Press(Press::Row(1)));
        let fx = go(&mut pl, &mut p, started(1));
        assert!(fx.save, "saved with the settings");
        assert_eq!(p.recent.len(), 1);
        assert_eq!(
            (p.recent[0].path.as_str(), p.recent[0].title.as_str()),
            ("/m/1.flac", "1")
        );
        assert!(p.recent[0].at > 1_700_000_000, "when: now");
        go(
            &mut pl,
            &mut p,
            Msg::Engine(Event::Advanced {
                path: "/m/2.flac".into(),
                duration: Some(50.0),
            }),
        );
        let paths: Vec<&str> = p.recent.iter().map(|r| r.path.as_str()).collect();
        assert_eq!(paths, ["/m/2.flac", "/m/1.flac"], "newest first");
        // pause and resume the song on top: no change, no save for it
        go(&mut pl, &mut p, Msg::Engine(Event::Paused(true)));
        let before = p.recent.clone();
        go(&mut pl, &mut p, Msg::Engine(Event::Paused(false)));
        assert_eq!(p.recent, before);
        // the tags arrive: the title and artist follow
        let tags = Tags {
            title: Some("Harbour".into()),
            artist: Some("Coastlines".into()),
            ..Tags::default()
        };
        go(
            &mut pl,
            &mut p,
            Msg::Tagged(vec![(2, "/m/2.flac".into(), tags)]),
        );
        assert_eq!(
            (p.recent[0].title.as_str(), p.recent[0].artist.as_deref()),
            ("Harbour", Some("Coastlines"))
        );
        // a restored queue loads paused: not played until it plays
        let (mut back, _fake, _) = player(3);
        let mut q = settings::Player::default();
        back.paused = true;
        back.queue.play(0);
        go(&mut back, &mut q, started(0));
        assert!(q.recent.is_empty(), "loaded paused: not played");
        back.loaded = true;
        go(&mut back, &mut q, Msg::Engine(Event::Paused(false)));
        assert_eq!(q.recent.len(), 1, "played once it plays");
    }

    #[test]
    fn ac_audio_3_previous_restarts_after_three_seconds_and_seek_keys_use_the_skip() {
        let (mut pl, fake, mut p) = player(3);
        go(&mut pl, &mut p, Msg::Press(Press::Row(1)));
        go(
            &mut pl,
            &mut p,
            Msg::Engine(Event::Started {
                path: "/m/1.flac".into(),
                duration: Some(100.0),
            }),
        );
        fake.take();
        go(&mut pl, &mut p, Msg::Engine(Event::Position(30.0)));
        go(&mut pl, &mut p, Msg::Key(Key::SeekForward));
        p.skip_seconds = 10;
        go(&mut pl, &mut p, Msg::Key(Key::SeekBack));
        go(&mut pl, &mut p, Msg::Key(Key::Previous));
        assert_eq!(fake.take(), ["seek 35", "seek 25", "seek 0"]);
        go(&mut pl, &mut p, Msg::Key(Key::Previous));
        assert_eq!(pl.queue.current(), Some(0));
        assert!(!pl.has_previous(), "previous dims at the start");
    }

    #[test]
    fn ac_audio_2_removing_the_playing_row_plays_the_next_and_keys_reorder() {
        let (mut pl, fake, mut p) = player(4);
        go(&mut pl, &mut p, Msg::Press(Press::Row(1)));
        fake.take();
        go(&mut pl, &mut p, Msg::Key(Key::Down));
        assert_eq!(pl.focus, Some(2));
        go(&mut pl, &mut p, Msg::Key(Key::MoveUp));
        assert_eq!(pl.focus, Some(1));
        assert_eq!(name(&pl.queue.get(1).unwrap().path), "2.flac");
        assert_eq!(pl.queue.current(), Some(2), "the playing row moved down");
        go(&mut pl, &mut p, Msg::Key(Key::Down));
        // the playing row: the next one plays
        go(&mut pl, &mut p, Msg::Key(Key::Remove));
        assert_eq!(
            fake.take(),
            ["next 3.flac", "load 3.flac 0 false", "next -"]
        );
        assert_eq!(name(&pl.current().unwrap().path), "3.flac");
        go(&mut pl, &mut p, Msg::Clear);
        assert!(pl.queue.is_empty() && p.queue.is_empty());
    }

    /// AC-ML-5 LIST: moving a row (Alt+Up) makes the rows glide from where they were; removing
    /// one makes the rest slide up and the removed row leave as a copy; the clock stops after;
    /// reduced motion moves nothing.
    #[test]
    fn ac_ml_5_queue_reorder_and_remove_glide_and_the_clock_stops() {
        use lucidra_kit::motion::Moving;
        use lucidra_kit::now_playing::Change;
        lucidra_kit::fade::set_cpu(false);
        lucidra_kit::motion::set_reduced(false);
        let (mut pl, _fake, mut p) = player(4);
        go(&mut pl, &mut p, Msg::Press(Press::Row(1)));
        go(&mut pl, &mut p, Msg::Key(Key::Down));
        assert_eq!(pl.focus, Some(2));
        let now = std::time::Instant::now();
        assert!(!pl.list.moving(now) && pl.list.steps().is_empty());
        go(&mut pl, &mut p, Msg::Key(Key::MoveUp));
        let now = std::time::Instant::now();
        assert!(pl.list.moving(now), "the rows glide");
        let [mv] = pl.list.steps() else {
            panic!("{:?}", pl.list)
        };
        let Change::Moved { from, to } = mv.change else {
            panic!("{:?}", mv.change)
        };
        assert_eq!((from, to), (2, 1));
        let mid = mv.k(now + std::time::Duration::from_millis(60));
        assert!(mid > 0.0 && mid < 1.0, "{mid}");
        // the row now at `to` was drawn one place lower, the one it passed one place higher
        assert_eq!(mv.change.steps(1), 1.0);
        assert_eq!(mv.change.steps(2), -1.0);
        assert_eq!(mv.change.steps(3), 0.0);
        go(&mut pl, &mut p, Msg::Key(Key::Remove));
        // (the removal runs on top of the move still settling)
        let [_, rm] = pl.list.steps() else {
            panic!("{:?}", pl.list)
        };
        assert!(matches!(rm.change, Change::Removed { at: 1 }));
        let (at, gone) = rm.leaving.as_ref().expect("the removed row is kept");
        assert_eq!((*at, gone.title.as_str()), (1, "2"), "{:?}", gone.title);
        let later = now + std::time::Duration::from_secs(3);
        pl.list.prune(later);
        assert!(
            !pl.list.moving(later) && pl.list.steps().is_empty(),
            "clock off"
        );
        lucidra_kit::motion::set_reduced(true);
        go(&mut pl, &mut p, Msg::Key(Key::MoveDown));
        lucidra_kit::motion::set_reduced(false);
        assert!(!pl.list.moving(std::time::Instant::now()), "instant");
    }

    /// AC-ML-5 LIST (breaker B4): a held Delete keeps every leaving copy fading and starts each
    /// new glide from where the rows are drawn (no copy cut short, no jump of a row); the list is
    /// bounded.
    #[test]
    fn ac_ml_5_rapid_removals_keep_every_leaving_copy_and_stay_bounded() {
        lucidra_kit::fade::set_cpu(false);
        lucidra_kit::motion::set_reduced(false);
        let (mut pl, _fake, mut p) = player(30);
        pl.focus = Some(3);
        for _ in 0..6 {
            go(&mut pl, &mut p, Msg::Key(Key::Remove));
        }
        let now = std::time::Instant::now();
        let copies = pl
            .list
            .steps()
            .iter()
            .filter(|s| s.leaving.is_some())
            .count();
        assert_eq!(copies, 6, "no leaving copy was dropped for the next one");
        for _ in 0..20 {
            go(&mut pl, &mut p, Msg::Key(Key::Remove));
        }
        assert!(pl.list.steps().len() <= LIST_STEPS, "bounded");
        let later = now + std::time::Duration::from_secs(3);
        pl.list.prune(later);
        assert!(pl.list.steps().is_empty());
    }

    /// AC-ML-5 LIST (review): a queue that is replaced (cleared, or a new list picked) leaves no
    /// glide behind for rows that are not the old ones.
    #[test]
    fn ac_ml_5_a_replaced_queue_resets_the_list_motion() {
        use lucidra_kit::motion::Moving;
        lucidra_kit::fade::set_cpu(false);
        lucidra_kit::motion::set_reduced(false);
        let (mut pl, _fake, mut p) = player(5);
        pl.focus = Some(2);
        go(&mut pl, &mut p, Msg::Key(Key::Remove));
        assert!(pl.list.moving(std::time::Instant::now()));
        go(&mut pl, &mut p, Msg::Clear);
        assert!(pl.list.steps().is_empty(), "cleared");
        let (mut pl, _fake, mut p) = player(5);
        pl.focus = Some(2);
        go(&mut pl, &mut p, Msg::Key(Key::Remove));
        go(&mut pl, &mut p, Msg::PlayList(vec!["/m/new.mp3".into()]));
        assert!(pl.list.steps().is_empty(), "a new list");
    }

    #[test]
    fn ac_audio_11_a_failed_track_is_marked_and_skipped_all_failed_shows_the_card() {
        let (mut pl, fake, mut p) = player(2);
        go(&mut pl, &mut p, Msg::Press(Press::Row(0)));
        fake.take();
        go(
            &mut pl,
            &mut p,
            Msg::Engine(Event::Failed {
                path: "/m/0.flac".into(),
                message: "unrecognized file format".into(),
            }),
        );
        assert!(pl.queue.get(0).unwrap().failed);
        assert_eq!(fake.take()[0], "load 1.flac 0 false");
        let fx = go(
            &mut pl,
            &mut p,
            Msg::Engine(Event::Failed {
                path: "/m/1.flac".into(),
                message: "unrecognized file format".into(),
            }),
        );
        assert!(fx.go_music);
        assert_eq!(
            pl.failure,
            Some(Failure::Unplayable("unrecognized file format".into()))
        );
    }

    /// Review B2: a broken preloaded next — the engine says Advanced then Failed; the app moves
    /// to that row, marks it and plays the one after (no stall).
    #[test]
    fn ac_audio_11_a_broken_next_that_took_over_is_skipped() {
        let (mut pl, fake, mut p) = player(3);
        go(&mut pl, &mut p, Msg::Press(Press::Row(0)));
        fake.take();
        go(
            &mut pl,
            &mut p,
            Msg::Engine(Event::Advanced {
                path: "/m/1.flac".into(),
                duration: None,
            }),
        );
        assert_eq!(pl.queue.current(), Some(1));
        fake.take();
        go(
            &mut pl,
            &mut p,
            Msg::Engine(Event::Failed {
                path: "/m/1.flac".into(),
                message: "unrecognized file format".into(),
            }),
        );
        assert!(pl.queue.get(1).unwrap().failed);
        assert_eq!(fake.take(), ["load 2.flac 0 false", "next -"]);
        assert_eq!(pl.failure, None);
    }

    /// Review B2: with repeat all, a row that failed before is skipped by the gapless preload
    /// (it does not end playback there).
    #[test]
    fn ac_audio_11_repeat_all_preloads_past_a_failed_row() {
        let (mut pl, fake, mut p) = player(3);
        pl.queue.get_mut(1).unwrap().failed = true;
        go(&mut pl, &mut p, Msg::Key(Key::Repeat)); // off → all
        go(&mut pl, &mut p, Msg::Press(Press::Row(0)));
        assert_eq!(fake.take(), ["load 0.flac 0 false", "next 2.flac"]);
        go(
            &mut pl,
            &mut p,
            Msg::Engine(Event::Advanced {
                path: "/m/2.flac".into(),
                duration: Some(1.0),
            }),
        );
        assert_eq!(
            fake.take(),
            ["next 0.flac"],
            "wraps past the failed row to the start"
        );
    }

    /// Review should-fix 5 and the tail check: Next on the last track keeps it current; mpv's
    /// own end is not followed by a stop (it would cut the buffered tail).
    #[test]
    fn ac_audio_3_next_at_the_end_keeps_the_last_track_and_ended_does_not_stop() {
        let (mut pl, fake, mut p) = player(2);
        go(&mut pl, &mut p, Msg::Press(Press::Row(1)));
        fake.take();
        go(&mut pl, &mut p, Msg::Engine(Event::Ended));
        assert!(fake.take().is_empty(), "no stop after mpv's own end");
        assert_eq!(pl.queue.current(), Some(1));
        go(&mut pl, &mut p, Msg::Press(Press::Row(1)));
        fake.take();
        go(&mut pl, &mut p, Msg::Key(Key::Next));
        assert_eq!(pl.queue.current(), Some(1), "the last track stays current");
        assert!(pl.ended);
        assert_eq!(fake.take(), ["stop"]);
    }

    /// Review should-fix 3: an idle timeout that races a resume keeps the engine.
    #[test]
    fn ac_audio_9_an_idle_timeout_while_playing_is_ignored() {
        let (mut pl, _fake, mut p) = player(1);
        go(&mut pl, &mut p, Msg::Press(Press::Row(0)));
        go(
            &mut pl,
            &mut p,
            Msg::Engine(Event::Started {
                path: "/m/0.flac".into(),
                duration: Some(10.0),
            }),
        );
        go(&mut pl, &mut p, Msg::Engine(Event::IdleTimeout));
        assert!(pl.has_engine());
        go(&mut pl, &mut p, Msg::Engine(Event::Position(-0.3)));
        assert_eq!(pl.position, 0.0, "never negative");
    }

    /// Review should-fix 7: a drop burst is one ordered batch (one wait, not a task per file).
    #[test]
    fn ac_audio_1_a_drop_burst_is_one_batch_in_name_order() {
        let (mut pl, _fake, mut p) = player(0);
        let _ = pl.update(Msg::Dropped("/d/10 b.flac".into()), &mut p);
        let _ = pl.update(Msg::Dropped("/d/notes.txt".into()), &mut p);
        let _ = pl.update(Msg::Dropped("/d/2 a.flac".into()), &mut p);
        assert_eq!(pl.dropping.len(), 3);
        let batch: Vec<String> = pl
            .take_drops()
            .iter()
            .map(|p| p.to_string_lossy().into_owned())
            .collect();
        assert_eq!(batch, ["/d/2 a.flac", "/d/10 b.flac", "/d/notes.txt"]);
        assert!(pl.dropping.is_empty());
    }

    /// Review should-fix 8: FIFOs (and other non-regular files) named like audio are never
    /// queued or read.
    #[cfg(unix)]
    #[test]
    fn ac_audio_1_fifos_are_not_queued_or_read() {
        let dir = std::env::temp_dir().join(format!("lucidra-fifo-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let fifo = dir.join("01 pipe.mp3");
        let made = std::process::Command::new("mkfifo").arg(&fifo).status();
        if !made.is_ok_and(|s| s.success()) {
            eprintln!("SKIP: no mkfifo here");
            return;
        }
        std::fs::write(dir.join("02 good.flac"), b"x").unwrap();
        let found = find_audio(std::slice::from_ref(&dir));
        assert_eq!(found, [dir.join("02 good.flac")]);
        assert!(find_audio(std::slice::from_ref(&fifo)).is_empty());
        // the tag reader returns at once instead of blocking on the pipe
        let t = std::time::Instant::now();
        assert_eq!(tags::read(&fifo, None), Tags::default());
        assert!(t.elapsed() < Duration::from_secs(1));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Review should-fix 6: the remembered index names the current track even when an earlier
    /// path is not text, and a long queue keeps the rows around the current one.
    #[cfg(unix)]
    #[test]
    fn ac_audio_8_the_remembered_index_survives_odd_paths_and_long_queues() {
        use std::os::unix::ffi::OsStrExt;
        let (mut pl, _fake, mut p) = player(0);
        pl.queue.add([
            Track::new(PathBuf::from(std::ffi::OsStr::from_bytes(
                b"/m/bad \xff.flac",
            ))),
            Track::new("/m/b.flac".into()),
            Track::new("/m/c.flac".into()),
        ]);
        pl.queue.play(2);
        pl.remember(&mut p);
        assert_eq!(p.queue, ["/m/b.flac", "/m/c.flac"]);
        assert_eq!(p.queue_index, Some(1), "still c.flac");
        // 2,500 rows, the current one at 2,400: it is in the saved window
        let (mut pl, _fake, mut p) = player(2500);
        pl.queue.play(2400);
        pl.remember(&mut p);
        assert_eq!(p.queue.len(), settings::Player::MAX_QUEUE);
        let i = p.queue_index.expect("the current row is saved");
        assert_eq!(p.queue[i], "/m/2400.flac");
        // and it restores there; an entry that was not text is skipped, the index follows
        p.queue[0] = String::new();
        let (back, _) = Player::restore(&p);
        assert_eq!(back.current().unwrap().path, PathBuf::from("/m/2400.flac"));
    }

    /// AC-ML-4 (THUMB_IN): a cover that has just arrived fades in over `THUMB_IN` (the clock is
    /// wanted while it does and not after); one that was there all along is whole.
    #[test]
    fn ac_ml_4_a_cover_that_arrives_fades_in() {
        use std::time::{Duration, Instant};
        lucidra_kit::fade::set_cpu(false);
        lucidra_kit::motion::set_reduced(false);
        let (mut pl, _fake, mut p) = player(1);
        let handle = image::Handle::from_rgba(1, 1, vec![0, 0, 0, 255]);
        let row = RowArt {
            row: handle.clone(),
            tint: Color::BLACK,
        };
        let _ = pl.update(Msg::Cover("k".into(), Some((row, handle))), &mut p);
        let t = Instant::now();
        assert_eq!(pl.art_alpha("other", t), 1.0);
        assert!(pl.art_moving(t) && pl.art_alpha("k", t) < 0.5);
        let mid = pl.art_alpha("k", t + Duration::from_millis(80));
        assert!(mid > 0.0 && mid < 1.0, "{mid}");
        let later = t + Duration::from_secs(2);
        assert!(!pl.art_moving(later) && pl.art_alpha("k", later) == 1.0);
        // review (low): finished fades are forgotten, not scanned for ever
        pl.prune_art(t);
        assert_eq!(pl.art_at.len(), 1, "still fading: kept");
        pl.prune_art(later);
        assert!(pl.art_at.is_empty());
        assert_eq!(pl.art_alpha("k", later), 1.0);
    }

    /// Review should-fix 9: a cover that did not decode is not asked for again.
    #[test]
    fn ac_audio_5_an_undecodable_cover_is_asked_once() {
        let (mut pl, _fake, mut p) = player(1);
        pl.queue.get_mut(0).unwrap().tagged(Tags {
            art: Some(Art::Folder("/m/cover.jpg".into())),
            ..Tags::default()
        });
        let _ = pl.update(Msg::Cover("/m/cover.jpg".into(), None), &mut p);
        let _ = pl.ask_art();
        assert!(
            pl.art_asked.is_empty(),
            "not asked again: {:?}",
            pl.art_asked
        );
    }

    /// AC-UXF-6: a song picked from a list replaces the queue with that list, from that song;
    /// picking again does not append a second copy.
    #[test]
    fn ac_uxf_6_a_picked_list_replaces_the_queue() {
        let (mut pl, _fake, mut p) = player(0);
        let list = |from: usize| -> Vec<PathBuf> {
            (from..5).map(|i| format!("/m/{i}.mp3").into()).collect()
        };
        let _ = pl.update(Msg::Found(vec!["/m/old.mp3".into()], false), &mut p);
        let _ = pl.update(Msg::PlayList(list(2)), &mut p);
        assert_eq!(pl.queue.len(), 3, "old.mp3 is gone, the list is the queue");
        assert_eq!(pl.queue.get(0).unwrap().path, PathBuf::from("/m/2.mp3"));
        assert_eq!(pl.queue.current(), Some(0), "it plays from the picked song");
        let _ = pl.update(Msg::PlayList(list(2)), &mut p);
        assert_eq!(pl.queue.len(), 3, "the same pick twice is not six songs");
        let _ = pl.update(Msg::PlayList(list(4)), &mut p);
        assert_eq!(pl.queue.len(), 1);
        // an empty pick leaves the queue alone
        let _ = pl.update(Msg::PlayList(Vec::new()), &mut p);
        assert_eq!(pl.queue.len(), 1);
    }

    /// AC-UXF-6 (break B10): a picked list that replaces a longer queue leaves no focus past its
    /// end.
    #[test]
    fn ac_uxf_6_a_picked_list_clears_the_queue_focus() {
        let (mut pl, _fake, mut p) = player(0);
        let many: Vec<PathBuf> = (0..50).map(|i| format!("/m/{i}.mp3").into()).collect();
        let _ = pl.update(Msg::Found(many, false), &mut p);
        pl.focus = Some(40);
        let _ = pl.update(Msg::PlayList(vec!["/m/a.mp3".into()]), &mut p);
        assert!(
            pl.focus.is_none_or(|f| f < pl.queue.len()),
            "{:?}",
            pl.focus
        );
    }

    /// Review perf 12/13: 10,000 queued files cost the UI thread little — the tag batches are
    /// matched by row, saves do not rebuild an unchanged queue. (Prints the numbers; the bound
    /// is loose enough for a debug build on a busy runner.)
    #[test]
    fn ac_audio_9_ten_thousand_files_cost_the_ui_thread_little() {
        let n: usize = 10_000;
        let (mut pl, _fake, mut p) = player(0);
        let paths: Vec<PathBuf> = (0..n)
            .map(|i| format!("/big/d/track {i}.mp3").into())
            .collect();
        let t = std::time::Instant::now();
        let _ = pl.update(Msg::Found(paths.clone(), true), &mut p);
        let found = t.elapsed();
        let mut worst = Duration::ZERO;
        let t = std::time::Instant::now();
        for (k, chunk) in paths.chunks(32).enumerate() {
            let batch = (chunk.iter().enumerate())
                .map(|(j, path)| {
                    let tags = Tags {
                        title: Some("T".into()),
                        artist: Some("A".into()),
                        album: Some("Alb".into()),
                        seconds: Some(1.0),
                        ..Tags::default()
                    };
                    (k * 32 + j, path.clone(), tags)
                })
                .collect();
            let b = std::time::Instant::now();
            let _ = pl.update(Msg::Tagged(batch), &mut p);
            worst = worst.max(b.elapsed());
        }
        let tagged = t.elapsed();
        let t = std::time::Instant::now();
        for _ in 0..100 {
            pl.remember(&mut p);
        }
        let saves = t.elapsed();
        eprintln!(
            "10k files: Found {found:?}; {} tag batches {tagged:?} (worst {worst:?}); 100 saves {saves:?}",
            n.div_ceil(32)
        );
        assert!(pl.queue.items().iter().all(|t| t.tags.is_some()));
        assert!(tagged < Duration::from_secs(2), "{tagged:?}");
        assert!(saves < Duration::from_millis(500), "{saves:?}");
    }

    /// AC-AUDIO-6: waveforms are computed for the current and the next track only; a track
    /// change cancels the job that is no longer needed; a computed one is kept (small LRU) and
    /// one that cannot be decoded is not asked again.
    #[test]
    fn ac_audio_6_waveforms_for_current_and_next_only_cancelled_on_change() {
        let (mut pl, _fake, mut p) = player(4);
        go(&mut pl, &mut p, Msg::Press(Press::Row(0)));
        let _ = pl.ask_waves();
        let jobs: Vec<String> = pl.wave_jobs.iter().map(|(p, _)| name(p)).collect();
        assert_eq!(jobs, ["0.flac", "1.flac"]);
        let first = pl.wave_jobs[0].1.clone();
        go(&mut pl, &mut p, Msg::Press(Press::Row(2)));
        let _ = pl.ask_waves();
        assert!(
            first.load(std::sync::atomic::Ordering::Relaxed),
            "0.flac cancelled"
        );
        let jobs: Vec<String> = pl.wave_jobs.iter().map(|(p, _)| name(p)).collect();
        assert_eq!(jobs, ["2.flac", "3.flac"]);
        go(
            &mut pl,
            &mut p,
            Msg::Wave("/m/2.flac".into(), Some(vec![7; 84])),
        );
        go(&mut pl, &mut p, Msg::Wave("/m/3.flac".into(), None));
        assert_eq!(pl.wave(Path::new("/m/2.flac")).map(<[u8]>::len), Some(84));
        let _ = pl.ask_waves();
        assert!(
            pl.wave_jobs.is_empty(),
            "nothing asked again: {:?}",
            pl.wave_jobs.len()
        );
    }

    #[test]
    fn ac_audio_9_an_idle_engine_is_dropped_and_the_next_play_makes_one() {
        let (mut pl, _fake, mut p) = player(1);
        go(&mut pl, &mut p, Msg::Press(Press::Row(0)));
        go(&mut pl, &mut p, Msg::Engine(Event::IdleTimeout));
        assert!(!pl.has_engine());
        assert!(pl.subscription().is_none(), "no engine: no subscription");
        // the next play asks for an engine (the task makes it) and remembers what to play
        let _ = pl.update(Msg::Key(Key::PlayPause), &mut p);
        assert!(pl.starting);
        assert!(pl.pending.is_some());
    }

    #[test]
    fn ac_audio_8_the_place_is_remembered_and_restored_paused_without_an_engine() {
        let (mut pl, _fake, mut p) = player(3);
        go(&mut pl, &mut p, Msg::Press(Press::Row(2)));
        go(&mut pl, &mut p, Msg::Engine(Event::Position(42.5)));
        go(&mut pl, &mut p, Msg::Key(Key::Repeat));
        assert_eq!(p.queue.len(), 3);
        assert_eq!(p.queue_index, Some(2));
        assert_eq!(p.queue_position, 42.5);
        assert_eq!(p.repeat, settings::Repeat::All);
        let (back, _) = Player::restore(&p);
        assert_eq!(back.queue.current(), Some(2));
        assert_eq!(back.position, 42.5);
        assert!(back.paused && !back.has_engine() && !back.starting);
        assert_eq!(back.queue.repeat(), settings::Repeat::All);
    }

    #[test]
    fn ac_audio_1_folders_are_walked_in_name_order_and_only_audio_is_kept() {
        let dir = std::env::temp_dir().join(format!("lucidra-walk-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("CD 2")).unwrap();
        std::fs::create_dir_all(dir.join("CD 10")).unwrap();
        for f in [
            "10 b.flac",
            "2 a.mp3",
            "cover.jpg",
            "notes.txt",
            "CD 2/1.ogg",
            "CD 10/1.m4a",
        ] {
            std::fs::write(dir.join(f), b"x").unwrap();
        }
        let found: Vec<String> = find_audio(std::slice::from_ref(&dir))
            .iter()
            .map(|p| {
                p.strip_prefix(&dir)
                    .unwrap()
                    .to_string_lossy()
                    .replace('\\', "/")
            })
            .collect();
        assert_eq!(found, ["2 a.mp3", "10 b.flac", "CD 2/1.ogg", "CD 10/1.m4a"]);
        assert!(find_audio(&[dir.join("notes.txt")]).is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn ac_audio_8_settings_reach_the_engine() {
        let (mut pl, fake, mut p) = player(1);
        go(&mut pl, &mut p, Msg::Gapless(false));
        go(
            &mut pl,
            &mut p,
            Msg::ReplayGain(settings::ReplayGain::Track),
        );
        go(&mut pl, &mut p, Msg::Volume(140));
        go(&mut pl, &mut p, Msg::Key(Key::Down));
        go(&mut pl, &mut p, Msg::Key(Key::Mute));
        assert_eq!(
            fake.take(),
            [
                "apply false Album",
                "apply false Track",
                "volume 100",
                "volume 95",
                "muted true"
            ]
        );
        assert_eq!(p.volume, 95);
    }
}
