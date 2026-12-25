// SPDX-License-Identifier: GPL-3.0-or-later
//! Which songs a [`Filter`] lets through (AC-MF-1, AC-MF-2, AC-MF-4): a pure function of the filter
//! and the catalog, so the Songs, Covers and Artists views share it and a worker can run it.
//! Text compares ignoring case (Arabic has none: it compares as written); a song without a tag
//! has no value for that field and fails a pick on it, but passes when the field is not picked.
use std::collections::HashSet;
use std::path::Path;

use lucidra_library::Catalog;
use lucidra_library::catalog::Song;

use super::years::Span;
use super::{Facet, Field, Filter};

/// A filter made ready to test songs: its picks lower-cased and its folders resolved once.
pub(super) struct Compiled {
    words: Vec<String>,
    artists: Vec<String>,
    albums: Vec<String>,
    genres: Vec<String>,
    years: Vec<Span>,
    formats: Vec<String>,
    /// The folders (indexes into `Catalog::dirs`) the picked folder labels name.
    dirs: Option<HashSet<u32>>,
    /// The items of the picked playlists' songs.
    listed: Option<HashSet<u32>>,
    hearts: bool,
    from: crate::origin::Keep,
}

impl Compiled {
    pub(super) fn new(f: &Filter, cat: &Catalog) -> Compiled {
        let lower = |field| f.of(field).map(str::to_lowercase).collect::<Vec<_>>();
        let picked = f
            .of(Field::Folder)
            .map(str::to_lowercase)
            .collect::<Vec<_>>();
        Compiled {
            words: f.words.split_whitespace().map(str::to_lowercase).collect(),
            artists: lower(Field::Artist),
            albums: lower(Field::Album),
            genres: lower(Field::Genre),
            years: f.of(Field::Year).filter_map(Span::parse).collect(),
            formats: lower(Field::Format),
            dirs: (!picked.is_empty()).then(|| {
                (0..cat.dirs.len() as u32)
                    .filter(|&d| picked.contains(&dir_label(cat, d).to_lowercase()))
                    .collect()
            }),
            listed: (f.of(Field::Playlist).next().is_some())
                .then(|| listed(f, cat).map(|i| cat.songs[i as usize].item).collect()),
            hearts: f.hearts,
            from: f.origin.keep(cat),
        }
        .with_unparsable_years(f)
    }

    /// A year pick that is no year matches nothing (not everything).
    fn with_unparsable_years(mut self, f: &Filter) -> Compiled {
        if f.of(Field::Year).any(|y| Span::parse(y).is_none()) && self.years.is_empty() {
            // (an impossible span: the pick exists and nothing is in it)
            self.years.push(Span { from: 1, to: 0 });
        }
        self
    }

    pub(super) fn passes(&self, cat: &Catalog, s: &Song) -> bool {
        let Some(it) = cat.items.get(s.item as usize) else {
            return false;
        };
        let text = |t: &Option<Box<str>>, picks: &[String]| {
            picks.is_empty()
                || t.as_deref()
                    .is_some_and(|t| picks.iter().any(|p| same(t, p)))
        };
        (!self.hearts || it.favorite)
            && self.from.has(cat, s.item)
            && text(&s.artist, &self.artists)
            && text(&s.album, &self.albums)
            && text(&s.genre, &self.genres)
            && (self.years.is_empty() || self.years.iter().any(|y| y.has(s.year)))
            && self.dirs.as_ref().is_none_or(|d| d.contains(&it.dir))
            && self.listed.as_ref().is_none_or(|l| l.contains(&s.item))
            && (self.formats.is_empty() || {
                let ext = format_of(&it.name);
                self.formats
                    .iter()
                    .any(|f| ext.is_some_and(|e| e.eq_ignore_ascii_case(f)))
            })
            && (self.words.is_empty() || {
                let name = it.name.to_string_lossy();
                let hay = [
                    s.title.as_deref(),
                    s.artist.as_deref(),
                    s.album.as_deref(),
                    Some(&*name),
                ];
                self.words
                    .iter()
                    .all(|w| hay.iter().flatten().any(|h| contains(h, w)))
            })
    }
}

/// The songs of the picked playlists, one playlist after the other, each in its own order.
fn listed(f: &Filter, cat: &Catalog) -> impl Iterator<Item = u32> {
    let picked: Vec<String> = f.of(Field::Playlist).map(str::to_lowercase).collect();
    (picked.into_iter()).flat_map(|name| {
        let of_it = (cat.playlists.iter()).filter(move |p| same(&p.name, &name));
        of_it.flat_map(|p| p.songs.iter().copied())
    })
}

/// The songs of `cat` the filter lets through, as indexes into `cat.songs` in the catalog's order
/// (artist, album, track): what every Music view calls.
pub fn apply(f: &Filter, cat: &Catalog) -> Vec<u32> {
    let c = Compiled::new(f, cat);
    (0..cat.songs.len() as u32)
        .filter(|&i| c.passes(cat, &cat.songs[i as usize]))
        .collect()
}

/// What the worker answers: the songs and, for the open chip (or the typed token's field), the
/// values with their counts under the other filters.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Answer {
    pub hits: Vec<u32>,
    /// The same songs in the picked playlists' order (none: no playlist is picked).
    pub order: Option<Vec<u32>>,
    pub facet: Option<Facet>,
    /// How long it took (ms): the numbers in docs/perf.md.
    pub millis: f32,
}

/// The worker's job: [`apply`] and, if asked, the checklist of `want`.
pub fn run(f: &Filter, cat: &Catalog, want: Option<Field>) -> Answer {
    let t = std::time::Instant::now();
    let hits = apply(f, cat);
    let order = f.of(Field::Playlist).next().is_some().then(|| {
        let mut left: HashSet<u32> = hits.iter().copied().collect();
        listed(f, cat).filter(|i| left.remove(i)).collect()
    });
    let facet = want.map(|field| super::facet(f, cat, field));
    Answer {
        hits,
        order,
        facet,
        millis: t.elapsed().as_secs_f32() * 1000.0,
    }
}

/// The songs a view shows: all of the catalog's, or the filter's last answer (item numbers are
/// the catalog's own; one that a newer catalog left behind is skipped).
#[derive(Debug, Clone, Copy)]
pub struct Shown<'a> {
    hits: Option<&'a [u32]>,
    all: usize,
}

impl<'a> Shown<'a> {
    pub fn new(hits: Option<&'a [u32]>, songs: usize) -> Shown<'a> {
        Shown { hits, all: songs }
    }

    pub fn len(&self) -> usize {
        self.hits.map_or(self.all, <[u32]>::len)
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// The song at row `k`: its index in `Catalog::songs`.
    pub fn song(&self, k: usize) -> Option<usize> {
        let at = match self.hits {
            Some(h) => *h.get(k)? as usize,
            None => k,
        };
        (at < self.all).then_some(at)
    }

    /// The row a song (an index in `Catalog::songs`) is at.
    pub fn row_of(&self, song: usize) -> Option<usize> {
        match self.hits {
            Some(h) => h.binary_search(&(song as u32)).ok(),
            None => (song < self.all).then_some(song),
        }
    }

    /// Whether a filter is on (the list may be shorter than the library's).
    pub fn filtered(&self) -> bool {
        self.hits.is_some()
    }
}

/// `text` equals the lower-case `pick`, ignoring case.
pub(super) fn same(text: &str, lowered: &str) -> bool {
    match text.is_ascii() && lowered.is_ascii() {
        true => text.eq_ignore_ascii_case(lowered),
        false => text.to_lowercase() == lowered,
    }
}

/// `hay` has the lower-case `word` in it, ignoring case (no allocation for plain ASCII).
fn contains(hay: &str, word: &str) -> bool {
    match hay.is_ascii() && word.is_ascii() {
        true => hay
            .as_bytes()
            .windows(word.len())
            .any(|w| w.eq_ignore_ascii_case(word.as_bytes())),
        false => hay.to_lowercase().contains(word),
    }
}

/// A file's format (its extension), if it has one.
pub(super) fn format_of(name: &std::ffi::OsStr) -> Option<&str> {
    Path::new(name)
        .extension()?
        .to_str()
        .filter(|e| !e.is_empty())
}

/// A folder as the Folder chip names it: its path under its library folder (`Artist/Album`), or
/// the library folder's own name for the folder itself.
pub fn dir_label(cat: &Catalog, dir: u32) -> String {
    let mut names = Vec::new();
    let mut at = dir;
    while let Some(d) = cat.dirs.get(at as usize) {
        match d.parent {
            Some(p) => {
                names.push(d.name.to_string_lossy().into_owned());
                at = p;
            }
            None => {
                if names.is_empty() {
                    let root = cat.roots.get(d.root as usize).map(|r| &r.path);
                    return root
                        .and_then(|p| p.file_name())
                        .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
                }
                break;
            }
        }
    }
    names.reverse();
    names.join("/")
}

#[cfg(test)]
#[path = "matching_tests.rs"]
mod tests;
