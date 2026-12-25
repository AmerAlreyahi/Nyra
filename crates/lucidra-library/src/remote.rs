// SPDX-License-Identifier: GPL-3.0-or-later
//! A server's items in the catalog (ADR 0031): its root, their rows, and what a sync does. Nothing here is
//! logged for a later sync between computers, nor kept as a missing item: the server is their home. This crate
//! has no way to the network (the tagging helper's tests build it): what talks to the server is handed in, a
//! [`Server`] for a sync and [`Pictures`] for the thumbnails.
use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::mpsc::{self, SyncSender};

use lucidra_core::remote::{self, Asset, ItemId, Page, Remote, Song, Source, civil};
use rusqlite::{Connection, OptionalExtension, params};

use crate::db::{self, Writer};
use crate::kind::Kind;
use crate::{ident, pathbytes, search, thumbs};

pub mod songs;

/// A server as a sync needs it. Each call blocks.
pub trait Server {
    type Fault;
    /// Page `page` (from 1) of the items, newest first; `since` (ms): only what changed from then on.
    fn page(&self, page: u32, since: Option<i64>) -> Result<Page, Self::Fault>;
    /// The months (`2026-12…`) and how many items each has.
    fn months(&self) -> Result<Vec<(String, u64)>, Self::Fault>;
    /// Every item of a month, as [`Self::months`] names it.
    fn month(&self, month: &str) -> Result<Vec<ItemId>, Self::Fault>;
    /// The copies of these items' pictures kept outside this crate are stale.
    fn stale(&self, items: &[ItemId]);
}

/// How a server's pictures come (the app gives it once, when it starts).
#[derive(Clone, Copy)]
pub struct Pictures {
    /// Writes the item's picture to the path, the server's small one or its preview (`true`).
    pub fetch: fn(&Remote, bool, &Path, &dyn Fn() -> bool) -> Fetched,
    /// Runs the write while the item's server is connected; `false`: it is not any more, nothing ran.
    pub keep: fn(&Source, &mut dyn FnMut()) -> bool,
}

/// What became of a picture asked for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fetched {
    Here,
    /// The server has none.
    None,
    /// It could not be asked: that says nothing about the picture.
    Later,
}

pub static PICTURES: std::sync::OnceLock<Pictures> = std::sync::OnceLock::new();

/// What the writer is asked, each answered once it is in the catalog.
#[derive(Debug)]
pub(crate) enum Write {
    /// The server's items are welcome: its root is made, and its number answered (as `Answer::root`). The
    /// writes below name that number: a root's is never given again, so what a sync still brings after the
    /// server was disconnected (or connected anew) finds no root and is refused.
    /// Not made before, its items show, or (`false`) wait until they are shown.
    Open(Source, bool),
    /// The same for a music server.
    OpenMusic(Source, bool),
    /// (`false`: the hearts here stay as they are)
    Put(i64, Source, Vec<Asset>, bool),
    Songs(i64, Source, Vec<Song>, bool),
    /// The items whose file is here too, and no other: the views leave them out.
    Twins(Source, HashSet<ItemId>),
    /// These have a heart, and no other of its songs.
    Hearts(i64, Source, HashSet<ItemId>),
    /// The server's playlists, and no other.
    Playlists(i64, Source, Vec<songs::Playlist>),
    /// Items the server does not have (any more).
    Gone(i64, Source, Vec<ItemId>),
    /// A whole sync ended; how the server was then (what the next one starts from).
    Synced(i64, Source, String),
    /// Its items show in the views, or not (they stay in the catalog).
    Show(Source, bool),
    /// Everything of the server leaves the catalog.
    Close(Source),
}

/// What a write answers.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct Done {
    root: i64,
    /// The items whose picture is another one now.
    changed: Vec<ItemId>,
}

/// `None`: it was not written.
pub(crate) type Answer = Option<Done>;

/// Where a sync writes: the library's one writer thread. Each call waits for its answer.
#[derive(Clone)]
pub struct Shelf(pub(crate) mpsc::Sender<crate::Msg>);

impl Shelf {
    fn ask(&self, w: Write) -> Answer {
        let (ack, answer) = mpsc::sync_channel(1);
        self.0.send(crate::Msg::Remote(w, ack)).ok()?;
        answer.recv().ok()?
    }

    pub fn show(&self, source: Source, on: bool) -> bool {
        self.ask(Write::Show(source, on)).is_some()
    }

    #[cfg(test)]
    pub(crate) fn gone(&self, root: i64, source: Source, items: Vec<ItemId>) -> bool {
        self.ask(Write::Gone(root, source, items)).is_some()
    }

    /// Leaves out of the views the items that are here too ([`crate::mirror::twins`]).
    pub fn twins(&self, source: Source, all: HashSet<ItemId>) -> bool {
        self.ask(Write::Twins(source, all)).is_some()
    }

    /// Removes the server from the catalog, and its thumbnails from `cache`; `false`: not all of it went.
    /// (The caller has let the server go first: nothing of it is written any more.)
    pub fn close(&self, source: Source, cache: &Path) -> bool {
        self.ask(Write::Close(source)).is_some() && thumbs::forget_server(cache, &source).is_ok()
    }
}

/// Runs `w` on the writer; whether the views have something new to load.
pub(crate) fn run(writer: &mut Writer, w: Write, ack: &SyncSender<Answer>) -> rusqlite::Result<()> {
    let nothing = |()| Done::default();
    let done = match w {
        Write::Open(..) | Write::OpenMusic(..) => {
            let (path, kind, s, shown) = match &w {
                Write::OpenMusic(s, on) => (remote::music_root(s), "subsonic", s, *on),
                Write::Open(s, on) => (remote::root(s), "immich", s, *on),
                _ => unreachable!("matched above"),
            };
            writer.open_server(&path, kind, s, shown).map(|root| Done {
                root,
                ..Done::default()
            })
        }
        Write::Songs(r, s, songs, hearts) => writer
            .put_songs(r, &s, &songs, hearts)
            .map(|changed| Done { root: r, changed }),
        Write::Hearts(r, s, on) => writer.set_hearts(r, &s, &on).map(nothing),
        Write::Playlists(r, s, all) => writer.put_playlists(r, &s, &all).map(nothing),
        Write::Twins(s, all) => writer.set_twins(&s, &all).map(nothing),
        Write::Put(r, s, items, hearts) => writer
            .put_items(r, &s, &items, hearts)
            .map(|changed| Done { root: r, changed }),
        Write::Gone(r, s, items) => writer.drop_items(r, &s, &items).map(nothing),
        Write::Synced(r, s, at) => writer.synced(r, &s, &at).map(nothing),
        Write::Show(s, on) => writer.show_server(&s, on).map(nothing),
        Write::Close(s) => writer.close_server(&s).map(nothing),
    };
    match done {
        Ok(done) => {
            let _ = ack.send(Some(done));
            Ok(())
        }
        // (its server was disconnected meanwhile: the sync hears it and stops; nothing is wrong)
        Err(rusqlite::Error::QueryReturnedNoRows) => {
            let _ = ack.send(None);
            Ok(())
        }
        Err(e) => {
            let _ = ack.send(None);
            Err(e)
        }
    }
}

fn since_key(s: &Source) -> String {
    format!("server:{}", remote::hex(s))
}

pub(crate) fn root_id(conn: &Connection, s: &Source) -> rusqlite::Result<Option<i64>> {
    conn.query_row(
        "SELECT id FROM roots WHERE path IN (?1, ?2)",
        params![
            pathbytes::to_bytes(&remote::root(s)),
            pathbytes::to_bytes(&remote::music_root(s))
        ],
        |r| r.get(0),
    )
    .optional()
}

impl Writer {
    fn open_server(
        &mut self,
        path: &Path,
        kind: &str,
        s: &Source,
        shown: bool,
    ) -> rusqlite::Result<i64> {
        // (`smart = 0`: no tagging, faces or sidecars for what is not on this computer)
        self.conn().execute(
            "INSERT OR IGNORE INTO roots(path, kind, added_at, updated_at, smart, enabled) \
             VALUES(?1, ?3, ?2, ?2, 0, ?4)",
            params![pathbytes::to_bytes(path), db::now_ms(), kind, shown],
        )?;
        root_id(self.conn(), s)?.ok_or(rusqlite::Error::QueryReturnedNoRows)
    }

    /// `QueryReturnedNoRows`: root `root` is not (any more) the server's.
    fn still(&self, root: i64, s: &Source) -> rusqlite::Result<()> {
        match root_id(self.conn(), s)? == Some(root) {
            true => Ok(()),
            false => Err(rusqlite::Error::QueryReturnedNoRows),
        }
    }

    fn put_items(
        &mut self,
        root: i64,
        s: &Source,
        items: &[Asset],
        hearts: bool,
    ) -> rusqlite::Result<Vec<ItemId>> {
        self.still(root, s)?;
        let tx = self.conn().unchecked_transaction()?;
        let now = db::now_ms();
        let mut changed = Vec::new();
        {
            let mut was = tx.prepare_cached("SELECT full_hash FROM assets WHERE id = ?1")?;
            let mut put = tx.prepare_cached(
                "INSERT INTO assets(id, content_id, full_hash, kind, ext, size, width, height, aspect, duration_ms, \
                     taken_at, modified_at, camera_model, lens, favorite, updated_at, is_live_pair) \
                 VALUES(?1, ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?17) \
                 ON CONFLICT(id) DO UPDATE SET full_hash = ?2, kind = ?3, ext = ?4, size = ?5, width = ?6, \
                     height = ?7, aspect = ?8, duration_ms = ?9, taken_at = ?10, modified_at = ?11, \
                     camera_model = ?12, lens = ?13, favorite = iif(?16, ?14, favorite), updated_at = ?15, \
                     is_live_pair = ?17, missing_since = NULL",
            )?;
            let mut off =
                tx.prepare_cached("DELETE FROM asset_paths WHERE asset_id = ?1 AND root_id = ?2")?;
            let mut path = tx.prepare_cached(
                "INSERT INTO asset_paths(asset_id, root_id, rel_path, mtime, size) VALUES(?1, ?2, ?3, ?4, ?5)",
            )?;
            for a in items {
                let id = ident::hex(
                    &Remote {
                        source: *s,
                        item: a.item,
                    }
                    .id(),
                );
                let before: Option<Option<String>> =
                    was.query_row([&id], |r| r.get(0)).optional()?;
                if before.is_some_and(|b| b.as_deref() != Some(&a.checksum)) {
                    changed.push(a.item);
                }
                let (year, month, _) = civil(a.taken.div_euclid(86_400));
                let rel = remote::rel(year, month, &a.item, &a.name);
                let ext = rel.extension().map(|e| e.to_string_lossy().to_lowercase());
                let kind = if a.video { Kind::Video } else { Kind::Image };
                let aspect = (a.height > 0).then(|| f64::from(a.width) / f64::from(a.height));
                let known = |n: u32| (n > 0).then_some(n);
                put.execute(params![
                    id,
                    a.checksum,
                    kind.as_str(),
                    ext,
                    a.size as i64,
                    known(a.width),
                    known(a.height),
                    aspect,
                    a.duration_ms.map(|d| d as i64),
                    a.taken,
                    a.changed,
                    a.camera,
                    a.lens,
                    a.favorite,
                    now,
                    hearts,
                    a.live
                ])?;
                off.execute(params![id, root])?;
                path.execute(params![
                    id,
                    root,
                    pathbytes::to_bytes(&rel),
                    a.taken * 1000,
                    a.size as i64
                ])?;
                search::fts::reindex(&tx, &id)?;
            }
        }
        tx.commit()?;
        Ok(changed)
    }

    fn set_twins(&mut self, s: &Source, all: &HashSet<ItemId>) -> rusqlite::Result<()> {
        let Some(root) = root_id(self.conn(), s)? else {
            return Ok(());
        };
        let of = |&item: &ItemId| ident::hex(&Remote { source: *s, item }.id());
        let all: HashSet<String> = all.iter().map(of).collect();
        let tx = self.conn().unchecked_transaction()?;
        let were: Vec<(String, bool)> = tx
            .prepare(
                "SELECT a.id, a.hidden FROM asset_paths p JOIN assets a ON a.id = p.asset_id \
                 WHERE p.root_id = ?1",
            )?
            .query_map([root], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<rusqlite::Result<_>>()?;
        let mut set = tx.prepare("UPDATE assets SET hidden = ?2 WHERE id = ?1")?;
        for (id, was) in &were {
            if all.contains(id) != *was {
                set.execute(params![id, !was])?;
            }
        }
        drop(set);
        tx.commit()
    }

    fn drop_items(&mut self, root: i64, s: &Source, items: &[ItemId]) -> rusqlite::Result<()> {
        self.still(root, s)?;
        let tx = self.conn().unchecked_transaction()?;
        for item in items {
            forget(
                &tx,
                &ident::hex(
                    &Remote {
                        source: *s,
                        item: *item,
                    }
                    .id(),
                ),
            )?;
        }
        tx.commit()
    }

    fn synced(&mut self, root: i64, s: &Source, at: &str) -> rusqlite::Result<()> {
        self.still(root, s)?;
        let now = db::now_ms();
        self.conn().execute(
            "INSERT OR REPLACE INTO meta(key, value) VALUES(?1, ?2)",
            params![since_key(s), at],
        )?;
        self.conn().execute(
            "UPDATE roots SET last_scan_at = ?2, updated_at = ?2 WHERE id = ?1",
            params![root, now],
        )?;
        Ok(())
    }

    fn show_server(&mut self, s: &Source, on: bool) -> rusqlite::Result<()> {
        self.conn().execute(
            "UPDATE roots SET enabled = ?2, updated_at = ?3 WHERE id = ?1",
            params![root_id(self.conn(), s)?, on, db::now_ms()],
        )?;
        Ok(())
    }

    fn close_server(&mut self, s: &Source) -> rusqlite::Result<()> {
        let Some(root) = root_id(self.conn(), s)? else {
            return Ok(());
        };
        let tx = self.conn().unchecked_transaction()?;
        let ids: Vec<String> = tx
            .prepare("SELECT asset_id FROM asset_paths WHERE root_id = ?1")?
            .query_map([root], |r| r.get(0))?
            .collect::<rusqlite::Result<_>>()?;
        for id in &ids {
            forget(&tx, id)?;
        }
        tx.execute("DELETE FROM roots WHERE id = ?1", [root])?;
        tx.execute("DELETE FROM meta WHERE key = ?1", [since_key(s)])?;
        tx.commit()
    }
}

/// Item `id` leaves the catalog whole.
fn forget(conn: &Connection, id: &str) -> rusqlite::Result<()> {
    for sql in [
        "DELETE FROM search_fts WHERE rowid = (SELECT rowid FROM assets WHERE id = ?1)",
        "DELETE FROM asset_paths WHERE asset_id = ?1",
        "DELETE FROM assets WHERE id = ?1",
    ] {
        conn.prepare_cached(sql)?.execute([id])?;
    }
    Ok(())
}

/// How the server was at the last whole sync ([`Write::Synced`]); `None`: there was none.
fn last_sync(conn: &Connection, s: &Source) -> rusqlite::Result<Option<String>> {
    conn.query_row(
        "SELECT value FROM meta WHERE key = ?1",
        [since_key(s)],
        |r| r.get(0),
    )
    .optional()
}

/// The server's items in the catalog, by month (`2026-12`).
fn known(conn: &Connection, s: &Source) -> rusqlite::Result<HashMap<String, HashSet<ItemId>>> {
    let mut out: HashMap<String, HashSet<ItemId>> = HashMap::new();
    let Some(root) = root_id(conn, s)? else {
        return Ok(out);
    };
    let mut st = conn.prepare("SELECT rel_path FROM asset_paths WHERE root_id = ?1")?;
    let mut rows = st.query([root])?;
    while let Some(r) = rows.next()? {
        let rel = pathbytes::from_bytes(r.get_ref(0)?.as_blob()?);
        let mut parts = rel.iter().map(|p| p.to_string_lossy());
        if let (Some(y), Some(m), Some(item)) = (parts.next(), parts.next(), parts.next())
            && let Some(item) = remote::unhex(&item)
        {
            out.entry(format!("{y}-{m}")).or_default().insert(item);
        }
    }
    Ok(out)
}

/// How a sync went.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Synced {
    pub put: u64,
    pub gone: u64,
    /// The items there are, of a first sync (0: a later one, which asks for changes alone).
    pub of: u64,
}

/// How far a sync is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Step {
    pub done: u64,
    /// [`Synced::of`].
    pub of: u64,
}

impl Synced {
    fn step(&self) -> Step {
        Step {
            done: self.put,
            of: self.of,
        }
    }
}

/// Why a sync stopped. What it wrote stays; the next one goes on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Stopped<F> {
    Server(F),
    /// The catalog could not be read or written.
    Catalog,
    /// Asked to.
    Asked,
}

/// One server's sync.
pub struct Sync<'a, S: Server> {
    pub server: &'a S,
    pub source: Source,
    /// The catalog's folder, and the thumbnails'.
    pub data: &'a Path,
    pub cache: &'a Path,
    pub shelf: &'a Shelf,
    /// The hearts are the server's; else the ones here stay.
    pub hearts: bool,
    /// A server new to the catalog shows its items at once.
    pub shown: bool,
}

impl<S: Server> Sync<'_, S> {
    /// Brings the catalog up to date with the server (AC-IMM-5, AC-IMM-6). Blocking, on a thread of its own.
    /// `step` hears how far it is and answers whether to go on.
    pub fn run(&self, step: &mut dyn FnMut(Step) -> bool) -> Result<Synced, Stopped<S::Fault>> {
        let root = self.write(Write::Open(self.source, self.shown))?.root;
        let since = last_sync(&self.read()?, &self.source)
            .map_err(|_| Stopped::Catalog)?
            .and_then(|t| t.parse().ok());
        let mut out = Synced::default();
        if since.is_none() {
            out.of = self
                .server
                .months()
                .map_err(Stopped::Server)?
                .iter()
                .map(|m| m.1)
                .sum();
        }
        let newest = self.pull(root, since, &mut out, step)?;
        let mut newest = newest.max(since.unwrap_or(0));
        // what is not on the server's timeline any more leaves (a delete is no change an item could tell);
        // what is there and not here (out of the archive, say) is fetched by reading it all once more
        if !self.settle(root, &mut out, step)? && since.is_some() {
            newest = self.pull(root, None, &mut out, step)?.max(newest);
            self.settle(root, &mut out, step)?;
        }
        self.write(Write::Synced(root, self.source, newest.to_string()))?;
        Ok(out)
    }

    fn read(&self) -> Result<Connection, Stopped<S::Fault>> {
        db::open_reader(self.data).map_err(|_| Stopped::Catalog)
    }

    fn write(&self, w: Write) -> Result<Done, Stopped<S::Fault>> {
        self.shelf.ask(w).ok_or(Stopped::Catalog)
    }

    /// The pictures of these items kept here are not theirs any more.
    fn drop_pictures(&self, items: &[ItemId]) {
        let at = |&item: &ItemId| {
            Remote {
                source: self.source,
                item,
            }
            .id()
        };
        thumbs::forget(self.cache, &items.iter().map(at).collect::<Vec<_>>());
        self.server.stale(items);
    }

    /// Fetches the pages; the newest change among them.
    fn pull(
        &self,
        root: i64,
        since: Option<i64>,
        out: &mut Synced,
        step: &mut dyn FnMut(Step) -> bool,
    ) -> Result<i64, Stopped<S::Fault>> {
        let (mut newest, mut page) = (0, Some(1));
        while let Some(n) = page {
            if !step(out.step()) {
                return Err(Stopped::Asked);
            }
            let found = self.server.page(n, since).map_err(Stopped::Server)?;
            out.put += found.assets.len() as u64;
            newest = (found.assets.iter())
                .map(|a| a.changed)
                .fold(newest, i64::max);
            // (a server that says "more" for ever is not followed for ever)
            page = (found.next).filter(|next| *next > n && !found.assets.is_empty());
            if !found.assets.is_empty() {
                let done = self.write(Write::Put(root, self.source, found.assets, self.hearts))?;
                self.drop_pictures(&done.changed);
            }
        }
        step(out.step());
        Ok(newest)
    }

    /// Compares the months; `false`: the server has items the catalog lacks.
    fn settle(
        &self,
        root: i64,
        out: &mut Synced,
        step: &mut dyn FnMut(Step) -> bool,
    ) -> Result<bool, Stopped<S::Fault>> {
        let mut here = known(&self.read()?, &self.source).map_err(|_| Stopped::Catalog)?;
        let mut whole = true;
        let mut gone: Vec<ItemId> = Vec::new();
        for (name, count) in self.server.months().map_err(Stopped::Server)? {
            let month = here
                .remove(name.get(..7).unwrap_or(&name))
                .unwrap_or_default();
            if month.len() as u64 == count {
                continue;
            }
            if !step(out.step()) {
                return Err(Stopped::Asked);
            }
            let there: HashSet<ItemId> = self
                .server
                .month(&name)
                .map_err(Stopped::Server)?
                .into_iter()
                .collect();
            whole &= there.is_subset(&month);
            gone.extend(month.difference(&there));
        }
        gone.extend(here.into_values().flatten());
        if !gone.is_empty() {
            out.gone += gone.len() as u64;
            self.write(Write::Gone(root, self.source, gone.clone()))?;
            self.drop_pictures(&gone);
        }
        Ok(whole)
    }
}

#[cfg(test)]
#[path = "remote_tests.rs"]
pub(crate) mod tests;
