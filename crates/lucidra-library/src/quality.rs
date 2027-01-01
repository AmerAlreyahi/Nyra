// SPDX-License-Identifier: GPL-3.0-or-later
//! What the photos here really hold (docs/specs/sorting.md, AC-SO-11): every picture is decoded
//! once and measured ([`lucidra_media::image::quality`]), one at a time, on a thread of the
//! lowest priority, and only once somebody has sorted by Quality. The answers are kept by content
//! id in a file of their own beside the catalog ([`FILE`]): an older Nyra does not know it and
//! opens the library as before, and a lost or damaged one is only measured again.
use std::collections::{HashMap, HashSet};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::Path;
use std::sync::atomic::AtomicBool;
use std::sync::mpsc::{self, Receiver, Sender, TryRecvError};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use lucidra_media::image::quality;
use rusqlite::Connection;

use crate::catalog::Catalog;
use crate::gate::Gate;
use crate::ident::Id;
use crate::{Kind, lock};

/// Beside `library.db`.
pub const FILE: &str = "quality.db";
/// The views hear of new answers this long after the first, then after twice as long each time
/// (an order that moves under the user's eyes should not move often) up to [`SELDOM`], and when
/// the last picture is measured.
const SOON: Duration = Duration::from_secs(5);
const SELDOM: Duration = Duration::from_secs(300);

/// By content id: the share of its width a picture really holds; 0: it has nothing to tell it by.
type Known = Arc<Mutex<HashMap<Id, f32>>>;
/// Pictures still to be measured (indexes into the items).
type List = (Arc<Catalog>, Vec<u32>);

/// The catalog reader's end of it.
pub(crate) struct Bench {
    known: Known,
    work: Sender<List>,
}

impl Bench {
    /// Reads what was measured before and starts the thread, which sleeps until [`Bench::list`].
    /// `tell`: there are new answers (the catalog should be loaded again).
    pub(crate) fn open(data: &Path, gate: Arc<Gate>, tell: impl Fn() + Send + 'static) -> Bench {
        let (store, known) = open(data).unzip();
        let known = Arc::new(Mutex::new(known.unwrap_or_default()));
        let (work, rx) = mpsc::channel();
        let worker = Worker {
            rx,
            store,
            known: known.clone(),
            gate,
            tell,
            failed: HashSet::new(),
            news: None,
            pause: SOON,
        };
        let _ = std::thread::Builder::new()
            .name("lucidra-quality".into())
            .spawn(move || worker.run());
        Bench { known, work }
    }

    /// Puts the answers into [`Catalog::held`].
    pub(crate) fn fill(&self, cat: &mut Catalog) {
        let known = lock(&self.known);
        cat.held = (cat.items.iter())
            .map(|it| {
                let share = known.get(&it.id).copied().unwrap_or(0.0);
                let pixels = f64::from(it.width) * f64::from(it.height);
                (pixels * f64::from(share * share)) as u32
            })
            .collect();
    }

    /// Has the pictures of `cat` without an answer measured (in place of an earlier list). The
    /// fewest bytes for a pixel first: that is where the ones worth less than they say are.
    pub(crate) fn list(&self, cat: &Arc<Catalog>) {
        let known = lock(&self.known);
        let mut todo: Vec<(f64, u32)> = (cat.items.iter().zip(0..))
            .filter(|(it, _)| it.kind == Kind::Image && it.width > 0 && it.height > 0)
            .filter(|(it, i)| !known.contains_key(&it.id) && !cat.is_remote(*i))
            .map(|(it, i)| {
                let pixels = f64::from(it.width) * f64::from(it.height);
                (it.size as f64 / pixels, i)
            })
            .collect();
        drop(known);
        todo.sort_unstable_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        let todo = todo.into_iter().map(|t| t.1).collect();
        let _ = self.work.send((cat.clone(), todo));
    }
}

struct Worker<T> {
    rx: Receiver<List>,
    store: Option<Connection>,
    known: Known,
    gate: Arc<Gate>,
    tell: T,
    /// Could not be read or decoded: not tried again before the next start.
    failed: HashSet<Id>,
    /// When the first answer came that was not told yet.
    news: Option<Instant>,
    /// How long the next answers wait before they are told.
    pause: Duration,
}

impl<T: Fn()> Worker<T> {
    fn run(mut self) {
        lucidra_core::helper::guard::lower_thread_priority();
        while let Ok(mut list) = self.rx.recv() {
            loop {
                match self.measure(&list) {
                    Ok(Some(newer)) => list = newer,
                    Ok(None) => break,
                    Err(_) => return,
                }
            }
            if self.news.take().is_some() {
                (self.tell)();
            }
        }
    }

    /// Measures `list`, unless a newer one comes (it is returned) or the library closes (`Err`).
    fn measure(&mut self, (cat, todo): &List) -> Result<Option<List>, mpsc::RecvError> {
        let never = AtomicBool::new(false);
        for &i in todo {
            self.gate.wait(&never);
            match self.rx.try_recv() {
                Ok(newer) => return Ok(Some(newer)),
                Err(TryRecvError::Disconnected) => return Err(mpsc::RecvError),
                Err(TryRecvError::Empty) => {}
            }
            let id = cat.items[i as usize].id;
            // (a picture kept in two places is measured once)
            if self.failed.contains(&id) || lock(&self.known).contains_key(&id) {
                continue;
            }
            let Some(path) = cat.path(i) else { continue };
            // (a decoder that panics costs its picture, not the thread)
            match catch_unwind(AssertUnwindSafe(|| quality::of_file(&path))) {
                Ok(Ok(share)) => self.keep(id, share.unwrap_or(0.0)),
                Ok(Err(_)) | Err(_) => {
                    self.failed.insert(id);
                }
            }
            if self.news.is_some_and(|since| since.elapsed() >= self.pause) {
                self.news = None;
                self.pause = (self.pause * 2).min(SELDOM);
                (self.tell)();
            }
        }
        Ok(None)
    }

    fn keep(&mut self, id: Id, share: f32) {
        if let Some(conn) = &self.store {
            let kept = conn
                .prepare_cached("INSERT OR REPLACE INTO quality (id, share) VALUES (?1, ?2)")
                .and_then(|mut st| st.execute((id.as_slice(), f64::from(share))));
            if let Err(e) = kept {
                // (a full disk: they hold until Nyra closes, and are measured again after)
                eprintln!("nyra: quality not kept: {e}");
                self.store = None;
            }
        }
        lock(&self.known).insert(id, share);
        self.news.get_or_insert_with(Instant::now);
    }
}

/// The file in `data` and what it holds. Remade when it is damaged; `None`: it cannot be made
/// (the answers last until Nyra closes then).
fn open(data: &Path) -> Option<(Connection, HashMap<Id, f32>)> {
    let path = data.join(FILE);
    read(&path)
        .or_else(|_| {
            for end in ["", "-wal", "-shm"] {
                let _ = std::fs::remove_file(data.join(format!("{FILE}{end}")));
            }
            read(&path)
        })
        .inspect_err(|e| eprintln!("nyra: {FILE} cannot be opened: {e}"))
        .ok()
}

fn read(path: &Path) -> rusqlite::Result<(Connection, HashMap<Id, f32>)> {
    let conn = Connection::open(path)?;
    conn.busy_timeout(crate::db::BUSY)?;
    conn.pragma_update(None, "journal_mode", "WAL")?;
    conn.pragma_update(None, "synchronous", "NORMAL")?;
    // (another measure's answers say nothing of this one's)
    let of: u32 = conn.query_row("PRAGMA user_version", [], |r| r.get(0))?;
    if of != quality::VERSION {
        conn.execute_batch("DROP TABLE IF EXISTS quality")?;
        conn.pragma_update(None, "user_version", quality::VERSION)?;
    }
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS quality (id BLOB PRIMARY KEY, share REAL NOT NULL) \
         STRICT, WITHOUT ROWID",
    )?;
    let known = conn
        .prepare("SELECT id, share FROM quality")?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<rusqlite::Result<_>>()?;
    Ok((conn, known))
}

#[cfg(test)]
#[path = "quality_tests.rs"]
mod tests;
