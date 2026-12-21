// SPDX-License-Identifier: GPL-3.0-or-later
//! Smart categories in the app (docs/specs/tagging.md AC-TAG-6, 7, 10, 11, 12): what the status row
//! says, and the controller behind it: the run (the library's driver and the helper process), the
//! model download, Pause and Stop. No view code and no I/O on the UI thread: the run and the
//! download are threads that tell the app through the library's inbox.
pub mod download;
pub mod net;

use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use iced::futures::channel::mpsc::UnboundedSender;
use lucidra_core::settings;
use lucidra_library::TagSink;
use lucidra_library::gate::Gate;
use lucidra_library::tagging::driver::{self, HelperEngine, MakeThumb, Switches, Tagger};
use lucidra_library::tagging::hold::{Holds, USER};
use lucidra_library::{Cmd, Kind};
use lucidra_tag::models;

use crate::library::Inbox;

/// What the status row shows (AC-TAG-12b). One at a time, from the same facts the Activity card
/// reads.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    /// The switch is off (dependent rows dimmed, not hidden).
    Off,
    /// On, no model on disk yet: "Needs a one-time download".
    NeedsDownload,
    Downloading {
        got: u64,
        total: u64,
    },
    DownloadFailed,
    /// Nothing is running; what was done is done (before the first run and after Stop).
    Ready,
    /// The helper is starting.
    Loading,
    Running {
        done: u64,
        total: u64,
    },
    Paused {
        done: u64,
        total: u64,
    },
    /// Saver mode holds the run (its own bit of the one gate, set by `Msg::Saver`).
    Saver {
        done: u64,
        total: u64,
    },
    Done {
        total: u64,
    },
    /// Finished, but some files could not be read.
    Unreadable {
        files: u64,
    },
    /// Stopped by three helper deaths (nothing was lost).
    Stopped {
        done: u64,
    },
}

/// What the user and the threads tell the controller.
#[derive(Debug, Clone, PartialEq)]
pub enum Msg {
    /// The Smart categories switch.
    Switch(bool),
    /// The confirm card's action: download, then switch on.
    ConfirmDownload,
    CancelConfirm,
    /// The status row's Download button.
    Download,
    CancelDownload,
    Pause,
    Resume,
    TryAgain,
    /// What to index: a folder, photos, videos.
    Folder(i64, bool),
    Photos(bool),
    Videos(bool),
    Background(bool),
    /// Saver mode's hold (its bit of the one gate) and "Resume anyway".
    Saver(bool),
    /// The People switch (docs/specs/people.md AC-PEOPLE-1): turning it on asks first.
    Faces(bool),
    /// The opt-in card's action: also the consent to download the faces pack.
    ConfirmFaces,
    CancelFacesConfirm,
    CancelFacesDownload,
    /// Settings › Face data › Delete all face data… (asks first).
    AskDeleteFaces,
    CancelDeleteFaces,
    DeleteFaces,
}

/// What a message asks of the app.
#[derive(Debug, Default)]
pub struct Out {
    pub save: bool,
    pub cmds: Vec<Cmd>,
}

/// The download's thread tells the app.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Dl {
    Progress(u64),
    Done(Result<(), download::Error>),
    /// The faces pack (both files): bytes so far over the pack, and the end.
    FacesProgress(u64),
    FacesDone(Result<(), download::Error>),
}

/// Makes an item's 320 px thumbnail when the cache has none and says where it is: the same
/// pipeline the grid uses (RAW and film frames through their own helpers), on the driver's thread.
pub fn make_thumb(cache: PathBuf) -> Arc<MakeThumb> {
    Arc::new(move |item, ticket| {
        let kind = match item.kind.as_str() {
            "video" => Kind::Video,
            _ => Kind::Image,
        };
        let id = lucidra_library::ident::parse(&item.content_id)?;
        let made = lucidra_library::thumbs::load_or_make(
            &cache,
            &id,
            &item.path,
            kind,
            ticket,
            |_| {},
            &*crate::film_frames::source(ticket),
        );
        let file = lucidra_library::thumbs::file(&cache, &id);
        (matches!(made, lucidra_library::thumbs::Made::Picture(_)) && file.is_file())
            .then_some(file)
    })
}

/// The largest rendition already cached (1280, then 640) for aligning faces from: it only looks
/// at what is there, it never makes one and never opens an original.
pub fn hi_tier(cache: PathBuf) -> Arc<driver::HiTier> {
    Arc::new(move |item| {
        let id = lucidra_library::ident::parse(&item.content_id)?;
        [1280u32, 640].into_iter().find_map(|side| {
            let f = lucidra_library::thumbs::file_at(&cache, &id, side);
            f.is_file().then_some((f, side))
        })
    })
}

/// What the controller needs from the running library.
struct Env {
    data: PathBuf,
    cache: PathBuf,
    models: PathBuf,
    to_app: UnboundedSender<Inbox>,
    sink: TagSink,
}

pub struct Smart {
    pub status: Status,
    pub cfg: settings::Smart,
    /// Library folders the user unticked.
    pub roots_off: HashSet<i64>,
    /// The confirm card for the first download is open.
    pub confirm: bool,
    /// The opt-in card for face grouping is open (AC-PEOPLE-1b).
    pub faces_confirm: bool,
    /// The "Delete all face data?" card is open (AC-PEOPLE-10).
    pub delete_confirm: bool,
    /// Faces and people stored now (Settings › Face data).
    pub face_counts: lucidra_library::people::FaceCounts,
    /// The faces pack is downloading: bytes so far, and whether the last try failed.
    pub faces_dl: Option<u64>,
    pub faces_failed: bool,
    env: Option<Env>,
    tagger: Option<Arc<Tagger>>,
    holds: Arc<Holds>,
    switches: Arc<Switches>,
    dl_cancel: Arc<AtomicBool>,
    /// The last progress told, for Pause to keep it on the row.
    last: (u64, u64),
    /// A run is going (between `Starting` and its end).
    active: bool,
    /// The one door to the network (a counting stand-in in the tests).
    net: Arc<dyn net::Net>,
    /// When the first progress of this run came, and how much was done by then (the pace).
    pace: Option<(std::time::Instant, u64)>,
    /// Minutes left at the run's pace (`None` until there is a pace to say it by).
    pub eta_min: Option<u64>,
}

impl std::fmt::Debug for Smart {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Smart")
            .field("status", &self.status)
            .field("confirm", &self.confirm)
            .finish()
    }
}

impl Default for Smart {
    fn default() -> Smart {
        Smart {
            status: Status::Off,
            cfg: settings::Smart::default(),
            roots_off: HashSet::new(),
            confirm: false,
            faces_confirm: false,
            delete_confirm: false,
            face_counts: Default::default(),
            faces_dl: None,
            faces_failed: false,
            env: None,
            tagger: None,
            holds: Arc::new(Holds::new(Arc::new(Gate::new(0)))),
            switches: Arc::new(Switches {
                categories: AtomicBool::new(false),
                faces: AtomicBool::new(false),
                photos: AtomicBool::new(true),
                videos: AtomicBool::new(true),
            }),
            dl_cancel: Arc::new(AtomicBool::new(false)),
            last: (0, 0),
            active: false,
            net: Arc::new(net::Http::new()),
            pace: None,
            eta_min: None,
        }
    }
}

impl Smart {
    /// Tests: the network's stand-in.
    pub fn set_net(&mut self, net: Arc<dyn net::Net>) {
        self.net = net;
    }

    /// Shows `status` (the goldens and the view tests; the controller sets it in the app).
    pub fn show(&mut self, status: Status, confirm: bool, eta_min: Option<u64>) {
        self.status = status;
        self.confirm = confirm;
        self.eta_min = eta_min;
    }

    /// Shows the People rows in a state (the goldens and the view tests).
    pub fn show_faces(
        &mut self,
        opt_in: bool,
        delete: bool,
        dl: Option<u64>,
        faces: usize,
        people: usize,
    ) {
        self.faces_confirm = opt_in;
        self.delete_confirm = delete;
        self.faces_dl = dl;
        self.face_counts = lucidra_library::people::FaceCounts { faces, people };
    }

    /// Called once when the library starts: where things live, and what the settings say.
    pub fn start(
        &mut self,
        data: PathBuf,
        cache: Option<PathBuf>,
        to_app: UnboundedSender<Inbox>,
        sink: TagSink,
        cfg: &settings::Smart,
    ) {
        let models = data.join("models");
        let cache = cache.unwrap_or_else(|| data.join("cache"));
        lucidra_tag::client::configure(cache.clone(), models.clone());
        self.env = Some(Env {
            data,
            cache,
            models,
            to_app,
            sink,
        });
        self.apply(cfg);
        self.status = self.idle_status();
    }

    /// The settings changed from outside (a reset): take them.
    pub fn apply(&mut self, cfg: &settings::Smart) {
        self.cfg = cfg.clone();
        // (a job whose pack is not on disk is not asked of the helper)
        self.switches
            .categories
            .store(cfg.categories && self.have_model(), Ordering::Relaxed);
        self.switches
            .faces
            .store(cfg.faces && self.have_faces(), Ordering::Relaxed);
        self.switches.photos.store(cfg.photos, Ordering::Relaxed);
        self.switches.videos.store(cfg.videos, Ordering::Relaxed);
    }

    /// Whether the categories pack is on disk.
    pub fn have_model(&self) -> bool {
        self.env
            .as_ref()
            .is_some_and(|e| models::categories_present(&e.models))
    }

    /// Whether the faces pack is on disk.
    pub fn have_faces(&self) -> bool {
        self.env
            .as_ref()
            .is_some_and(|e| models::faces_present(&e.models))
    }

    /// Whether a run is going (also while paused): the window's close asks.
    pub fn working(&self) -> bool {
        self.active
    }

    /// Whether the work should keep the process alive when the window closes (AC-TAG-11).
    pub fn keeps_alive(&self) -> bool {
        self.cfg.background && self.active
    }

    fn idle_status(&self) -> Status {
        match (self.cfg.categories, self.have_model()) {
            (false, _) => Status::Off,
            (true, false) => Status::NeedsDownload,
            (true, true) => Status::Ready,
        }
    }

    /// A scan finished (`Event::Idle`): the pending items are tagged now (AC-TAG-6a).
    pub fn on_scan_idle(&mut self) {
        if (self.cfg.categories && self.have_model()) || (self.cfg.faces && self.have_faces()) {
            self.run();
        }
    }

    /// Starts a run unless one is going.
    fn run(&mut self) {
        let Some(env) = &self.env else { return };
        let cats = self.cfg.categories && models::categories_present(&env.models);
        let faces = self.cfg.faces && models::faces_present(&env.models);
        if !cats && !faces {
            return;
        }
        // (an install without `nyra-tag` beside the app cannot tag: said once, not retried)
        if !lucidra_tag::client::helper_present() {
            self.status = Status::Stopped { done: 0 };
            return;
        }
        let tagger = self
            .tagger
            .get_or_insert_with(|| {
                let (to, cache) = (env.to_app.clone(), env.cache.clone());
                let (make, hi) = (make_thumb(cache.clone()), hi_tier(cache));
                Arc::new(
                    Tagger::new(
                        env.data.clone(),
                        models::CATEGORIES_ID,
                        models::FACES_ID,
                        Arc::new(HelperEngine),
                        make,
                        Arc::new(env.sink.clone()),
                        self.holds.clone(),
                        self.switches.clone(),
                        move |e| {
                            let _ = to.unbounded_send(Inbox::Tag(e));
                        },
                    )
                    .with_hi_tier(hi),
                )
            })
            .clone();
        if tagger.start() {
            self.pace = None;
            self.eta_min = None;
            self.active = true;
            self.status = Status::Loading;
        }
    }

    fn stop(&mut self) {
        if let Some(t) = &self.tagger {
            t.stop();
        }
        self.dl_cancel.store(true, Ordering::Relaxed);
        self.holds.set(USER, false);
        self.active = false;
    }

    /// The driver's events (progress, the end).
    pub fn on_tag(&mut self, e: driver::Event) {
        use driver::Event as E;
        let paused = self.holds.has(USER);
        match e {
            E::Starting => self.status = Status::Loading,
            E::Progress { done, total, .. } => {
                self.last = (done, total);
                let (t0, d0) = *self.pace.get_or_insert((std::time::Instant::now(), done));
                let secs = t0.elapsed().as_secs_f64();
                self.eta_min = (done > d0 && secs > 2.0).then(|| {
                    let per = secs / (done - d0) as f64;
                    ((total.saturating_sub(done)) as f64 * per / 60.0).ceil() as u64
                });
                self.status = match (paused, self.holds.has(lucidra_library::gate::SAVER)) {
                    (_, true) => Status::Saver { done, total },
                    (true, _) => Status::Paused { done, total },
                    _ => Status::Running { done, total },
                };
            }
            E::Finished {
                total, unreadable, ..
            } => {
                self.active = false;
                self.status = match unreadable {
                    0 => Status::Done { total },
                    n => Status::Unreadable { files: n },
                };
            }
            E::Stopped { .. } => {
                self.active = false;
                self.status = self.idle_status();
            }
            E::Failed { done, .. } => {
                self.active = false;
                self.status = Status::Stopped { done };
            }
            E::FacesModelBad(_) => {
                // (the faces pack is deleted; face grouping asks to download again)
                self.active = false;
                if let Some(env) = &self.env {
                    for m in models::FACES {
                        let _ = std::fs::remove_file(models::path(&env.models, m));
                    }
                }
                self.status = self.idle_status();
            }
            E::ModelBad(_) => {
                // (AC-TAG-7d: the file is deleted, the status asks to download again, once)
                self.active = false;
                if let Some(env) = &self.env {
                    let _ = std::fs::remove_file(models::path(&env.models, &models::CATEGORIES));
                }
                self.status = Status::NeedsDownload;
            }
        }
    }

    fn download(&mut self) {
        let Some(env) = &self.env else { return };
        self.dl_cancel = Arc::new(AtomicBool::new(false));
        let net = self.net.clone();
        let (cancel, holds, to, dir) = (
            self.dl_cancel.clone(),
            self.holds.clone(),
            env.to_app.clone(),
            env.models.clone(),
        );
        let total = models::CATEGORIES.bytes;
        self.status = Status::Downloading { got: 0, total };
        let _ = std::thread::Builder::new()
            .name("lucidra-model-dl".into())
            .spawn(move || {
                let last = std::cell::Cell::new(std::time::Instant::now());
                let tell = to.clone();
                let job = download::Job {
                    net: &*net,
                    url: &models::url(&models::CATEGORIES),
                    model: &models::CATEGORIES,
                    dir: &dir,
                    cancel: &cancel,
                    wait: &|| {
                        holds.gate().wait(&cancel);
                    },
                    progress: &|got| {
                        // (≤ 10 updates a second)
                        if last.get().elapsed() >= std::time::Duration::from_millis(100) {
                            last.set(std::time::Instant::now());
                            let _ = tell.unbounded_send(Inbox::Download(Dl::Progress(got)));
                        }
                    },
                };
                let done = download::fetch(&job).map(|_| ());
                let _ = to.unbounded_send(Inbox::Download(Dl::Done(done)));
            });
    }

    /// Downloads the faces pack, one file after the other, as one progress (the consent was the
    /// opt-in card's action, AC-PEOPLE-1b).
    fn download_faces(&mut self) {
        let Some(env) = &self.env else { return };
        self.dl_cancel = Arc::new(AtomicBool::new(false));
        self.faces_failed = false;
        self.faces_dl = Some(0);
        let net = self.net.clone();
        let (cancel, holds, to, dir) = (
            self.dl_cancel.clone(),
            self.holds.clone(),
            env.to_app.clone(),
            env.models.clone(),
        );
        let _ = std::thread::Builder::new()
            .name("lucidra-faces-dl".into())
            .spawn(move || {
                let last = std::cell::Cell::new(std::time::Instant::now());
                let mut before = 0u64;
                let mut result = Ok(());
                for m in models::FACES {
                    let tell = to.clone();
                    let job = download::Job {
                        net: &*net,
                        url: &models::url(m),
                        model: m,
                        dir: &dir,
                        cancel: &cancel,
                        wait: &|| {
                            holds.gate().wait(&cancel);
                        },
                        progress: &|got| {
                            if last.get().elapsed() >= std::time::Duration::from_millis(100) {
                                last.set(std::time::Instant::now());
                                let _ = tell.unbounded_send(Inbox::Download(Dl::FacesProgress(
                                    before + got,
                                )));
                            }
                        },
                    };
                    if let Err(e) = download::fetch(&job) {
                        result = Err(e);
                        break;
                    }
                    before += m.bytes;
                }
                let _ = to.unbounded_send(Inbox::Download(Dl::FacesDone(result)));
            });
    }

    /// The download thread's word.
    pub fn on_download(&mut self, d: Dl) {
        match d {
            Dl::FacesProgress(got) => {
                if self.faces_dl.is_some() {
                    self.faces_dl = Some(got);
                }
            }
            Dl::FacesDone(r) => {
                self.faces_dl = None;
                self.faces_failed = matches!(r, Err(ref e) if *e != download::Error::Cancelled);
                if r.is_ok() {
                    let cfg = self.cfg.clone();
                    self.apply(&cfg);
                    self.run();
                }
            }
            Dl::Progress(got) => {
                if matches!(self.status, Status::Downloading { .. }) {
                    self.status = Status::Downloading {
                        got,
                        total: models::CATEGORIES.bytes,
                    };
                }
            }
            Dl::Done(Ok(())) => {
                self.status = self.idle_status();
                self.run();
            }
            Dl::Done(Err(download::Error::Cancelled)) => self.status = self.idle_status(),
            Dl::Done(Err(_)) => self.status = Status::DownloadFailed,
        }
    }

    /// A user action. `cfg` is what the app saves (it is updated here).
    pub fn update(&mut self, msg: Msg, cfg: &mut settings::Smart) -> Out {
        let mut out = Out::default();
        match msg {
            Msg::Switch(true) if !self.have_model() => self.confirm = true,
            Msg::Switch(true) => {
                cfg.categories = true;
                out.save = true;
                self.apply(cfg);
                self.status = self.idle_status();
                self.run();
            }
            Msg::Switch(false) => {
                cfg.categories = false;
                out.save = true;
                self.apply(cfg);
                self.confirm = false;
                // (turning it off stops the run at once; tags stay and stay searchable)
                self.stop();
                self.status = Status::Off;
            }
            Msg::ConfirmDownload => {
                self.confirm = false;
                cfg.categories = true;
                out.save = true;
                self.apply(cfg);
                self.download();
            }
            Msg::CancelConfirm => self.confirm = false,
            Msg::Download => self.download(),
            Msg::CancelDownload => {
                self.dl_cancel.store(true, Ordering::Relaxed);
                // (a first download that is cancelled leaves the switch off again)
                if !self.have_model() && cfg.categories {
                    cfg.categories = false;
                    out.save = true;
                    self.apply(cfg);
                    self.status = Status::Off;
                }
            }
            Msg::Pause => {
                self.holds.set(USER, true);
                if let Status::Running { done, total } = self.status {
                    self.status = Status::Paused { done, total };
                }
            }
            Msg::Resume => {
                self.holds.set(USER, false);
                self.holds.set(lucidra_library::gate::SAVER, false);
                if let Status::Paused { done, total } | Status::Saver { done, total } = self.status
                {
                    self.status = Status::Running { done, total };
                }
            }
            Msg::Saver(on) => {
                self.holds.set(lucidra_library::gate::SAVER, on);
                if let (true, Status::Running { done, total }) = (on, self.status) {
                    self.status = Status::Saver { done, total };
                }
            }
            Msg::TryAgain => {
                if self.status == Status::DownloadFailed {
                    self.download();
                } else {
                    self.stop();
                    self.run();
                }
            }
            Msg::Faces(true) => self.faces_confirm = true,
            Msg::Faces(false) => {
                cfg.faces = false;
                out.save = true;
                self.faces_confirm = false;
                self.apply(cfg);
                self.poke(false);
            }
            Msg::ConfirmFaces => {
                self.faces_confirm = false;
                cfg.faces = true;
                out.save = true;
                self.apply(cfg);
                if self.have_faces() {
                    self.poke(true);
                } else {
                    self.download_faces();
                }
            }
            Msg::CancelFacesConfirm => self.faces_confirm = false,
            Msg::CancelFacesDownload => {
                self.dl_cancel.store(true, Ordering::Relaxed);
                // (a first download that is cancelled leaves the switch off again)
                cfg.faces = false;
                out.save = true;
                self.apply(cfg);
            }
            Msg::AskDeleteFaces => self.delete_confirm = true,
            Msg::CancelDeleteFaces => self.delete_confirm = false,
            Msg::DeleteFaces => {
                self.delete_confirm = false;
                cfg.faces = false;
                out.save = true;
                self.apply(cfg);
                // ponytail: the face result in hand when this runs may still land after the
                // delete (it is one item); the helper is closed first so none follows it.
                let was = self.active;
                self.stop();
                out.cmds.push(Cmd::DeleteFaceData);
                if was && cfg.categories {
                    self.run();
                }
            }
            Msg::Folder(id, on) => {
                if on {
                    self.roots_off.remove(&id);
                } else {
                    self.roots_off.insert(id);
                }
                out.cmds.push(Cmd::SmartRoot(id, on));
                self.poke(on);
            }
            Msg::Photos(on) => {
                cfg.photos = on;
                out.save = true;
                self.apply(cfg);
                self.poke(on);
            }
            Msg::Videos(on) => {
                cfg.videos = on;
                out.save = true;
                self.apply(cfg);
                self.poke(on);
            }
            Msg::Background(on) => {
                cfg.background = on;
                out.save = true;
                self.apply(cfg);
            }
        }
        out
    }

    /// What to index changed: the run counts again at its next item; a ticked-again folder or
    /// kind starts a run when none goes (AC-TAG-12d).
    fn poke(&mut self, grew: bool) {
        if let Some(t) = &self.tagger {
            t.poke();
        }
        if grew && !self.active {
            self.run();
        }
    }

    /// Folders the user unticked, as the library stores them.
    pub fn set_roots_off(&mut self, off: Vec<i64>) {
        self.roots_off = off.into_iter().collect();
    }
}

#[cfg(test)]
#[path = "tests.rs"]
mod tests;

impl Drop for Smart {
    fn drop(&mut self) {
        self.stop();
    }
}
