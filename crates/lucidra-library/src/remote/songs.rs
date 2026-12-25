// SPDX-License-Identifier: GPL-3.0-or-later
//! A music server's songs in the catalog (docs/specs/music-servers.md). The server names a song (and its
//! picture) by a word of its own, which [`song`] gives back: it is kept where a photo's checksum is.
use std::collections::HashSet;
use std::path::Path;

use lucidra_core::remote::{self, ItemId, Remote, Song, Source};
use rusqlite::{Connection, OptionalExtension, params};

use super::{Shelf, Step, Stopped, Synced, Write, known, last_sync};
use crate::db::{self, Writer};
use crate::kind::Kind;
use crate::{ident, pathbytes, search, thumbs};

/// A server's playlist.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Playlist {
    /// The server's word for it.
    pub id: String,
    pub name: String,
    /// The same words again: nothing in it changed. `None`: the server does not say.
    pub stamp: Option<String>,
    /// Its songs in its order; `None`: as they were at the last sync.
    pub songs: Option<Vec<ItemId>>,
}

/// A music server as a sync needs it. Each call blocks.
pub trait Server {
    type Fault;
    /// How its library is: the same words again, no song changed. And how many songs. `None`: it cannot say
    /// just now.
    fn state(&self) -> Result<Option<(String, u64)>, Self::Fault>;
    /// Songs from number `from` on, a page of them; none: there are no more.
    fn songs(&self, from: u32) -> Result<Vec<Song>, Self::Fault>;
    /// The songs with a heart.
    fn hearts(&self) -> Result<Vec<ItemId>, Self::Fault>;
    /// Its playlists, none with its songs yet.
    fn playlists(&self) -> Result<Vec<Playlist>, Self::Fault>;
    /// The songs of playlist `id`, in its order; `None`: it is gone meanwhile.
    fn playlist(&self, id: &str) -> Result<Option<Vec<ItemId>>, Self::Fault>;
}

/// One music server's sync.
pub struct Sync<'a, S: Server> {
    pub server: &'a S,
    pub source: Source,
    /// The catalog's folder, and the thumbnails'.
    pub data: &'a Path,
    pub cache: &'a Path,
    pub shelf: &'a Shelf,
    /// The hearts are the server's; else the ones here stay.
    pub hearts: bool,
    /// A server new to the catalog shows its songs at once.
    pub shown: bool,
}

impl<S: Server> Sync<'_, S> {
    /// Brings the catalog up to date with the server (AC-SUB-2). Blocking, on a thread of its own. `step`
    /// hears how far it is and answers whether to go on.
    pub fn run(&self, step: &mut dyn FnMut(Step) -> bool) -> Result<Synced, Stopped<S::Fault>> {
        let root = self.write(Write::OpenMusic(self.source, self.shown))?.root;
        let conn = db::open_reader(self.data).map_err(|_| Stopped::Catalog)?;
        let last = last_sync(&conn, &self.source).map_err(|_| Stopped::Catalog)?;
        let state = self.server.state().map_err(Stopped::Server)?;
        let mut out = Synced::default();
        let same = last.is_some() && state.as_ref().map(|s| &s.0) == last.as_ref();
        if !same {
            if last.is_none() {
                out.of = state.as_ref().map_or(0, |s| s.1);
            }
            let there = self.pull(root, &mut out, step)?;
            // a song leaves only when the server was the same all along and each of its songs was seen: one
            // that is being scanned shows less than it has
            let after = self.server.state().map_err(Stopped::Server)?;
            let whole = after == state && state.as_ref().is_some_and(|s| s.1 == there.len() as u64);
            if whole {
                let here = known(&conn, &self.source).map_err(|_| Stopped::Catalog)?;
                let gone: Vec<ItemId> = (here.into_values().flatten())
                    .filter(|i| !there.contains(i))
                    .collect();
                out.gone = gone.len() as u64;
                if !gone.is_empty() {
                    self.write(Write::Gone(root, self.source, gone.clone()))?;
                    self.drop_pictures(&gone);
                }
            }
            if let Some((state, _)) = state.filter(|_| whole) {
                self.write(Write::Synced(root, self.source, state))?;
            }
        }
        if self.hearts {
            let hearts = self.server.hearts().map_err(Stopped::Server)?;
            let hearts = hearts.into_iter().collect();
            self.write(Write::Hearts(root, self.source, hearts))?;
        }
        self.playlists(root, &conn, &out, step)?;
        Ok(out)
    }

    /// The playlists as they are now (AC-SUB-6); only one that changed is read again.
    fn playlists(
        &self,
        root: i64,
        conn: &Connection,
        out: &Synced,
        step: &mut dyn FnMut(Step) -> bool,
    ) -> Result<(), Stopped<S::Fault>> {
        let was = stamps(conn, root).map_err(|_| Stopped::Catalog)?;
        let mut all = Vec::new();
        for mut p in self.server.playlists().map_err(Stopped::Server)? {
            let same =
                |(id, stamp): &(String, String)| *id == p.id && Some(stamp) == p.stamp.as_ref();
            if !was.iter().any(same) {
                if !step(out.step()) {
                    return Err(Stopped::Asked);
                }
                p.songs = self.server.playlist(&p.id).map_err(Stopped::Server)?;
                if p.songs.is_none() {
                    continue;
                }
            }
            all.push(p);
        }
        self.write(Write::Playlists(root, self.source, all))
            .map(drop)
    }

    /// Fetches every song; which there are.
    fn pull(
        &self,
        root: i64,
        out: &mut Synced,
        step: &mut dyn FnMut(Step) -> bool,
    ) -> Result<HashSet<ItemId>, Stopped<S::Fault>> {
        let (mut there, mut from) = (HashSet::new(), 0);
        loop {
            if !step(out.step()) {
                return Err(Stopped::Asked);
            }
            let songs = self.server.songs(from).map_err(Stopped::Server)?;
            from += songs.len() as u32;
            let before = there.len();
            there.extend(songs.iter().map(|s| s.item));
            // (a server that gives the same songs for ever is not followed for ever)
            if there.len() == before {
                return Ok(there);
            }
            out.put = there.len() as u64;
            let done = self.write(Write::Songs(root, self.source, songs, self.hearts))?;
            self.drop_pictures(&done.changed);
        }
    }

    fn write(&self, w: Write) -> Result<super::Done, Stopped<S::Fault>> {
        self.shelf.ask(w).ok_or(Stopped::Catalog)
    }

    fn drop_pictures(&self, items: &[ItemId]) {
        let source = self.source;
        let ids: Vec<_> = (items.iter())
            .map(|&item| Remote { source, item }.id())
            .collect();
        thumbs::forget(self.cache, &ids);
    }
}

/// The song at `at`, as the server told of it, with the server's own words for it and its picture.
pub fn song(data: &Path, at: &Remote) -> Option<Song> {
    let conn = db::open_reader(data).ok()?;
    let row = conn.query_row(
        "SELECT full_hash, title, artist, album, genre, year, track_no, disc_no, duration_ms, size, ext, favorite \
         FROM assets WHERE id = ?1 AND kind = 'audio'",
        [ident::hex(&at.id())],
        |r| {
            let words: Option<String> = r.get(0)?;
            let ms: Option<i64> = r.get(8)?;
            Ok((
                words,
                Song {
                    item: at.item,
                    title: r.get::<_, Option<String>>(1)?.unwrap_or_default(),
                    artist: r.get(2)?,
                    album: r.get(3)?,
                    genre: r.get(4)?,
                    year: r.get(5)?,
                    track: r.get(6)?,
                    disc: r.get(7)?,
                    seconds: ms.map(|ms| (ms / 1000) as u32),
                    size: r.get::<_, i64>(9)? as u64,
                    ending: r.get::<_, Option<String>>(10)?.unwrap_or_default(),
                    favorite: r.get(11)?,
                    ..Song::default()
                },
            ))
        },
    );
    let (words, mut song) = row.optional().ok()??;
    let words = words?;
    let (id, cover) = words.split_once('\n')?;
    song.id = id.into();
    song.cover = (!cover.is_empty()).then(|| cover.into());
    Some(song)
}

/// The playlists of the last sync that said when they changed: id and stamp.
fn stamps(conn: &Connection, root: i64) -> rusqlite::Result<Vec<(String, String)>> {
    conn.prepare("SELECT id, stamp FROM playlists WHERE root_id = ?1 AND stamp IS NOT NULL")?
        .query_map([root], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect()
}

fn id_of(s: &Source, item: ItemId) -> String {
    ident::hex(&Remote { source: *s, item }.id())
}

impl Writer {
    /// The songs whose picture is another one now.
    pub(super) fn put_songs(
        &mut self,
        root: i64,
        s: &Source,
        songs: &[Song],
        hearts: bool,
    ) -> rusqlite::Result<Vec<ItemId>> {
        self.still(root, s)?;
        let tx = self.conn().unchecked_transaction()?;
        let now = db::now_ms();
        let mut changed = Vec::new();
        {
            let mut was = tx.prepare_cached("SELECT full_hash FROM assets WHERE id = ?1")?;
            let mut put = tx.prepare_cached(
                "INSERT INTO assets(id, content_id, full_hash, kind, ext, size, duration_ms, title, artist, album, \
                     genre, year, track_no, disc_no, favorite, updated_at) \
                 VALUES(?1, ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15) \
                 ON CONFLICT(id) DO UPDATE SET full_hash = ?2, ext = ?4, size = ?5, duration_ms = ?6, title = ?7, \
                     artist = ?8, album = ?9, genre = ?10, year = ?11, track_no = ?12, disc_no = ?13, \
                     favorite = iif(?16, ?14, favorite), updated_at = ?15, missing_since = NULL",
            )?;
            let mut off =
                tx.prepare_cached("DELETE FROM asset_paths WHERE asset_id = ?1 AND root_id = ?2")?;
            let mut path = tx.prepare_cached(
                "INSERT INTO asset_paths(asset_id, root_id, rel_path, mtime, size) VALUES(?1, ?2, ?3, ?4, ?5)",
            )?;
            for a in songs {
                let id = id_of(s, a.item);
                // (a line end parts the two words, so neither has one)
                let line = |t: &str| t.replace('\n', " ");
                let words = format!(
                    "{}\n{}",
                    line(&a.id),
                    line(a.cover.as_deref().unwrap_or(""))
                );
                let before: Option<Option<String>> =
                    was.query_row([&id], |r| r.get(0)).optional()?;
                if before.is_some_and(|b| b.as_deref() != Some(&words)) {
                    changed.push(a.item);
                }
                let ending: String = (a.ending.chars())
                    .filter(char::is_ascii_alphanumeric)
                    .take(8)
                    .collect::<String>()
                    .to_ascii_lowercase();
                let name = match a.track {
                    Some(n) => format!("{n:02} {}.{ending}", a.title),
                    None => format!("{}.{ending}", a.title),
                };
                let part = |t: &Option<String>| t.clone().unwrap_or_default();
                let rel = remote::song_rel(&part(&a.artist), &part(&a.album), &a.item, &name);
                put.execute(params![
                    id,
                    words,
                    Kind::Audio.as_str(),
                    ending,
                    a.size as i64,
                    a.seconds.map(|s| i64::from(s) * 1000),
                    (!a.title.trim().is_empty()).then_some(&a.title),
                    a.artist,
                    a.album,
                    a.genre,
                    a.year,
                    a.track,
                    a.disc,
                    a.favorite,
                    now,
                    hearts
                ])?;
                off.execute(params![id, root])?;
                path.execute(params![
                    id,
                    root,
                    pathbytes::to_bytes(&rel),
                    a.added.unwrap_or(0),
                    a.size as i64
                ])?;
                search::fts::reindex(&tx, &id)?;
            }
        }
        tx.commit()?;
        Ok(changed)
    }

    pub(super) fn put_playlists(
        &mut self,
        root: i64,
        s: &Source,
        all: &[Playlist],
    ) -> rusqlite::Result<()> {
        self.still(root, s)?;
        let tx = self.conn().unchecked_transaction()?;
        let had: Vec<String> = tx
            .prepare("SELECT id FROM playlists WHERE root_id = ?1")?
            .query_map([root], |r| r.get(0))?
            .collect::<rusqlite::Result<_>>()?;
        for id in had.iter().filter(|id| !all.iter().any(|p| p.id == **id)) {
            tx.execute(
                "DELETE FROM playlists WHERE root_id = ?1 AND id = ?2",
                params![root, id],
            )?;
        }
        for p in all {
            let songs = p.songs.as_ref().map(|songs| {
                let id = |&item: &ItemId| Remote { source: *s, item }.id();
                songs.iter().flat_map(id).collect::<Vec<u8>>()
            });
            match songs {
                Some(songs) => tx.execute(
                    "INSERT OR REPLACE INTO playlists(root_id, id, name, stamp, songs) VALUES(?1, ?2, ?3, ?4, ?5)",
                    params![root, p.id, p.name, p.stamp, songs],
                )?,
                None => tx.execute(
                    "UPDATE playlists SET name = ?3 WHERE root_id = ?1 AND id = ?2",
                    params![root, p.id, p.name],
                )?,
            };
        }
        tx.commit()
    }

    pub(super) fn set_hearts(
        &mut self,
        root: i64,
        s: &Source,
        on: &HashSet<ItemId>,
    ) -> rusqlite::Result<()> {
        self.still(root, s)?;
        let on: HashSet<String> = on.iter().map(|&i| id_of(s, i)).collect();
        let had: HashSet<String> = favorites(self.conn(), root)?;
        let tx = self.conn().unchecked_transaction()?;
        for (ids, heart) in [(on.difference(&had), true), (had.difference(&on), false)] {
            for id in ids {
                tx.prepare_cached(
                    "UPDATE assets SET favorite = ?2, updated_at = ?3 WHERE id = ?1",
                )?
                .execute(params![id, heart, db::now_ms()])?;
            }
        }
        tx.commit()
    }
}

fn favorites(conn: &Connection, root: i64) -> rusqlite::Result<HashSet<String>> {
    conn.prepare(
        "SELECT a.id FROM asset_paths p JOIN assets a ON a.id = p.asset_id \
         WHERE p.root_id = ?1 AND a.favorite = 1",
    )?
    .query_map([root], |r| r.get(0))?
    .collect()
}

#[cfg(test)]
#[path = "songs_tests.rs"]
mod tests;
