// SPDX-License-Identifier: GPL-3.0-or-later
//! The audio CDs seen since Nyra started, for the threads that play and draw their songs (docs/specs/audio-cds.md): a
//! song is a path ([`lucidra_core::cd::path`]), and what it names is found here. Nothing holds a drive open but the
//! song that is read.
use std::collections::HashMap;
use std::io::{self, Read};
use std::path::Path;
use std::sync::{Arc, LazyLock, RwLock};

use lucidra_core::cd::{self, Found, Names, Song, Toc};
use lucidra_platform::cd::{self as drives, Cd, Reads, Wav};
use lucidra_player::Pieces;
use lucidra_player::tags::{Art, Tags};
use lucidra_sources::cd_names;

use crate::i18n::{self, Strings};

/// What [`song`]'s words begin with when the disc is not in the drive, and when the drive can't read it.
pub const GONE: &str = "cd gone: ";
pub const UNREAD: &str = "cd unread: ";

/// The picture every CD has: one of Nyra's own.
pub const COVER: &[u8] = include_bytes!("../assets/audio-cd.jpg");

/// A CD and the drive it is in.
#[derive(Clone)]
pub struct CdIn {
    pub id: String,
    pub toc: Toc,
    pub names: Names,
    drive: Arc<dyn Cd>,
}

impl std::fmt::Debug for CdIn {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "CdIn({}, {} songs)", self.id, self.toc.songs().count())
    }
}

impl CdIn {
    /// The disc `toc` in `drive`: with the names found for it before, else those printed on it.
    pub fn new(drive: Arc<dyn Cd>, toc: Toc, found: &Found) -> CdIn {
        let id = cd_names::id(&toc);
        let text = || cd::cd_text(&drive.open().ok()?.text()?);
        let names = found.of(&id).or_else(text).unwrap_or_default();
        CdIn {
            id,
            toc,
            names,
            drive,
        }
    }

    pub fn title<'a>(&'a self, s: &'a Strings) -> &'a str {
        match self.names.disc.title.is_empty() {
            true => s.cd_kind,
            false => &self.names.disc.title,
        }
    }

    pub fn artist(&self) -> Option<&str> {
        Some(self.names.disc.artist.as_str()).filter(|a| !a.is_empty())
    }

    pub fn song_title(&self, n: u8, s: &Strings) -> String {
        match self.names.songs.get(&n).filter(|x| !x.title.is_empty()) {
            Some(name) => name.title.clone(),
            None => i18n::fmt(s.cd_track, &[&n]),
        }
    }

    /// Its songs from number `from` on, as the player takes them.
    pub fn paths(&self, from: u8) -> Vec<std::path::PathBuf> {
        let songs = self.toc.songs().filter(|x| x.number >= from);
        songs.map(|x| cd::path(&self.id, x.number)).collect()
    }

    pub fn eject(&self) -> io::Result<()> {
        self.drive.eject()
    }

    /// Opens the drive, if this disc is still in it (or in another one by now).
    fn open(&self) -> io::Result<Arc<dyn Reads>> {
        let same = |d: &dyn Cd| {
            let reads = d.open().ok()?;
            (reads.toc().ok()??.songs().eq(self.toc.songs())).then_some(reads)
        };
        let moved = || {
            let all = drives::look().into_iter();
            all.filter_map(|(d, _)| same(&d)).next()
        };
        same(&*self.drive)
            .or_else(moved)
            .ok_or_else(|| io::ErrorKind::NotFound.into())
    }
}

/// Every disc seen, by its id: a song that waits in the queue keeps its words when its disc is out.
static SEEN: LazyLock<RwLock<HashMap<String, Arc<CdIn>>>> = LazyLock::new(RwLock::default);
/// The language's words for what has no name of its own (the app's language belongs to the UI thread).
static WORDS: RwLock<Option<&'static Strings>> = RwLock::new(None);

/// Keeps `disc` for [`song`] and [`tags`] (the UI thread's, whose words the songs without a name take).
pub fn keep(disc: &Arc<CdIn>) {
    *WORDS.write().unwrap_or_else(|e| e.into_inner()) = Some(i18n::s());
    let mut seen = SEEN.write().unwrap_or_else(|e| e.into_inner());
    seen.insert(disc.id.clone(), disc.clone());
}

/// The disc `id`, if it was ever in.
pub fn disc(id: &str) -> Option<Arc<CdIn>> {
    SEEN.read()
        .unwrap_or_else(|e| e.into_inner())
        .get(id)
        .cloned()
}

fn find(path: &Path) -> Option<(Arc<CdIn>, u8)> {
    let (id, n) = cd::parse(path)?;
    Some((disc(id)?, n))
}

/// A song as a file of the engine's. It opens the drive only while it is read: one that waits in the engine keeps no
/// disc in.
#[derive(Debug)]
struct Plays {
    disc: Arc<CdIn>,
    song: Song,
    size: u64,
}

/// What a read answers when there is nothing to read from.
struct Fails(Option<io::Error>);

impl Read for Fails {
    fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
        Err(self
            .0
            .take()
            .unwrap_or_else(|| io::ErrorKind::NotFound.into()))
    }
}

impl Pieces for Plays {
    fn size(&self) -> u64 {
        self.size
    }

    fn read_from(&self, at: u64) -> Box<dyn Read + Send> {
        match self.disc.open().and_then(|d| Wav::new(d, self.song)) {
            Ok(wav) => Box::new(wav.read_from(at)),
            Err(e) => Box::new(Fails(Some(e))),
        }
    }
}

/// The song at `path` (the song engine asks, on its own thread).
pub fn song(path: &Path) -> Result<Arc<dyn Pieces>, String> {
    let (disc, n) = find(path).ok_or(format!("{GONE}never seen"))?;
    let song = disc.toc.song(n).ok_or(format!("{UNREAD}no song {n}"))?;
    let reads = disc.open().map_err(|e| format!("{GONE}{e}"))?;
    let wav = Wav::new(reads, song).map_err(|e| format!("{UNREAD}{e}"))?;
    let size = wav.size();
    Ok(Arc::new(Plays { disc, song, size }))
}

/// What the player shows of the CD's song at `path`.
pub fn tags(path: &Path) -> Tags {
    let Some((disc, n)) = find(path) else {
        return Tags::default();
    };
    let words = *WORDS.read().unwrap_or_else(|e| e.into_inner());
    let s = words.unwrap_or_else(i18n::s);
    let own = disc.names.songs.get(&n).map(|x| x.artist.as_str());
    let artist = own.filter(|a| !a.is_empty()).or(disc.artist());
    Tags {
        title: Some(disc.song_title(n, s)),
        artist: artist.map(String::from),
        album: Some(disc.title(s).to_string()),
        track: Some(n.into()),
        seconds: disc.toc.song(n).map(|x| x.secs()),
        art: Some(Art::Embedded(path.into())),
        ..Tags::default()
    }
}

#[cfg(test)]
#[path = "../tests/common/cd.rs"]
pub(crate) mod fake;
#[cfg(test)]
#[path = "cds_tests.rs"]
mod tests;
