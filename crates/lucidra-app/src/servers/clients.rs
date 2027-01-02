// SPDX-License-Identifier: GPL-3.0-or-later
//! What the rest of the app asks of a server, whichever kind it is: its items for the library's sync, its
//! pictures, where a film or a song plays from, a heart. All of it blocks: worker threads'.
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::sync::{OnceLock, RwLock};

use lucidra_core::remote::{ItemId, Page, Remote, Song, Source};
use lucidra_library::remote::{Fetched, PICTURES, Pictures, Server as Photos, Sync, songs};
use lucidra_player::Pieces;
use lucidra_player::tags::{Art, Tags};
use lucidra_sources::immich::{Immich, Size};
use lucidra_sources::subsonic::Subsonic;

use super::*;
use crate::video::page::Whole;

/// The catalog's folder: a music server's own words for its songs are in it.
static DATA: OnceLock<PathBuf> = OnceLock::new();

/// Once, as the app starts: where copies are kept, and how the library gets a server's pictures.
pub fn start(data: &Path, cache: &Path) {
    open::keep_in(cache);
    let _ = DATA.set(data.into());
    let _ = PICTURES.set(Pictures {
        fetch: |at, large, to, stop| {
            let music = open::server(&at.source).is_some_and(|c| c.music().is_some());
            let size = if large { Size::Preview } else { Size::Thumb };
            let got = match music {
                false => open::fetch(at, size, to, stop),
                true => match known(at).and_then(|s| s.cover) {
                    None => Err(Fault::Gone),
                    Some(word) => open::cover(&at.source, &word, stop).and_then(|kept| {
                        let copied = std::fs::copy(kept, to).map(drop);
                        copied.map_err(|e| Fault::Unreachable(e.to_string()))
                    }),
                },
            };
            match got {
                Ok(()) => Fetched::Here,
                Err(Fault::Gone) => Fetched::None,
                Err(_) => Fetched::Later,
            }
        },
        keep: |source, put| open::keep(source, put).is_some(),
    });
}

fn known(at: &Remote) -> Option<Song> {
    songs::song(DATA.get()?, at)
}

/// The film at `path` (the film engine asks, on its own thread).
pub fn film(path: &Path) -> Result<Arc<dyn Pieces>, String> {
    let at = remote::parse(path).ok_or("server: no such item")?;
    let server = open::server(&at.source).ok_or("server: not connected")?;
    let server = server.photos().ok_or("server: no films there")?;
    let film = (server.film(&at.item)).map_err(|f| format!("server: {f:?}"))?;
    Ok(Arc::new(Whole(film)))
}

/// What [`song`]'s words begin with when it is the server, not the song.
pub const DOWN: &str = "server down: ";

/// The song at `path` (the song engine asks, on its own thread).
pub fn song(path: &Path) -> Result<Arc<dyn Pieces>, String> {
    if lucidra_core::cd::is_cd(path) {
        return crate::cds::song(path);
    }
    let at = remote::parse(path).ok_or("server: no such item")?;
    let server = open::server(&at.source).ok_or(format!("{DOWN}not connected"))?;
    let server = server.music().ok_or("server: no songs there")?;
    let song = known(&at).ok_or("server: no such song")?;
    let song = server.song(&song.id).map_err(|f| match f {
        // (the song's own trouble: the others are tried)
        Fault::Gone | Fault::Refused(_) => format!("server: {f:?}"),
        f => format!("{DOWN}{f:?}"),
    })?;
    Ok(Arc::new(Whole(song)))
}

/// What the player shows of the server's or a CD's song at `path`; `None`: it is a file here.
pub fn tags(path: &Path) -> Option<Tags> {
    if lucidra_core::cd::is_cd(path) {
        return Some(crate::cds::tags(path));
    }
    if !remote::is_remote(path) {
        return None;
    }
    let song = remote::parse(path).and_then(|at| known(&at));
    Some(song.map_or_else(Tags::default, |s| Tags {
        title: Some(s.title).filter(|t| !t.is_empty()),
        artist: s.artist,
        album: s.album,
        track: s.track,
        year: s.year,
        seconds: s.seconds.map(f64::from),
        // (the picture is the song's: `cover` knows whose)
        art: s.cover.map(|_| Art::Embedded(path.into())),
        ..Tags::default()
    }))
}

/// A cover's bytes: a file's, the server's, or a CD's.
pub fn cover(art: &Art) -> Option<Vec<u8>> {
    if lucidra_core::cd::is_cd(art.source()) {
        return Some(crate::cds::COVER.to_vec());
    }
    let Some(at) = remote::parse(art.source()) else {
        return lucidra_player::tags::cover(art);
    };
    let kept = open::cover(&at.source, &known(&at)?.cover?, &|| false).ok()?;
    std::fs::read(kept).ok()
}

/// Tells the server that its song at `path` plays now, or (`whole`) was heard; whether it took it.
pub fn played(path: &Path, whole: bool) -> bool {
    let told = || {
        let at = remote::parse(path)?;
        let server = open::server(&at.source)?;
        server.music()?.played(&known(&at)?.id, whole).ok()
    };
    told().is_some()
}

/// The servers whose items' hearts stay on this computer.
static OWN_HEARTS: RwLock<Vec<Source>> = RwLock::new(Vec::new());

pub(super) fn keep_hearts(of: Vec<Source>) {
    *OWN_HEARTS.write().unwrap_or_else(|e| e.into_inner()) = of;
}

/// Tells the server of a heart, on or off; whether it agreed (one that is not to be told does).
pub fn heart(source: &Source, items: &[ItemId], on: bool) -> bool {
    let own = OWN_HEARTS.read().unwrap_or_else(|e| e.into_inner());
    if own.contains(source) {
        return true;
    }
    drop(own);
    let Some(server) = open::server(source) else {
        return false;
    };
    match &*server {
        Client::Photos(c) => c.favorite(items, on).is_ok(),
        Client::Music(c) => {
            let id = |&item: &ItemId| {
                let source = *source;
                known(&Remote { source, item }).map(|s| s.id)
            };
            let ids: Option<Vec<String>> = items.iter().map(id).collect();
            ids.is_some_and(|ids| {
                let ids: Vec<&str> = ids.iter().map(String::as_str).collect();
                c.favorite(&ids, on).is_ok()
            })
        }
    }
}

pub(super) fn kind(c: &Client) -> ServerKind {
    match c {
        Client::Photos(_) => ServerKind::Immich,
        Client::Music(_) => ServerKind::Music,
    }
}

pub(super) fn client(g: &Given) -> Client {
    match g.kind {
        ServerKind::Immich => Client::Photos(Immich::new(&g.at, &g.key).trusting(g.trusted)),
        ServerKind::Music => {
            Client::Music(Subsonic::new(&g.at, &g.user, &g.key).trusting(g.trusted))
        }
    }
}

/// What the keyring lists the key under: the server and its user, by Nyra's number for them alone. One of them
/// has one key there, however its address was written, so replacing it or letting it go leaves none behind.
pub(super) fn account(kind: ServerKind, source: &Source) -> String {
    let kind = match kind {
        ServerKind::Immich => "Immich",
        ServerKind::Music => "Music",
    };
    format!("{kind} {}", remote::hex(source))
}

/// Immich as the library's sync knows a server (the library itself has no way to the network).
struct Album<'a>(&'a Immich, Source);

impl Photos for Album<'_> {
    type Fault = Fault;

    fn page(&self, page: u32, since: Option<i64>) -> Result<Page, Fault> {
        self.0.page(page, since)
    }

    fn months(&self) -> Result<Vec<(String, u64)>, Fault> {
        self.0.months()
    }

    fn month(&self, month: &str) -> Result<Vec<ItemId>, Fault> {
        self.0.month(month)
    }

    fn stale(&self, items: &[ItemId]) {
        for &item in items {
            open::stale(&Remote {
                source: self.1,
                item,
            });
        }
    }
}

/// The same for a music server.
struct Records<'a>(&'a Subsonic);

impl songs::Server for Records<'_> {
    type Fault = Fault;

    fn state(&self) -> Result<Option<(String, u64)>, Fault> {
        let scan = self.0.scan()?;
        Ok(scan.map(|s| (format!("{} {}", s.at, s.songs), s.songs)))
    }

    fn songs(&self, from: u32) -> Result<Vec<Song>, Fault> {
        self.0.songs(from)
    }

    fn hearts(&self) -> Result<Vec<ItemId>, Fault> {
        Ok(self.0.favorites()?.iter().map(|s| s.item).collect())
    }

    fn playlists(&self) -> Result<Vec<songs::Playlist>, Fault> {
        let one = |p: lucidra_sources::subsonic::Playlist| songs::Playlist {
            stamp: p.stamp(),
            id: p.id,
            name: p.name,
            songs: None,
        };
        Ok(self.0.playlists()?.into_iter().map(one).collect())
    }

    fn playlist(&self, id: &str) -> Result<Option<Vec<ItemId>>, Fault> {
        match self.0.playlist(id) {
            Err(Fault::Gone) => Ok(None),
            songs => songs.map(Some),
        }
    }
}

pub(super) fn sync(
    server: &Client,
    ask: &super::job::Ask,
    home: &super::job::Home,
) -> Result<Synced, Stopped> {
    let source = ask.source;
    let step = &mut |step| {
        STEPS.send(Msg::Step(source, step));
        !ask.stop.load(Ordering::Relaxed)
    };
    let (data, cache, shelf) = (&home.data, &home.cache, &home.shelf);
    let (hearts, shown) = (ask.hearts, ask.shown);
    match server {
        Client::Photos(c) => Sync {
            server: &Album(c, source),
            source,
            data,
            cache,
            shelf,
            hearts,
            shown,
        }
        .run(step),
        Client::Music(c) => songs::Sync {
            server: &Records(c),
            source,
            data,
            cache,
            shelf,
            hearts,
            shown,
        }
        .run(step),
    }
}
