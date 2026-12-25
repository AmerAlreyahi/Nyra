// SPDX-License-Identifier: GPL-3.0-or-later
//! The tagging run (ADR 0022 §6, AC-TAG-5/6/10). One thread per run: it waits at the gate, takes
//! the next pending item, makes its 320 px thumbnail if the cache lacks it, asks the helper for
//! its categories and writes the answer through the library's writer. Nothing polls: the thread
//! sleeps in the gate, in the helper's reply or in the writer's acknowledgement.
//!
//! * Pause is a gate bit; the item in hand finishes. Stop kills the helper and drops the queue;
//!   what is written stays.
//! * The helper dying is the item's problem once (it is tried again), the run's problem when it
//!   happens on three different items.
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use lucidra_media::image::Ticket;
use lucidra_tag::client::Failed;
use lucidra_tag::wire::{self, Code, Reply};

use super::hold::Holds;
use super::pending::{self, Item, Jobs, Kinds};
use super::store::{FaceOutcome, FaceWrite, Outcome, Write};
use crate::db;
use crate::people::{DIM, NewFace};

/// Progress and the end of a run, for the app (it feeds the Activity model and the status row).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    /// The run began: the helper is starting.
    Starting,
    Progress {
        done: u64,
        total: u64,
        stage: Stage,
    },
    /// The queue is empty.
    Finished {
        done: u64,
        total: u64,
        unreadable: u64,
    },
    /// Stop (or the switch turned off, or the app closing): what was done is kept.
    Stopped {
        done: u64,
        total: u64,
    },
    /// The helper closed unexpectedly three times (AC-TAG-5d).
    Failed {
        done: u64,
        total: u64,
    },
    /// The model file is damaged or missing: the app deletes it and asks to download again.
    ModelBad(String),
    /// The same for the faces pack.
    FacesModelBad(String),
}

/// What the run is doing (the Activity card's stages, ADR 0027).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stage {
    Thumbnails,
    Categories,
    Faces,
}

/// The helper, as the driver sees it (the real one is [`HelperEngine`]).
pub trait Engine: Send + Sync {
    fn tag(
        &self,
        thumb: &Path,
        old_phash: Option<u64>,
        want: u8,
        hi: Option<(&Path, u32)>,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<Reply, Failed>;
    /// Ends the helper (stdin closed, killed if it does not go): none is left.
    fn close(&self);
}

/// The helper process through `lucidra_tag::client`.
pub struct HelperEngine;

impl Engine for HelperEngine {
    fn tag(
        &self,
        thumb: &Path,
        old_phash: Option<u64>,
        want: u8,
        hi: Option<(&Path, u32)>,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<Reply, Failed> {
        lucidra_tag::client::tag(thumb, old_phash, want, hi, cancelled)
    }

    fn close(&self) {
        lucidra_tag::client::shutdown();
    }
}

/// Where a result is written (the library's writer thread; a fake in tests). `false`: not written.
pub trait Sink: Send + Sync {
    fn write(&self, w: Write) -> bool;
    /// Writes one faces result (one transaction).
    fn write_faces(&self, _w: FaceWrite) -> bool {
        false
    }
    /// Groups the faces that have no person yet; `true` once applied.
    fn cluster(&self) -> bool {
        false
    }
}

/// Makes the 320 px thumbnail of an item when the cache has none, and says where it is (`None`:
/// there is none to give, the item cannot be read).
pub type MakeThumb = dyn Fn(&Item, &Ticket) -> Option<PathBuf> + Send + Sync;

/// The largest rendition of an item already in the cache (path and long side), for aligning
/// faces from. Never makes one and never opens an original.
pub type HiTier = dyn Fn(&Item) -> Option<(PathBuf, u32)> + Send + Sync;

/// What the user switched (Settings › Library › Smart categories).
pub struct Switches {
    pub categories: AtomicBool,
    /// Face grouping (off until the user turns it on, AC-PEOPLE-1).
    pub faces: AtomicBool,
    pub photos: AtomicBool,
    pub videos: AtomicBool,
}

/// New faces between two grouping passes (AC-PEOPLE-3).
const CLUSTER_EVERY: usize = 256;

impl Switches {
    /// The jobs switched on, with the model ids their results carry.
    pub fn jobs<'a>(&self, cats: &'a str, faces: &'a str) -> Jobs<'a> {
        Jobs {
            cats: self.categories.load(Ordering::Relaxed).then_some(cats),
            faces: self.faces.load(Ordering::Relaxed).then_some(faces),
        }
    }

    pub fn kinds(&self) -> Kinds {
        Kinds {
            photos: self.photos.load(Ordering::Relaxed),
            videos: self.videos.load(Ordering::Relaxed),
        }
    }
}

/// How often progress is told at most (ACT: ≤ 10 updates a second).
const TELL_EVERY: Duration = Duration::from_millis(100);
/// Three helper deaths on different items end the run.
const MAX_DEATHS: usize = 3;

pub struct Tagger {
    data: PathBuf,
    model_id: &'static str,
    faces_id: &'static str,
    engine: Arc<dyn Engine>,
    make_thumb: Arc<MakeThumb>,
    hi_tier: Option<Arc<HiTier>>,
    sink: Arc<dyn Sink>,
    holds: Arc<Holds>,
    switches: Arc<Switches>,
    events: Arc<dyn Fn(Event) + Send + Sync>,
    run: Mutex<Option<Active>>,
    /// Bumped when what to index changes: the run counts again and looks at the next item anew.
    epoch: Arc<AtomicU64>,
}

struct Active {
    stop: Arc<AtomicBool>,
    done: Arc<AtomicBool>,
}

impl Tagger {
    #[allow(clippy::too_many_arguments)] // (the seams of one run: all of them are the caller's)
    pub fn new(
        data: PathBuf,
        model_id: &'static str,
        faces_id: &'static str,
        engine: Arc<dyn Engine>,
        make_thumb: Arc<MakeThumb>,
        sink: Arc<dyn Sink>,
        holds: Arc<Holds>,
        switches: Arc<Switches>,
        events: impl Fn(Event) + Send + Sync + 'static,
    ) -> Tagger {
        Tagger {
            data,
            model_id,
            faces_id,
            engine,
            make_thumb,
            hi_tier: None,
            sink,
            holds,
            switches,
            events: Arc::new(events),
            run: Mutex::new(None),
            epoch: Arc::new(AtomicU64::new(0)),
        }
    }

    /// Faces are aligned and embedded from the largest cached rendition `f` finds.
    pub fn with_hi_tier(mut self, f: Arc<HiTier>) -> Tagger {
        self.hi_tier = Some(f);
        self
    }

    /// Whether a run is going (also while it is paused).
    pub fn running(&self) -> bool {
        let mut run = self.run.lock().unwrap_or_else(|e| e.into_inner());
        if run.as_ref().is_some_and(|a| a.done.load(Ordering::Acquire)) {
            *run = None;
        }
        run.is_some()
    }

    /// What to index changed: the run takes it into account at its next item.
    pub fn poke(&self) {
        self.epoch.fetch_add(1, Ordering::Relaxed);
    }

    /// Starts a run unless one is going. `false`: one was.
    pub fn start(&self) -> bool {
        if self.running() {
            return false;
        }
        let stop = Arc::new(AtomicBool::new(false));
        let done = Arc::new(AtomicBool::new(false));
        let job = Job {
            data: self.data.clone(),
            model_id: self.model_id,
            faces_id: self.faces_id,
            engine: self.engine.clone(),
            make_thumb: self.make_thumb.clone(),
            hi_tier: self.hi_tier.clone(),
            sink: self.sink.clone(),
            holds: self.holds.clone(),
            switches: self.switches.clone(),
            events: self.events.clone(),
            epoch: self.epoch.clone(),
            stop: stop.clone(),
        };
        let finished = done.clone();
        let spawned = std::thread::Builder::new()
            .name("lucidra-tag-driver".into())
            .spawn(move || {
                job.run();
                finished.store(true, Ordering::Release);
            });
        if spawned.is_err() {
            return false;
        }
        *self.run.lock().unwrap_or_else(|e| e.into_inner()) = Some(Active { stop, done });
        true
    }

    /// Stops the run: the helper is closed at once, the queue dropped, what was written stays.
    pub fn stop(&self) {
        let active = self.run.lock().unwrap_or_else(|e| e.into_inner()).take();
        if let Some(a) = active {
            a.stop.store(true, Ordering::Relaxed);
            self.holds.gate().wake();
            self.engine.close();
        }
    }
}

impl Drop for Tagger {
    fn drop(&mut self) {
        self.stop();
    }
}

struct Job {
    data: PathBuf,
    model_id: &'static str,
    faces_id: &'static str,
    engine: Arc<dyn Engine>,
    make_thumb: Arc<MakeThumb>,
    hi_tier: Option<Arc<HiTier>>,
    sink: Arc<dyn Sink>,
    holds: Arc<Holds>,
    switches: Arc<Switches>,
    events: Arc<dyn Fn(Event) + Send + Sync>,
    epoch: Arc<AtomicU64>,
    stop: Arc<AtomicBool>,
}

impl Job {
    fn stopped(&self) -> bool {
        self.stop.load(Ordering::Relaxed)
    }

    fn tell(&self, e: Event) {
        (self.events)(e);
    }

    fn run(&self) {
        let Ok(conn) = db::open_reader(&self.data) else {
            self.tell(Event::Stopped { done: 0, total: 0 });
            return;
        };
        self.tell(Event::Starting);
        let ticket = Ticket::new();
        let (mut cursor, mut deaths, mut unreadable) = (0i64, Vec::<i64>::new(), 0u64);
        let mut seen_epoch = u64::MAX;
        let (mut done, mut total) = (0u64, 0u64);
        let mut new_faces = 0usize;
        let mut last_tell = Instant::now() - TELL_EVERY;
        let outcome = loop {
            // the hold: Pause or Saver mode stop here, the item in hand was finished
            self.holds.gate().wait(&self.stop);
            let jobs = self.switches.jobs(self.model_id, self.faces_id);
            if self.stopped() || (jobs.cats.is_none() && jobs.faces.is_none()) {
                break Event::Stopped { done, total };
            }
            let kinds = self.switches.kinds();
            let epoch = self.epoch.load(Ordering::Relaxed);
            if epoch != seen_epoch {
                seen_epoch = epoch;
                (done, total) = pending::counts(&conn, jobs, kinds).unwrap_or((done, total));
                // (a job switched on mid-run looks at the items from the start again)
                cursor = 0;
            }
            let item = match pending::next(&conn, jobs, kinds, cursor) {
                Ok(Some(i)) => i,
                Ok(None) => {
                    break Event::Finished {
                        done,
                        total,
                        unreadable,
                    };
                }
                Err(_) => break Event::Stopped { done, total },
            };
            cursor = item.rowid;
            let thumb_made = (self.make_thumb)(&item, &ticket);
            let Some(thumb) = thumb_made else {
                // (no picture to read: done, with no tags, until its bytes change)
                unreadable += self.finish_unreadable(&item) as u64;
                done += 1;
                continue;
            };
            let want = (u8::from(item.need_cats) * wire::WANT_CATEGORIES)
                | (u8::from(item.need_faces) * wire::WANT_FACES);
            let mut reply = self.ask(&thumb, &item, want, &mut deaths);
            // the helper died on this item once: it is tried again, then it is unreadable
            if matches!(reply, Asked::Died) && !self.stopped() {
                reply = self.ask(&thumb, &item, want, &mut deaths);
            }
            match reply {
                Asked::Got(Reply::Tagged { phash, tags, faces }) => {
                    if item.need_cats {
                        let tags = tags.into_iter().map(|t| (t.id, t.score)).collect();
                        self.finish(&item, Outcome::Tagged { phash, tags });
                    }
                    if item.need_faces {
                        new_faces += faces.len();
                        self.finish_faces(
                            &item,
                            FaceOutcome::Found(faces.iter().map(face).collect()),
                        );
                    }
                }
                Asked::Got(Reply::Unchanged { .. }) => {
                    if item.need_cats {
                        self.finish(&item, Outcome::Unchanged);
                    }
                    if item.need_faces {
                        self.finish_faces(&item, FaceOutcome::Unchanged);
                    }
                }
                Asked::Got(Reply::Err {
                    code: Code::Model,
                    message,
                }) => {
                    break match message.starts_with("faces: ") {
                        true => Event::FacesModelBad(message),
                        false => Event::ModelBad(message),
                    };
                }
                Asked::Got(_) | Asked::Died => {
                    unreadable += self.finish_unreadable(&item) as u64;
                }
                Asked::Stop => break Event::Stopped { done, total },
                Asked::Unavailable => break Event::Failed { done, total },
            }
            done += 1;
            if new_faces >= CLUSTER_EVERY {
                new_faces = 0;
                self.sink.cluster();
            }
            if deaths.len() >= MAX_DEATHS {
                break Event::Failed { done, total };
            }
            if last_tell.elapsed() >= TELL_EVERY {
                last_tell = Instant::now();
                self.tell(Event::Progress {
                    done,
                    total,
                    stage: if item.need_faces && !item.need_cats {
                        Stage::Faces
                    } else {
                        Stage::Categories
                    },
                });
            }
        };
        // (the end of the queue, Stop and a failure all close the helper: none lingers, AC-TAG-5e)
        self.engine.close();
        ticket.cancel();
        // (the faces found since the last pass are grouped now, whatever ended the run)
        if new_faces > 0 {
            self.sink.cluster();
        }
        self.tell(outcome);
    }

    /// Writes `outcome` for `item`; `true` when the item counts as unreadable.
    fn finish(&self, item: &Item, outcome: Outcome) -> bool {
        let unreadable = outcome == Outcome::Unreadable;
        self.sink.write(Write {
            item: item.item.clone(),
            content_id: item.content_id.clone(),
            model: self.model_id.to_string(),
            outcome,
        });
        unreadable
    }

    fn finish_faces(&self, item: &Item, outcome: FaceOutcome) {
        self.sink.write_faces(FaceWrite {
            item: item.item.clone(),
            content_id: item.content_id.clone(),
            model: self.faces_id.to_string(),
            outcome,
        });
    }

    /// Every job the item needed is done, with nothing: `true` (it counts as unreadable).
    fn finish_unreadable(&self, item: &Item) -> bool {
        if item.need_cats {
            self.finish(item, Outcome::Unreadable);
        }
        if item.need_faces {
            self.finish_faces(item, FaceOutcome::Unreadable);
        }
        true
    }

    fn ask(&self, thumb: &Path, item: &Item, want: u8, deaths: &mut Vec<i64>) -> Asked {
        let cancelled = || self.stopped();
        let hi = item
            .need_faces
            .then(|| self.hi_tier.as_ref().and_then(|f| f(item)))
            .flatten();
        let hi = hi.as_ref().map(|(p, side)| (p.as_path(), *side));
        match self.engine.tag(thumb, item.old_phash, want, hi, &cancelled) {
            Ok(r) => Asked::Got(r),
            Err(Failed::Cancelled | Failed::Stopped) => Asked::Stop,
            // (the helper cannot start at all - missing, quarantined, swapped by an update: that
            // says nothing about the photo, which stays pending)
            Err(Failed::Unavailable(_)) => Asked::Unavailable,
            Err(Failed::Died) => {
                if !deaths.contains(&item.rowid) {
                    deaths.push(item.rowid);
                }
                Asked::Died
            }
        }
    }
}

/// A helper's face as the library stores it.
fn face(f: &wire::Face) -> NewFace {
    let mut embedding = [0.0f32; DIM];
    for (d, s) in embedding.iter_mut().zip(&f.embedding) {
        *d = *s;
    }
    NewFace {
        x: f.x,
        y: f.y,
        w: f.w,
        h: f.h,
        px: f.px as i32,
        score: f.score,
        embedding,
    }
}

enum Asked {
    Got(Reply),
    Died,
    Unavailable,
    Stop,
}
