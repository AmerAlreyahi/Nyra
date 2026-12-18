// SPDX-License-Identifier: GPL-3.0-or-later
//! The search thread (AC-SR-5): answers the app's requests off the UI thread. A request waits
//! [`DEBOUNCE`] for a newer one (typing), the first [`PAGE`] of results goes out as soon as it is
//! found, and the rest follows unless a newer request is waiting (a stale search is dropped, and
//! the app drops any answer whose generation is not the latest). The thread sleeps on its
//! channel when idle: no timer, no polling.
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Weak};
use std::time::{Duration, Instant};

use rusqlite::Connection;

use crate::catalog::Catalog;
use crate::categories;
use crate::db;
use crate::ident::Id;

/// How long a request waits for a newer one.
pub const DEBOUNCE: Duration = Duration::from_millis(120);
/// The results sent first.
pub const PAGE: usize = 300;

/// Messages handled by the search worker thread.
pub enum Msg {
    Search(Request),
    Category(CategoryRequest),
}

/// A search to run on `catalog`'s items (the app's current catalog: the answer is item indexes).
pub struct Request {
    pub generation: u64,
    pub text: String,
    pub catalog: Arc<Catalog>,
}

/// A category page load to run on `catalog`'s items.
pub struct CategoryRequest {
    pub generation: u64,
    pub id: &'static str,
    pub catalog: Arc<Catalog>,
}

/// Outputs emitted by the search worker thread.
pub enum Out {
    Found(Found),
    Category {
        generation: u64,
        id: &'static str,
        items: Vec<u32>,
        complete: bool,
        failed: bool,
    },
}

/// An answer: the matching items of the request's catalog, newest first (the Timeline's order).
#[derive(Debug, Clone, PartialEq)]
pub struct Found {
    pub generation: u64,
    pub items: Vec<u32>,
    /// Every match is here (else the rest follows in a second answer of the same generation).
    pub complete: bool,
    /// How long this answer took (ms), debounce excluded.
    pub millis: u32,
    /// The question could not be answered (the database could not be read, the query failed, or
    /// the index is not built yet): `items` is empty and this is not "nothing found".
    pub failed: bool,
}

/// Item indexes by asset id for one catalog (built once per catalog, on the searching thread).
#[derive(Default)]
pub struct Index(Option<Mapped>);

struct Mapped {
    of: Weak<Catalog>,
    by_id: HashMap<Id, u32>,
}

impl Index {
    fn get(&mut self, cat: &Arc<Catalog>) -> &HashMap<Id, u32> {
        let slot = &mut self.0;
        let fresh = slot
            .as_ref()
            .is_some_and(|i| std::ptr::eq(i.of.as_ptr(), Arc::as_ptr(cat)));
        if !fresh {
            let mut by_id = HashMap::with_capacity(cat.items.len());
            for (i, it) in cat.items.iter().enumerate() {
                // (a file kept in two places is one asset: its first item)
                by_id.entry(it.id).or_insert(i as u32);
            }
            *slot = Some(Mapped {
                of: Arc::downgrade(cat),
                by_id,
            });
        }
        &slot.as_ref().expect("just made").by_id
    }
}

/// The items of `ids` in the catalog, in the Timeline's order (newest first, then by name).
fn order(cat: &Catalog, by_id: &HashMap<Id, u32>, ids: &[Id]) -> Vec<u32> {
    let mut items: Vec<u32> = ids.iter().filter_map(|id| by_id.get(id).copied()).collect();
    items.sort_unstable_by(|a, b| {
        let (x, y) = (&cat.items[*a as usize], &cat.items[*b as usize]);
        y.date.cmp(&x.date).then_with(|| x.name.cmp(&y.name))
    });
    items
}

/// The items matching `text` in `cat`, at most `limit` of the database's first matches (all:
/// `None`). The thread's work, apart from the channel; public for tests and the benchmark.
pub fn items(
    conn: &Connection,
    cat: &Arc<Catalog>,
    index: &mut Index,
    text: &str,
    limit: Option<usize>,
) -> rusqlite::Result<Vec<u32>> {
    let ids = super::run::ids(conn, &super::parse(text), limit)?;
    Ok(order(cat, index.get(cat), &ids))
}

/// Starts the thread on the catalog in `data`; `emit` is called from it with each answer.
pub fn spawn(data: PathBuf, emit: impl Fn(Out) + Send + 'static) -> Sender<Msg> {
    let (tx, rx) = mpsc::channel();
    let _ = std::thread::Builder::new()
        .name("lucidra-search".into())
        .spawn(move || run(&data, &rx, &emit));
    tx
}

fn run(data: &std::path::Path, rx: &Receiver<Msg>, emit: &impl Fn(Out)) {
    let mut conn: Option<Connection> = None;
    let mut index = Index::default();
    let mut pending_search: Option<Request> = None;
    let mut pending_cat: Option<CategoryRequest> = None;

    let push = |m: Msg, ps: &mut Option<Request>, pc: &mut Option<CategoryRequest>| match m {
        Msg::Search(r) => *ps = Some(r),
        Msg::Category(c) => *pc = Some(c),
    };

    loop {
        if pending_cat.is_none() && pending_search.is_none() {
            let Ok(m) = rx.recv() else { return };
            push(m, &mut pending_search, &mut pending_cat);
        }
        while let Ok(m) = rx.try_recv() {
            push(m, &mut pending_search, &mut pending_cat);
        }

        if let Some(cat_req) = pending_cat.take() {
            let Some(cat_def) = categories::by_id(cat_req.id) else {
                emit(Out::Category {
                    generation: cat_req.generation,
                    id: cat_req.id,
                    items: Vec::new(),
                    complete: true,
                    failed: false,
                });
                continue;
            };
            if conn.is_none() {
                conn = db::open_reader(data).ok();
            }
            let Some(c) = conn.as_ref() else {
                emit(Out::Category {
                    generation: cat_req.generation,
                    id: cat_req.id,
                    items: Vec::new(),
                    complete: true,
                    failed: true,
                });
                continue;
            };
            let query = super::ast::Query {
                expr: Some(cat_def.expr()),
            };
            let Ok(first) = super::run::ids(c, &query, Some(PAGE + 1)) else {
                conn = None;
                emit(Out::Category {
                    generation: cat_req.generation,
                    id: cat_req.id,
                    items: Vec::new(),
                    complete: true,
                    failed: true,
                });
                continue;
            };
            let more = first.len() > PAGE;
            let by_id = index.get(&cat_req.catalog);
            let page = order(&cat_req.catalog, by_id, &first[..first.len().min(PAGE)]);
            emit(Out::Category {
                generation: cat_req.generation,
                id: cat_req.id,
                items: page,
                complete: !more,
                failed: false,
            });
            if !more {
                continue;
            }
            while let Ok(m) = rx.try_recv() {
                push(m, &mut pending_search, &mut pending_cat);
            }
            if pending_cat.is_some() {
                continue;
            }
            let Ok(all) = super::run::ids(c, &query, None) else {
                emit(Out::Category {
                    generation: cat_req.generation,
                    id: cat_req.id,
                    items: Vec::new(),
                    complete: true,
                    failed: true,
                });
                continue;
            };
            let by_id = index.get(&cat_req.catalog);
            emit(Out::Category {
                generation: cat_req.generation,
                id: cat_req.id,
                items: order(&cat_req.catalog, by_id, &all),
                complete: true,
                failed: false,
            });
            continue;
        }

        let Some(first_req) = pending_search.take() else {
            continue;
        };
        let mut req = Some(first_req);
        loop {
            match rx.recv_timeout(DEBOUNCE) {
                Ok(Msg::Search(newer)) => req = Some(newer),
                Ok(Msg::Category(cat)) => {
                    pending_cat = Some(cat);
                    pending_search = req.take();
                    break;
                }
                Err(RecvTimeoutError::Timeout) => break,
                Err(RecvTimeoutError::Disconnected) => return,
            }
        }
        let Some(req) = req else {
            continue;
        };
        if req.text.trim().is_empty() {
            continue;
        }
        let t = Instant::now();
        let answer = |items: Vec<u32>, complete: bool, t: Instant| {
            Out::Found(Found {
                generation: req.generation,
                items,
                complete,
                millis: t.elapsed().as_millis() as u32,
                failed: false,
            })
        };
        let failed = |t: Instant| {
            Out::Found(Found {
                generation: req.generation,
                items: Vec::new(),
                complete: true,
                millis: t.elapsed().as_millis() as u32,
                failed: true,
            })
        };
        if conn.is_none() {
            conn = db::open_reader(data).ok();
        }
        let Some(c) = conn.as_ref().filter(|c| super::fts::ready(c)) else {
            // (a database that cannot be read, or an index still to be built: tried again with
            // the next question)
            conn = None;
            emit(failed(t));
            continue;
        };
        let query = super::parse(&req.text);
        let Ok(first) = super::run::ids(c, &query, Some(PAGE + 1)) else {
            emit(failed(t));
            continue;
        };
        let more = first.len() > PAGE;
        let by_id = index.get(&req.catalog);
        let page = order(&req.catalog, by_id, &first[..first.len().min(PAGE)]);
        emit(answer(page, !more, t));
        if !more {
            continue;
        }
        // a newer request is waiting: this one is stale, its rest is not looked for
        while let Ok(m) = rx.try_recv() {
            push(m, &mut pending_search, &mut pending_cat);
        }
        if pending_search.is_some() {
            continue;
        }
        let t = Instant::now();
        let Ok(all) = super::run::ids(c, &query, None) else {
            emit(failed(t));
            continue;
        };
        let by_id = index.get(&req.catalog);
        emit(answer(order(&req.catalog, by_id, &all), true, t));
    }
}
