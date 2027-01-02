// SPDX-License-Identifier: GPL-3.0-or-later
//! lucidra-library (PLAN.md §3, §6; docs/specs/library-1.md; ADR 0013): the catalog database,
//! the indexer and the thumbnail cache. The app talks to a [`Library`]: commands in, [`Event`]s
//! out; it never touches SQLite. Threads (ADR 0013 §6): `lucidra-db` owns the one write
//! connection and runs the commands; `lucidra-db-read` loads catalogs on its own read-only
//! connection; a scan runs on `lucidra-index-N` walk threads, each with a reader for the
//! incremental check. Nothing here runs on the UI thread and nothing polls: every thread sleeps on
//! a channel when there is no work.
pub mod albums;
pub mod catalog;
pub mod categories;
pub mod db;
pub mod edit;
#[cfg(test)]
mod favorites_tests;
pub mod frames;
pub mod gate;
#[cfg(test)]
mod hold_tests;
pub mod ident;
pub mod identity;
pub mod index;
pub mod kind;
pub mod mirror;
pub mod pathbytes;
pub mod people;
pub mod probe;
pub mod quality;
pub mod remote;
pub mod search;
pub mod seek;
pub mod tagging;
pub mod thumbs;
#[cfg(test)]
mod thumbs_film_tests;
#[cfg(test)]
mod thumbs_tiers_tests;
pub mod trash;
pub mod walk;
pub mod xmp;

use std::collections::{HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

pub mod films;
pub use catalog::{Catalog, Dir, Item, Sizes, Song};
pub use kind::Kind;

/// What the library is told.
#[derive(Debug, Clone, PartialEq)]
pub enum Cmd {
    /// Adds a folder (the user picked it) and scans it.
    AddRoot(PathBuf),
    /// Removes a root by id (its entries leave the catalog; its files are never touched).
    RemoveRoot(i64),
    /// Scans one root again, or every root (`None`).
    Rescan(Option<i64>),
    /// Settings › Library › Scanning changed (applies from the next scan).
    SkipHidden(bool),
    /// Stops a running scan (the rows written so far stay); the queue is cleared.
    Cancel,
    /// Holds the scan before its next file (Activity › Pause); `Resume` lets it go on. Both are
    /// forgotten when the queue empties or `Cancel` comes.
    Pause,
    Resume,
    /// Marks an asset (by id) as a favourite, or not (AC-FAV-1): written on the db thread.
    Favorite(ident::Id, bool),
    /// The user says these are films, or are not (docs/specs/films.md).
    Film(Vec<ident::Id>, bool),
    /// Everything in this folder is a film or an episode, or not any more.
    FilmFolder(PathBuf, bool),
    /// A film was watched to its end, or is to be watched again.
    Seen(ident::Id, bool),
    /// Holds background work for these reasons ([`gate::SAVER`], ...; replaces the earlier
    /// bits, `0` lifts every hold): walk threads stop between files and go on where they were.
    Hold(u8),
    /// Settings › Library › Smart categories › Write tags to XMP sidecars (AC-TAG-13).
    SetXmp(bool),
    /// Files Nyra moved to the OS trash: recorded in one batch (docs/specs/trash.md).
    Trash(Vec<trash::New>),
    /// The OS handles found for recorded files.
    Handles(Vec<(trash::Key, Vec<u8>)>),
    /// Rows forgotten (restored, expired, emptied, or gone outside Nyra).
    Untrash(Vec<trash::Key>),
    /// Asks for every row (answered with `Event::TrashRows` carrying this number).
    ListTrash(u64),
    /// Measure what the photos really hold (somebody sorts by Quality): the answers come in
    /// [`Catalog::held`], a few at a time. Once asked, it goes on until every photo has one.
    Measure,
    /// Settings › Library › Smart categories › Folders: whether root `id` is tagged (AC-TAG-12d).
    SmartRoot(i64, bool),
    /// "Delete all face data" (AC-PEOPLE-10): faces, people, names and the faces' `ml_done`.
    DeleteFaceData,
    /// A People action (name, merge, hide, not this person, the photo): answered by
    /// [`Event::PeopleDone`].
    People(people::cmd::PeopleCmd),
}

/// Why a folder was not added.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refusal {
    /// It is not a folder (or is gone).
    NotAFolder(PathBuf),
    /// It is already a library folder.
    Duplicate(PathBuf),
    /// It is inside a library folder, or holds one (the other one is given).
    Nested { path: PathBuf, other: PathBuf },
    /// The database said no (its words).
    Failed(String),
}

/// A root's state for the views.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RootState {
    /// Reachable; `scanning` while its scan runs.
    Online,
    /// The folder is not there (an unplugged drive, an unmounted share): its entries are kept
    /// and shown dimmed; no scan touches them.
    Offline,
    /// Waiting for its turn to be scanned.
    Queued,
    Scanning,
}

/// A scan's progress (the title bar's line, Settings' root rows).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Progress {
    pub root: i64,
    /// Roots in this round of scans and how many are done (`Indexing 2 of 3 folders`).
    pub of: usize,
    pub done_roots: usize,
    /// Media files found so far and checked so far in this root.
    pub found: u64,
    pub done: u64,
    /// New or changed files written so far (0 on an unchanged rescan: nothing to announce).
    pub changed: u64,
    /// The walk has listed every folder (`found` is final).
    pub walked: bool,
    /// The scan waits at the hold ([`Cmd::Hold`]): Saver mode, a user Pause.
    pub paused: bool,
}

impl Progress {
    /// The share done (0–1) of this root: checked over found; 0 while nothing is found.
    pub fn share(&self) -> f32 {
        match self.found {
            0 => 0.0,
            n => (self.done as f32 / n as f32).min(1.0),
        }
    }
}

/// What the library tells the app.
#[derive(Debug, Clone)]
pub enum Event {
    /// The catalog opened: `Ok(Some(path))` when a damaged catalog was moved to `path` and a new
    /// one made; `Err` when it could not open (its words): the library is off for this run.
    Opened(Result<Option<PathBuf>, String>),
    /// Another Lucidra has the catalog open (single-instance guard): the library is off for this
    /// run, the catalog untouched.
    InUse,
    /// A new catalog to show.
    Catalog(Arc<Catalog>),
    /// Root states by root id (on every change).
    Roots(Vec<(i64, RootState)>),
    Progress(Progress),
    /// A root's scan finished: how many files could not be read (an I/O error; 0 clears an
    /// earlier count) and up to 50 of their paths.
    Unreadable {
        root: i64,
        count: u64,
        sample: Vec<PathBuf>,
    },
    /// Every queued scan is done (or cancelled): the title bar's line goes.
    Idle,
    /// A search's answer (`search::worker`): its first page, then the rest.
    Found(search::worker::Found),
    /// A smart category page's items (`search::worker`).
    Category {
        generation: u64,
        id: &'static str,
        items: Vec<u32>,
        complete: bool,
        failed: bool,
    },
    Refused(Refusal),
    /// The library folders the user unticked in Settings › Library › Smart categories (sent once,
    /// when the catalog opens).
    SmartRoots(Vec<i64>),
    /// Rows of a scan could not be written (another program holds the catalog's write lock, the
    /// disk is full; SQLite's words): that scan removes nothing, the next one tries again.
    WriteFailed(String),
    /// Sidecar write/import pass progress (AC-TAG-14d).
    SidecarProgress {
        done: u64,
        total: u64,
    },
    /// The sidecar pass finished (AC-TAG-14d).
    SidecarIdle,
    /// Sidecars in a root could not be written or parsed (AC-TAG-14d).
    SidecarFailed {
        root: i64,
        count: u64,
        details: Vec<String>,
    },
    /// Number of tagged photos in the catalog (for the XMP confirm card, AC-TAG-13).
    TaggedPhotos(u32),
    /// The Trash record's size, after every change and once after the database opens.
    Trash(trash::Summary),
    /// The Trash record's rows (newest first), for `Cmd::ListTrash(generation)`.
    TrashRows(u64, Arc<[trash::Row]>),
    /// People or faces changed (a pass grouped faces, an action): the People pages read again.
    People(people::FaceCounts),
    /// What a People action did (the page keeps its undo).
    PeopleDone(people::cmd::PeopleDone),
}

/// How the library works (Settings).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Options {
    pub skip_hidden: bool,
    /// Write tags to XMP sidecars (AC-TAG-13; off by default).
    pub xmp: bool,
    /// Walk threads per scan.
    pub threads: usize,
    /// Scan every root when the library starts (the incremental rescan on start, PLAN Phase 3).
    pub scan_on_start: bool,
    /// How long a write waits for another connection's lock before it fails (and is retried
    /// [`RETRIES`] times).
    pub busy: Duration,
    /// Hold reasons set from the start ([`Cmd::Hold`]'s bits): a scan the library starts by
    /// itself already waits (Saver mode is on when Nyra starts).
    pub hold: u8,
    /// [`Cmd::Measure`] from the start (a page opens sorted by Quality).
    pub measure: bool,
}

impl Default for Options {
    fn default() -> Options {
        Options {
            skip_hidden: true,
            xmp: false,
            threads: std::thread::available_parallelism()
                .map(|n| n.get())
                .unwrap_or(2)
                .clamp(2, 8),
            scan_on_start: true,
            busy: db::BUSY,
            hold: 0,
            measure: false,
        }
    }
}

/// Rows written per transaction at most (PLAN Phase 3: "batched transactions, e.g. 500 rows").
pub const BATCH: usize = 500;
/// The least time between two catalog loads while a scan writes (the views refresh about once a
/// second while indexing; the last load comes when the scan ends). A load that took long spaces
/// them further ([`RELOAD_SHARE`]).
pub const RELOAD_EVERY: Duration = Duration::from_millis(1000);
/// While a scan runs, catalog loads take at most this share of the reader's time (a 100k catalog
/// loads in ~170 ms: one every ~1.7 s instead of every second).
pub const RELOAD_SHARE: u32 = 10;
/// A batch that fails because the catalog is busy (locked by another connection) is tried again
/// this many times, waiting longer each time, after SQLite's own busy wait.
pub const RETRIES: u32 = 2;
/// How long a root's reachability check (`is_dir`) may take on the db thread's behalf before the
/// root counts as offline (a stalled network mount never stalls the writer).
pub const REACH_TIMEOUT: Duration = Duration::from_millis(500);

enum Msg {
    Cmd(Cmd),
    Rows {
        stamp: i64,
        rows: Vec<db::Row>,
    },
    Done {
        root: i64,
        stamp: i64,
        complete: bool,
        /// What the scan saw, for the sweep to trust it ([`identity::missing::sweep`]).
        end: identity::missing::ScanEnd,
    },
    XmpBatch {
        stamp: u64,
        batch: xmp::pass::DbBatch,
    },
    XmpDone {
        stamp: u64,
    },
    /// A tagging result to write; answered `true` once it is in the catalog (the driver goes on
    /// then, so a kill loses at most the item in hand).
    Tag(tagging::store::Write, mpsc::SyncSender<bool>),
    /// A faces result to write, answered like [`Msg::Tag`].
    Faces(tagging::store::FaceWrite, mpsc::SyncSender<bool>),
    /// Group the faces without a person (AC-PEOPLE-3), answered `true` once applied.
    Cluster(mpsc::SyncSender<bool>),
    /// The grouping computed from a snapshot (off the writer), to apply in short batches.
    ClusterApply(
        Vec<(people::FaceId, people::PersonRef)>,
        mpsc::SyncSender<bool>,
    ),
    /// A server's items ([`remote`]), answered once they are in the catalog.
    Remote(remote::Write, mpsc::SyncSender<remote::Answer>),
    /// There are new answers in [`quality`].
    Measured,
    Shutdown,
}

/// Where the tagging driver writes its results: the library's one writer thread.
#[derive(Clone)]
pub struct TagSink(Sender<Msg>);

impl tagging::driver::Sink for TagSink {
    fn write(&self, w: tagging::store::Write) -> bool {
        let (ack, answer) = mpsc::sync_channel(1);
        self.0.send(Msg::Tag(w, ack)).is_ok() && answer.recv().unwrap_or(false)
    }

    fn write_faces(&self, w: tagging::store::FaceWrite) -> bool {
        let (ack, answer) = mpsc::sync_channel(1);
        self.0.send(Msg::Faces(w, ack)).is_ok() && answer.recv().unwrap_or(false)
    }

    fn cluster(&self) -> bool {
        let (ack, answer) = mpsc::sync_channel(1);
        self.0.send(Msg::Cluster(ack)).is_ok() && answer.recv().unwrap_or(false)
    }
}

/// The app's handle. Dropping it stops a running scan and ends the threads (they finish the
/// transaction in hand; nothing waits on the UI thread).
pub struct Library {
    tx: Sender<Msg>,
    cancel: Arc<Mutex<Arc<AtomicBool>>>,
    hold: Arc<gate::Gate>,
    search: Sender<search::worker::Msg>,
}

impl Library {
    /// Starts the library on `data` (the catalog's folder). `events` is called from library
    /// threads (it should only queue the event for the UI).
    pub fn start(
        data: PathBuf,
        options: Options,
        events: impl Fn(Event) + Send + Sync + 'static,
    ) -> Library {
        let (tx, rx) = mpsc::channel();
        let cancel = Arc::new(Mutex::new(Arc::new(AtomicBool::new(false))));
        let hold = Arc::new(gate::Gate::new(options.hold));
        let events: Arc<dyn Fn(Event) + Send + Sync> = Arc::new(events);
        let found = events.clone();
        let search = search::worker::spawn(data.clone(), move |out| match out {
            search::worker::Out::Found(f) => found(Event::Found(f)),
            search::worker::Out::Category {
                generation,
                id,
                items,
                complete,
                failed,
            } => found(Event::Category {
                generation,
                id,
                items,
                complete,
                failed,
            }),
        });
        let core = Core {
            data,
            measure: Arc::new(AtomicBool::new(options.measure)),
            options,
            events,
            tx: tx.clone(),
            cancel: cancel.clone(),
            hold: hold.clone(),
        };
        let _ = std::thread::Builder::new()
            .name("lucidra-db".into())
            .spawn(move || core.run(rx));
        Library {
            tx,
            cancel,
            hold,
            search,
        }
    }

    /// The shared pause/saver gate for background work (`Gate::wait`).
    pub fn gate(&self) -> &Arc<gate::Gate> {
        &self.hold
    }

    /// Searches `text` among `catalog`'s items (AC-SR-5): the answers come as [`Event::Found`] of
    /// this `generation`; a newer request makes an older one stale.
    pub fn search(&self, generation: u64, text: String, catalog: Arc<Catalog>) {
        let _ = self
            .search
            .send(search::worker::Msg::Search(search::worker::Request {
                generation,
                text,
                catalog,
            }));
    }

    /// Loads the items matching smart category `id` among `catalog`'s items (AC-TAG-3).
    pub fn category(&self, generation: u64, id: &'static str, catalog: Arc<Catalog>) {
        let _ = self.search.send(search::worker::Msg::Category(
            search::worker::CategoryRequest {
                generation,
                id,
                catalog,
            },
        ));
    }

    /// Where the tagging driver writes (AC-TAG-6b).
    pub fn tag_sink(&self) -> TagSink {
        TagSink(self.tx.clone())
    }

    /// Where a server's sync writes.
    pub fn shelf(&self) -> remote::Shelf {
        remote::Shelf(self.tx.clone())
    }

    pub fn send(&self, cmd: Cmd) {
        if cmd == Cmd::Cancel {
            lock(&self.cancel).store(true, Ordering::Relaxed);
            // (a scan held at the gate looks at its flag now, not when the hold is lifted)
            self.hold.wake();
        }
        let _ = self.tx.send(Msg::Cmd(cmd));
    }
}

impl Drop for Library {
    fn drop(&mut self) {
        lock(&self.cancel).store(true, Ordering::Relaxed);
        // (shutdown never hangs at a held gate)
        self.hold.close();
        let _ = self.tx.send(Msg::Shutdown);
    }
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

struct Core {
    data: PathBuf,
    options: Options,
    events: Arc<dyn Fn(Event) + Send + Sync>,
    tx: Sender<Msg>,
    /// The running scan's flag (replaced per scan).
    cancel: Arc<Mutex<Arc<AtomicBool>>>,
    /// The hold the walk threads wait at ([`Cmd::Hold`]).
    hold: Arc<gate::Gate>,
    /// [`Cmd::Measure`] was asked for.
    measure: Arc<AtomicBool>,
}

/// The writer thread's state.
struct Run {
    writer: db::Writer,
    gate: Arc<index::Gate>,
    pending: Vec<db::Row>,
    pending_stamp: i64,
    /// Roots to scan, in order; the running one.
    queue: VecDeque<i64>,
    running: Option<i64>,
    round: usize,
    round_done: usize,
    /// Roots removed while their scan ran: its rows still in flight are dropped (root ids are
    /// never reused: migration 2). Emptied when that scan's `Done` comes.
    removed: HashSet<i64>,
    /// A write of the running scan failed: it is incomplete (no sweep).
    write_failed: bool,
    /// Roots whose last scan found an empty folder on another volume than the recorded one: shown
    /// Offline until their next scan finds files.
    offline: HashSet<i64>,
    states: Vec<(i64, RootState)>,
    reload: Sender<()>,
    /// The reader thread's queue for `Cmd::ListTrash`.
    trash_list: Sender<u64>,
    last_reload: Instant,
    /// Settings › Library › Skip hidden and system folders (from the next scan on).
    skip_hidden: bool,
    xmp: bool,
    xmp_stamp: u64,
    xmp_cancel: Arc<AtomicBool>,
    xmp_running: bool,
    xmp_queued: bool,
    /// The pass threads still to be joined at quit (a pass that was cancelled may be mid-write).
    xmp_threads: Vec<std::thread::JoinHandle<()>>,
    /// How long the last catalog load took (ms), written by the reader thread.
    load_ms: Arc<std::sync::atomic::AtomicU64>,
    dirty: bool,
}

impl Core {
    fn emit(&self, e: Event) {
        (self.events)(e);
    }

    /// Tells the app how many faces and people there are now (Settings › Face data, the People
    /// pages read again).
    fn emit_people(&self) {
        let counts = db::open_reader(&self.data)
            .and_then(|c| people::store::face_counts(&c))
            .unwrap_or_default();
        self.emit(Event::People(counts));
    }

    fn run(self, rx: Receiver<Msg>) {
        // the catalog the last run left loads while the writer checks the file (an existing
        // catalog shows ~100 ms sooner at 100k items; a damaged one fails to load and is
        // replaced below, then loaded again)
        let load_ms = Arc::new(std::sync::atomic::AtomicU64::new(0));
        let opened_flag = Arc::new(AtomicBool::new(false));
        let reload = self.reader(load_ms.clone(), opened_flag.clone());
        let trash_list = self.trash_reader();
        let preloaded = self.data.join(db::FILE).exists();
        // (the schema the preload reads: older than this build's means the open below migrates it,
        // and what the preload showed, or failed to show, is not the catalog any more)
        let before: Option<u32> = preloaded
            .then(|| db::open_reader(&self.data).ok())
            .flatten()
            .and_then(|c| c.query_row("PRAGMA user_version", [], |r| r.get(0)).ok());
        if preloaded {
            let _ = reload.send(());
        }
        let (writer, opened) = match db::open(&self.data, self.options.busy) {
            Ok(w) => w,
            Err(db::Error::InUse) => {
                self.emit(Event::InUse);
                return;
            }
            Err(e) => {
                self.emit(Event::Opened(Err(e.to_string())));
                return;
            }
        };
        opened_flag.store(true, Ordering::Relaxed);
        let fine = opened == db::Opened::Fine;
        self.emit(Event::Opened(Ok(match opened {
            db::Opened::Fine => None,
            db::Opened::Replaced(p) => Some(p),
        })));
        if let Ok(s) = writer.trash_summary() {
            self.emit(Event::Trash(s));
        }
        self.emit(Event::SmartRoots(
            db::open_reader(&self.data)
                .and_then(|c| tagging::pending::roots_off(&c))
                .unwrap_or_default(),
        ));
        // (merges that could still be undone when the last run ended are final now)
        let mut writer = writer;
        let _ = people::store::purge_merged(&mut writer, None);
        self.emit_people();
        let mut run = Run {
            writer,
            gate: Arc::new(index::Gate::default()),
            pending: Vec::with_capacity(BATCH),
            pending_stamp: 0,
            queue: VecDeque::new(),
            running: None,
            round: 0,
            round_done: 0,
            removed: HashSet::new(),
            write_failed: false,
            offline: HashSet::new(),
            states: Vec::new(),
            reload,
            trash_list,
            last_reload: Instant::now(),
            load_ms,
            skip_hidden: self.options.skip_hidden,
            xmp: self.options.xmp,
            xmp_stamp: 0,
            xmp_cancel: Arc::new(AtomicBool::new(false)),
            xmp_running: false,
            xmp_queued: false,
            xmp_threads: Vec::new(),
            dirty: false,
        };
        // Load again unless the preload already showed this very catalog: not when the file was
        // replaced, migrated (owner 2026-12-22: the first start after an upgrade preloaded the old
        // schema, failed, and the Timeline stayed empty), or the preload has not succeeded (yet).
        let migrated = before.is_none_or(|v| (v as usize) < db::MIGRATIONS.len());
        let preload_ok = run.load_ms.load(Ordering::Relaxed) > 0;
        if !(preloaded && fine) || migrated || !preload_ok {
            let _ = run.reload.send(());
        }
        self.refresh_states(&mut run);
        if self.options.scan_on_start {
            let ids: Vec<i64> = run
                .writer
                .roots()
                .unwrap_or_default()
                .iter()
                .map(|r| r.id)
                .collect();
            for id in ids {
                self.queue(&mut run, id);
            }
            self.next_scan(&mut run);
        }
        while let Ok(msg) = rx.recv() {
            let mut msg = Some(msg);
            // take what is waiting before writing (batches fill; one commit for many messages)
            while let Some(m) = msg.take() {
                match m {
                    Msg::Shutdown => {
                        run.xmp_cancel.store(true, Ordering::Relaxed);
                        self.hold.close();
                        // the passes finish the file in hand; what they wrote is recorded
                        for t in std::mem::take(&mut run.xmp_threads) {
                            let _ = t.join();
                        }
                        while let Ok(m) = rx.try_recv() {
                            if let Msg::XmpBatch { stamp, batch } = m {
                                self.xmp_batch(&mut run, stamp, batch);
                            }
                        }
                        self.flush(&mut run);
                        return;
                    }
                    Msg::Rows { stamp, rows } => {
                        self.rows(&mut run, stamp, rows);
                    }
                    Msg::Done {
                        root,
                        stamp,
                        complete,
                        end,
                    } => {
                        self.flush(&mut run);
                        self.done(&mut run, root, stamp, complete, &end);
                    }
                    Msg::XmpBatch { stamp, batch } => {
                        self.xmp_batch(&mut run, stamp, batch);
                    }
                    Msg::XmpDone { stamp } => {
                        if stamp == run.xmp_stamp {
                            run.xmp_running = false;
                            if std::mem::take(&mut run.xmp_queued) && run.xmp {
                                self.start_xmp(&mut run);
                            } else {
                                self.emit(Event::SidecarIdle);
                            }
                        }
                    }
                    Msg::Cmd(cmd) => self.command(&mut run, cmd),
                    Msg::Tag(w, ack) => {
                        let _ = ack.send(run.writer.tag(&w).is_ok());
                    }
                    Msg::Remote(w, ack) => {
                        if let Err(e) = remote::run(&mut run.writer, w, &ack) {
                            eprintln!("nyra: server items not written: {e}");
                            self.emit(Event::WriteFailed(e.to_string()));
                        }
                        run.dirty = true;
                        self.refresh_states(&mut run);
                    }
                    Msg::Measured => run.dirty = true,
                    Msg::Faces(w, ack) => {
                        let _ = ack.send(run.writer.tag_faces(&w).is_ok());
                    }
                    Msg::Cluster(ack) => {
                        // the snapshot and the grouping run on a reader, not on this thread: the
                        // writer stays free (scans, user actions) until the answer comes back
                        let (data, tx) = (self.data.clone(), self.tx.clone());
                        let spawned = std::thread::Builder::new()
                            .name("lucidra-cluster".into())
                            .spawn(move || {
                                let found = db::open_reader(&data).and_then(|c| {
                                    people::store::compute_assignments(
                                        &c,
                                        &people::Config::default(),
                                    )
                                });
                                match found {
                                    Ok(a) => {
                                        let _ = tx.send(Msg::ClusterApply(a, ack));
                                    }
                                    Err(_) => {
                                        let _ = ack.send(false);
                                    }
                                }
                            });
                        let _ = spawned;
                    }
                    Msg::ClusterApply(assignments, ack) => {
                        let done = people::store::apply_cluster_assignments(
                            &mut run.writer,
                            &assignments,
                            people::MIN_FACES,
                        );
                        let _ = ack.send(done.is_ok());
                        self.emit_people();
                    }
                }
                msg = rx.try_recv().ok();
            }
            self.flush(&mut run);
            let spacing = RELOAD_EVERY.max(Duration::from_millis(
                run.load_ms.load(Ordering::Relaxed) * u64::from(RELOAD_SHARE),
            ));
            if run.dirty && (run.running.is_none() || run.last_reload.elapsed() >= spacing) {
                run.dirty = false;
                run.last_reload = Instant::now();
                let _ = run.reload.send(());
            }
        }
    }

    /// The Trash list's reader: its own read-only connection, one answer per request.
    fn trash_reader(&self) -> Sender<u64> {
        let (tx, rx) = mpsc::channel::<u64>();
        let data = self.data.clone();
        let events = self.events.clone();
        let _ = std::thread::Builder::new()
            .name("lucidra-trash-read".into())
            .spawn(move || {
                let mut conn = None;
                while let Ok(mut generation) = rx.recv() {
                    // (requests that pile up are one answer: the newest)
                    while let Ok(g) = rx.try_recv() {
                        generation = g;
                    }
                    if conn.is_none() {
                        conn = db::open_reader(&data).ok();
                    }
                    if let Some(c) = &conn {
                        match trash::list_rows(c) {
                            Ok(rows) => events(Event::TrashRows(generation, rows.into())),
                            Err(e) => eprintln!("nyra: trash list failed: {e}"),
                        }
                    }
                }
            });
        tx
    }

    /// The reader thread: loads a catalog per request (requests that pile up are one load).
    /// `opened`: set once the writer has opened (and migrated) the catalog. A load that fails
    /// before that is the preload of an older schema, which the load after the open replaces: only
    /// failures after it are told.
    fn reader(
        &self,
        load_ms: Arc<std::sync::atomic::AtomicU64>,
        opened: Arc<AtomicBool>,
    ) -> Sender<()> {
        let (tx, rx) = mpsc::channel::<()>();
        let data = self.data.clone();
        let events = self.events.clone();
        let (measure, hold, answers) = (self.measure.clone(), self.hold.clone(), self.tx.clone());
        let _ = std::thread::Builder::new()
            .name("lucidra-db-read".into())
            .spawn(move || {
                let mut conn = None;
                let mut bench: Option<quality::Bench> = None;
                while rx.recv().is_ok() {
                    while rx.try_recv().is_ok() {}
                    if conn.is_none() {
                        match db::open_reader(&data) {
                            Ok(c) => conn = Some(c),
                            Err(e) => {
                                // (never silent: an empty library with no word is the worst answer)
                                if opened.load(Ordering::Relaxed) {
                                    events(Event::Refused(Refusal::Failed(format!(
                                        "reading the catalog: {e}"
                                    ))));
                                }
                                continue;
                            }
                        }
                    }
                    let t = Instant::now();
                    let Some(c) = &conn else { continue };
                    match catalog::load(c) {
                        Ok(mut cat) => {
                            mirror::on_both(&data, c, &mut cat);
                            if measure.load(Ordering::Relaxed) {
                                let bench = bench.get_or_insert_with(|| {
                                    let answers = answers.clone();
                                    quality::Bench::open(&data, hold.clone(), move || {
                                        let _ = answers.send(Msg::Measured);
                                    })
                                });
                                bench.fill(&mut cat);
                            }
                            load_ms.store(t.elapsed().as_millis() as u64, Ordering::Relaxed);
                            let tagged = catalog::tagged_photos(c);
                            let cat = Arc::new(cat);
                            events(Event::Catalog(cat.clone()));
                            // (not before the writer has the library to itself: another Nyra may
                            // be at it)
                            if let Some(b) = &bench
                                && opened.load(Ordering::Relaxed)
                            {
                                b.list(&cat);
                            }
                            events(Event::TaggedPhotos(tagged));
                        }
                        Err(e) => {
                            if opened.load(Ordering::Relaxed) {
                                events(Event::Refused(Refusal::Failed(format!(
                                    "reading the catalog: {e}"
                                ))));
                            }
                        }
                    }
                }
            });
        tx
    }

    fn film_written(&self, run: &mut Run, done: rusqlite::Result<()>) {
        // (whatever became of it, the views show what the database holds)
        run.dirty = true;
        if let Err(e) = done {
            eprintln!("nyra: film write failed: {e}");
            self.emit(Event::WriteFailed(e.to_string()));
        }
    }

    /// Runs a write of the Trash record, then tells the app its new size.
    fn trash_write(&self, run: &mut Run, f: impl FnOnce(&mut db::Writer) -> rusqlite::Result<()>) {
        if let Err(e) = f(&mut run.writer) {
            eprintln!("nyra: trash write failed: {e}");
            self.emit(Event::WriteFailed(e.to_string()));
        }
        if let Ok(s) = run.writer.trash_summary() {
            self.emit(Event::Trash(s));
        }
    }

    fn rows(&self, run: &mut Run, stamp: i64, rows: Vec<db::Row>) {
        let n = rows.len();
        if run.pending_stamp != stamp {
            self.flush(run);
            run.pending_stamp = stamp;
        }
        let removed = &run.removed;
        run.pending.extend(rows.into_iter().filter(|r| {
            let root = match r {
                db::Row::Put { root, .. }
                | db::Row::Claim { root, .. }
                | db::Row::Rejoin { root, .. }
                | db::Row::Seen { root, .. } => *root,
            };
            !removed.contains(&root)
        }));
        run.gate.leave(n);
        if run.pending.len() >= BATCH {
            self.flush(run);
        }
    }

    fn flush(&self, run: &mut Run) {
        if run.pending.is_empty() {
            return;
        }
        for chunk in run.pending.chunks(BATCH) {
            let mut tries = 0;
            let result = loop {
                match run.writer.apply(chunk) {
                    Err(e) if busy(&e) && tries < RETRIES => {
                        tries += 1;
                        std::thread::sleep(Duration::from_millis(100) * 4u32.pow(tries - 1));
                    }
                    r => break r,
                }
            };
            if let Err(e) = result {
                // the rows of this batch are not in `temp.seen`: a sweep now would delete files
                // that exist. The scan is incomplete; the next one writes them.
                eprintln!("nyra: library write failed: {e}");
                run.write_failed = true;
                self.emit(Event::WriteFailed(e.to_string()));
            }
        }
        if run
            .pending
            .iter()
            .any(|r| !matches!(r, db::Row::Seen { .. }))
        {
            run.dirty = true;
        }
        run.pending.clear();
    }

    fn command(&self, run: &mut Run, cmd: Cmd) {
        match cmd {
            Cmd::AddRoot(path) => match self.add(run, &path) {
                Ok(id) => {
                    // (never filtered as a removed root's rows: ids are not reused, and this one
                    // is new)
                    run.removed.remove(&id);
                    run.dirty = true;
                    self.refresh_states(run);
                    self.queue(run, id);
                    self.next_scan(run);
                }
                Err(r) => self.emit(Event::Refused(r)),
            },
            Cmd::RemoveRoot(id) => {
                if run.running == Some(id) {
                    lock(&self.cancel).store(true, Ordering::Relaxed);
                    // its rows still in flight are dropped until its `Done`
                    run.removed.insert(id);
                }
                run.queue.retain(|q| *q != id);
                self.flush(run);
                if let Err(e) = run.writer.remove_root(id) {
                    self.emit(Event::Refused(Refusal::Failed(e.to_string())));
                }
                run.dirty = true;
                self.refresh_states(run);
            }
            // (the next load says what is known and has the rest measured)
            Cmd::Measure => run.dirty |= !self.measure.swap(true, Ordering::Relaxed),
            Cmd::Rescan(which) => {
                let ids: Vec<i64> = match which {
                    Some(id) => vec![id],
                    None => run
                        .writer
                        .roots()
                        .unwrap_or_default()
                        .iter()
                        .map(|r| r.id)
                        .collect(),
                };
                for id in ids {
                    self.queue(run, id);
                }
                self.next_scan(run);
            }
            Cmd::SkipHidden(on) => run.skip_hidden = on,
            Cmd::SetXmp(on) => {
                if run.xmp != on || on {
                    run.xmp = on;
                    if on {
                        let _ = run.writer.mark_sidecars_recheck();
                        if run.running.is_none() {
                            self.start_xmp(run);
                        }
                    } else {
                        run.xmp_cancel.store(true, Ordering::Relaxed);
                        self.hold.wake();
                        run.xmp_queued = false;
                        run.xmp_running = false;
                        run.xmp_stamp += 1;
                        self.emit(Event::SidecarIdle);
                    }
                }
            }
            Cmd::Favorite(id, on) => match run.writer.set_favorite(&id, on) {
                // (the views already show it: this load only confirms what the database holds)
                Ok(true) => run.dirty = true,
                Ok(false) => {}
                Err(e) => {
                    eprintln!("nyra: favourite write failed: {e}");
                    self.emit(Event::WriteFailed(e.to_string()));
                    // the views were told it is done: load what the database really holds
                    run.dirty = true;
                }
            },
            Cmd::Film(ids, on) => {
                let done = ids.iter().try_for_each(|id| run.writer.set_film(id, on));
                self.film_written(run, done);
            }
            Cmd::FilmFolder(path, on) => {
                let done = run.writer.set_film_folder(&path, on);
                self.film_written(run, done);
            }
            Cmd::Seen(id, on) => {
                let done = run.writer.set_seen(&id, on);
                self.film_written(run, done);
            }
            Cmd::Hold(bits) => self.hold.set_reasons(bits),
            Cmd::Pause => self.hold.raise(gate::USER),
            Cmd::Resume => self.hold.lower(gate::USER),
            Cmd::Trash(rows) => {
                self.trash_write(run, |w| w.trash_add(&rows));
            }
            Cmd::Handles(rows) => {
                self.trash_write(run, |w| w.trash_handles(&rows));
            }
            Cmd::Untrash(keys) => {
                self.trash_write(run, |w| w.trash_remove(&keys));
            }
            // (answered on the reader thread, off the writer's queue)
            Cmd::ListTrash(generation) => {
                let _ = run.trash_list.send(generation);
            }
            Cmd::SmartRoot(id, on) => {
                if let Err(e) = run.writer.set_smart_root(id, on) {
                    eprintln!("nyra: smart folder write failed: {e}");
                    self.emit(Event::WriteFailed(e.to_string()));
                }
            }
            Cmd::DeleteFaceData => {
                if let Err(e) = people::store::delete_all_face_data(&mut run.writer) {
                    eprintln!("nyra: deleting face data failed: {e}");
                    self.emit(Event::WriteFailed(e.to_string()));
                }
                self.emit_people();
            }
            Cmd::People(c) => {
                match people::cmd::run(&mut run.writer, c) {
                    Ok(done) => self.emit(Event::PeopleDone(done)),
                    Err(e) => {
                        eprintln!("nyra: people action failed: {e}");
                        self.emit(Event::WriteFailed(e.to_string()));
                    }
                }
                self.emit_people();
            }
            Cmd::Cancel => {
                self.hold.lower(gate::USER);
                run.queue.clear();
                lock(&self.cancel).store(true, Ordering::Relaxed);
                self.hold.wake();
                run.xmp_cancel.store(true, Ordering::Relaxed);
                self.refresh_states(run);
            }
        }
    }

    /// Adds `path` after the checks (a folder; not there yet; not inside or around another).
    fn add(&self, run: &mut Run, path: &Path) -> Result<i64, Refusal> {
        let canon = root_path(path)
            .filter(|p| p.is_dir())
            .ok_or_else(|| Refusal::NotAFolder(path.to_path_buf()))?;
        let roots = run
            .writer
            .roots()
            .map_err(|e| Refusal::Failed(e.to_string()))?;
        let fold = cfg!(windows);
        for r in &roots {
            if same_path(&r.path, &canon, fold) {
                return Err(Refusal::Duplicate(canon));
            }
            if inside(&canon, &r.path, fold) || inside(&r.path, &canon, fold) {
                return Err(Refusal::Nested {
                    path: canon,
                    other: r.path.clone(),
                });
            }
        }
        match run.writer.add_root(&canon) {
            Ok(Some(root)) => Ok(root.id),
            Ok(None) => Err(Refusal::Duplicate(canon)),
            Err(e) => Err(Refusal::Failed(e.to_string())),
        }
    }

    fn queue(&self, run: &mut Run, id: i64) {
        // (a server's items come by their own sync; there is no folder to walk)
        let server = |r: &db::Root| r.id == id && lucidra_core::remote::is_remote(&r.path);
        if run.writer.roots().is_ok_and(|all| all.iter().any(server)) {
            return;
        }
        if run.running != Some(id) && !run.queue.contains(&id) {
            if run.running.is_none() && run.queue.is_empty() {
                run.round = 0;
                run.round_done = 0;
            }
            run.queue.push_back(id);
            run.round += 1;
        }
        self.set_state(run, id, RootState::Queued);
    }

    fn set_state(&self, run: &mut Run, id: i64, s: RootState) {
        match run.states.iter_mut().find(|(i, _)| *i == id) {
            Some(e) => e.1 = s,
            None => run.states.push((id, s)),
        }
        self.emit(Event::Roots(run.states.clone()));
    }

    /// Every root's state from the disk (online or offline) and the queue.
    fn refresh_states(&self, run: &mut Run) {
        let roots = run.writer.roots().unwrap_or_default();
        let online = reachable(roots.iter().map(|r| r.path.clone()).collect());
        run.states = roots
            .iter()
            .zip(online)
            .map(|(r, online)| {
                let s = if run.running == Some(r.id) {
                    RootState::Scanning
                } else if !online || run.offline.contains(&r.id) {
                    RootState::Offline
                } else if run.queue.contains(&r.id) {
                    RootState::Queued
                } else {
                    RootState::Online
                };
                (r.id, s)
            })
            .collect();
        self.emit(Event::Roots(run.states.clone()));
    }

    /// Starts the next queued scan when none runs.
    fn next_scan(&self, run: &mut Run) {
        while run.running.is_none() {
            let Some(id) = run.queue.pop_front() else {
                self.hold.lower(gate::USER);
                self.emit(Event::Idle);
                return;
            };
            let roots = run.writer.roots().unwrap_or_default();
            let Some(root) = roots.into_iter().find(|r| r.id == id) else {
                run.round_done += 1;
                continue;
            };
            if !reachable(vec![root.path.clone()])[0] {
                // offline: its entries stay as they are, no sweep
                run.round_done += 1;
                self.set_state(run, id, RootState::Offline);
                continue;
            }
            self.start_scan(run, root);
        }
    }

    fn start_scan(&self, run: &mut Run, root: db::Root) {
        let flag = Arc::new(AtomicBool::new(false));
        *lock(&self.cancel) = flag.clone();
        run.running = Some(root.id);
        run.write_failed = false;
        run.offline.remove(&root.id);
        self.set_state(run, root.id, RootState::Scanning);
        let stamp = db::now_ms();
        let tx = self.tx.clone();
        let events = self.events.clone();
        let gate = run.gate.clone();
        let hold = self.hold.clone();
        let data = self.data.clone();
        let (of, done_roots) = (run.round, run.round_done);
        let threads = self.options.threads;
        let skip_hidden = run.skip_hidden;
        let xmp = run.xmp;
        let _ = std::thread::Builder::new()
            .name("lucidra-scan".into())
            .spawn(move || {
                let tally = index::Tally::default();
                let counts = walk::Counts::default();
                let scan = index::Scan {
                    root_id: root.id,
                    root: &root.path,
                    db_dir: &data,
                    stamp,
                    threads,
                    skip_hidden,
                    xmp,
                    cancel: &flag,
                    gate: &gate,
                    hold: &hold,
                    tally: &tally,
                    counts: &counts,
                };
                let walked = AtomicBool::new(false);
                let progress = || {
                    events(Event::Progress(Progress {
                        root: root.id,
                        of,
                        done_roots,
                        found: tally.found.load(Ordering::Relaxed),
                        done: tally.done.load(Ordering::Relaxed),
                        changed: tally.changed.load(Ordering::Relaxed),
                        walked: walked.load(Ordering::Relaxed),
                        paused: hold.held(),
                    }))
                };
                let sender = Mutex::new(tx.clone());
                index::run(
                    &scan,
                    &|rows| {
                        let _ = lock(&sender).send(Msg::Rows { stamp, rows });
                    },
                    &progress,
                );
                walked.store(true, Ordering::Relaxed);
                progress();
                // (the root went away during the scan: an unplugged drive must not sweep)
                let complete = !flag.load(Ordering::Relaxed) && root.path.is_dir();
                let end = index::end(&scan);
                if complete {
                    events(Event::Unreadable {
                        root: root.id,
                        count: tally.unreadable.load(Ordering::Relaxed),
                        sample: std::mem::take(
                            &mut *tally
                                .unreadable_sample
                                .lock()
                                .unwrap_or_else(|e| e.into_inner()),
                        ),
                    });
                }
                let _ = tx.send(Msg::Done {
                    root: root.id,
                    stamp,
                    complete,
                    end,
                });
            });
    }

    fn done(
        &self,
        run: &mut Run,
        root: i64,
        stamp: i64,
        complete: bool,
        end: &identity::missing::ScanEnd,
    ) {
        if run.running == Some(root) {
            run.running = None;
        }
        run.round_done += 1;
        let _ = stamp;
        // (its rows are all in: `Done` follows the scan's last `Rows`)
        let removed = run.removed.remove(&root);
        if !complete || removed || std::mem::take(&mut run.write_failed) {
            let _ = run.writer.forget(root);
        } else {
            match run.writer.set_film_notes(root, end) {
                Ok(changed) => run.dirty |= changed,
                Err(e) => eprintln!("nyra: film notes failed: {e}"),
            }
            match run.writer.sweep(root, end) {
                Ok(identity::missing::Swept::Gone(n)) if n > 0 => run.dirty = true,
                Ok(identity::missing::Swept::Gone(_)) => {}
                // an empty mount point of a drive that is not there: nothing was swept
                Ok(identity::missing::Swept::Offline) => {
                    run.offline.insert(root);
                }
                Err(e) => {
                    eprintln!("nyra: library sweep failed: {e}");
                    // what this scan saw must not count for the next one
                    let _ = run.writer.forget(root);
                }
            }
        }
        run.dirty = true;
        self.refresh_states(run);
        self.next_scan(run);
        if run.running.is_none()
            && let Err(e) = run.writer.checkpoint()
        {
            eprintln!("nyra: library checkpoint failed: {e}");
        }
        if run.running.is_none() && run.xmp {
            self.start_xmp(run);
        }
    }

    fn start_xmp(&self, run: &mut Run) {
        if run.xmp_running {
            // (never cancelled by a scan's end: a pass that restarts from photo 0 on every Del
            // never finishes; it runs once more after this one)
            run.xmp_queued = true;
            return;
        }
        run.xmp_stamp += 1;
        let stamp = run.xmp_stamp;
        let cancel = Arc::new(AtomicBool::new(false));
        run.xmp_cancel = cancel.clone();
        run.xmp_running = true;
        run.xmp_queued = false;

        let data = self.data.clone();
        let tx = self.tx.clone();
        let events = self.events.clone();
        let gate = self.hold.clone();

        run.xmp_threads.retain(|t| !t.is_finished());
        let thread = std::thread::Builder::new()
            .name("lucidra-xmp".into())
            .spawn(move || {
                let hooks = xmp::pass::Hooks {
                    gate: &gate,
                    cancel: &cancel,
                    on_progress: &|done, total| {
                        events(Event::SidecarProgress { done, total });
                    },
                    on_batch: &|batch| tx.send(Msg::XmpBatch { stamp, batch }).is_ok(),
                    on_failed: &|root, count, details| {
                        events(Event::SidecarFailed {
                            root,
                            count,
                            details,
                        });
                    },
                };
                xmp::pass::run(data, &hooks);
                let _ = tx.send(Msg::XmpDone { stamp });
            });
        run.xmp_threads.extend(thread);
    }

    /// A batch from a pass. The rows of a sidecar it wrote are applied whatever pass sent them
    /// (they say what is on disk now); what it read (keywords, rejections) only while it is the
    /// current pass.
    fn xmp_batch(&self, run: &mut Run, stamp: u64, mut batch: xmp::pass::DbBatch) {
        if stamp != run.xmp_stamp {
            batch.keyword_updates.clear();
            batch.rejections.clear();
        }
        match run.writer.apply_xmp(&batch) {
            Ok(true) => run.dirty = true,
            Ok(false) => {}
            Err(e) => {
                eprintln!("nyra: xmp db write failed: {e}");
                self.emit(Event::WriteFailed(e.to_string()));
            }
        }
    }
}

/// SQLite said the catalog is locked by another connection (worth another try).
fn busy(e: &rusqlite::Error) -> bool {
    matches!(
        e,
        rusqlite::Error::SqliteFailure(f, _)
            if matches!(f.code, rusqlite::ErrorCode::DatabaseBusy | rusqlite::ErrorCode::DatabaseLocked)
    )
}

/// Whether each folder is there, checked on a helper thread: a folder that does not answer within
/// [`REACH_TIMEOUT`] (a stalled network mount) counts as not there. The helper may stay blocked
/// in the kernel; the caller never does.
fn reachable(paths: Vec<PathBuf>) -> Vec<bool> {
    let n = paths.len();
    if n == 0 {
        return Vec::new();
    }
    let (tx, rx) = mpsc::channel();
    let spawned = std::thread::Builder::new()
        .name("lucidra-reach".into())
        .spawn(move || {
            for (i, p) in paths.iter().enumerate() {
                // (a server is not looked for here: whether it answers shows when it is asked)
                let there = lucidra_core::remote::is_remote(p) || p.is_dir();
                if tx.send((i, there)).is_err() {
                    return;
                }
            }
        });
    let mut out = vec![false; n];
    if spawned.is_err() {
        return out;
    }
    let end = Instant::now() + REACH_TIMEOUT;
    for _ in 0..n {
        match rx.recv_timeout(end.saturating_duration_since(Instant::now())) {
            Ok((i, ok)) => out[i] = ok,
            Err(_) => break,
        }
    }
    out
}

pub use lucidra_core::paths::root_path;

/// `a` and `b` are the same folder (`fold`: case-insensitive, Windows' file systems).
fn same_path(a: &Path, b: &Path, fold: bool) -> bool {
    a.components().count() == b.components().count() && inside(a, b, fold)
}

/// `a` is `b` or inside it, component by component (`fold`: ignoring case).
fn inside(a: &Path, b: &Path, fold: bool) -> bool {
    let mut a = a.components();
    b.components().all(|cb| {
        a.next().is_some_and(|ca| match fold {
            true => {
                ca.as_os_str().to_string_lossy().to_lowercase()
                    == cb.as_os_str().to_string_lossy().to_lowercase()
            }
            false => ca == cb,
        })
    })
}

#[cfg(test)]
#[path = "lib_tests.rs"]
mod tests;
