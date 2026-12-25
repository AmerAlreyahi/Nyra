// SPDX-License-Identifier: GPL-3.0-or-later
//! The playing film's folder as a list (docs/specs/next-video.md AC-NV-1, AC-NV-4): its videos in
//! the library's order (newest first, as the folder shows them), made from the catalog when a
//! film is opened. A film the library does not hold has a list of nothing: no previous or next.
use std::path::{Path, PathBuf};

use lucidra_library::ident::Id;
use lucidra_library::{Catalog, Kind};

/// One film of the list.
#[derive(Debug, Clone, PartialEq)]
pub struct Entry {
    pub path: PathBuf,
    /// Its asset id: the library's thumbnail is kept under it.
    pub id: Id,
    /// Its length (s) when the library knows it.
    pub length: Option<f64>,
    /// Its picture's height (px), 0 when unknown (the quality in "2:04:28 · 1080p").
    pub height: u32,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Playlist {
    pub entries: Vec<Entry>,
    /// The playing film's place in `entries`.
    pub at: Option<usize>,
}

impl Playlist {
    /// The videos of `path`'s folder, with `path` marked.
    // ponytail: only films the library holds have neighbours; a film opened from outside the
    // library plays alone (no previous / next) until the folder is listed from the disk.
    pub fn of(cat: &Catalog, path: &Path) -> Playlist {
        let Some(item) = cat.find(path) else {
            return Playlist::default();
        };
        let dir = &cat.dirs[cat.items[item as usize].dir as usize];
        let entries: Vec<Entry> = dir
            .items
            .iter()
            .copied()
            .filter(|&i| cat.items[i as usize].kind == Kind::Video)
            .filter_map(|i| {
                let it = &cat.items[i as usize];
                Some(Entry {
                    path: cat.path(i)?,
                    id: it.id,
                    length: (it.duration_ms > 0).then(|| f64::from(it.duration_ms) / 1000.0),
                    height: it.height,
                })
            })
            .collect();
        let at = entries.iter().position(|e| e.path == path);
        Playlist { entries, at }
    }

    /// The film before the playing one (`None` at the start: no repeat, AC-NV-1).
    pub fn previous(&self) -> Option<&Entry> {
        self.entries.get(self.at?.checked_sub(1)?)
    }

    /// The film after the playing one (`None` at the end).
    pub fn next(&self) -> Option<&Entry> {
        self.entries.get(self.at? + 1)
    }

    /// The previous or the next film.
    pub fn step(&self, forward: bool) -> Option<&Entry> {
        match forward {
            true => self.next(),
            false => self.previous(),
        }
    }

    /// The films of a playlist file, in its order (AC-PF-10); what the library knows of each.
    pub fn listed(cat: Option<&Catalog>, paths: Vec<PathBuf>) -> Playlist {
        let entries: Vec<Entry> = paths
            .into_iter()
            .map(|path| {
                let it = cat.and_then(|c| c.find(&path).map(|i| &c.items[i as usize]));
                Entry {
                    id: it.map_or([0; 32], |it| it.id),
                    length: it
                        .filter(|it| it.duration_ms > 0)
                        .map(|it| f64::from(it.duration_ms) / 1000.0),
                    height: it.map_or(0, |it| it.height),
                    path,
                }
            })
            .collect();
        let at = (!entries.is_empty()).then_some(0);
        Playlist { entries, at }
    }

    /// `path` plays now (listed twice: the place nearest after the last one's).
    pub fn follow(&mut self, path: &Path) {
        let from = self.at.unwrap_or(0);
        let places = || (self.entries.iter().enumerate()).filter(|(_, e)| e.path == path);
        let next = places().map(|(i, _)| i).find(|i| *i >= from);
        self.at = next.or_else(|| places().map(|(i, _)| i).next_back());
    }

    /// No film is listed (the playing one is not in the library).
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

/// A film's name without its extension (the title everywhere: the card, the list).
pub fn title_of(path: &Path) -> String {
    if lucidra_core::tube::of(path).is_some() {
        return super::page::title(path).unwrap_or_else(|| "YouTube".into());
    }
    if lucidra_core::film::is_link(path) {
        return lucidra_core::film::link_name(&path.to_string_lossy());
    }
    path.file_stem()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// "1080p" for a picture this high; `None` when its height is unknown. Four thousand and more
/// say "4K" (the frame's height alone: no width at hand for a cropped one).
pub fn quality(height: u32) -> Option<String> {
    match height {
        0 => None,
        2160.. => Some("4K".into()),
        h => Some(format!("{h}p")),
    }
}

#[cfg(test)]
#[path = "playlist_tests.rs"]
mod tests;
