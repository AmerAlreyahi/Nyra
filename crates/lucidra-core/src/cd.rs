// SPDX-License-Identifier: GPL-3.0-or-later
//! Audio CDs (docs/specs/audio-cds.md): a disc's table of songs, the path a song of one has in Nyra, its names (the
//! disc's own CD-Text, or those found online and kept in `cds.toml` beside the settings).
//!
//! A song's path is `cdda:/<disc>/<number>`: there is no file at it. `<disc>` is the number MusicBrainz gives the
//! disc's table, so a disc is known again in any drive.
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

const SCHEME: &str = "cdda:";

/// Sound on a disc: 75 sectors a second, of 2352 bytes (16 bits, two channels, 44.1 kHz).
pub const PER_SECOND: u32 = 75;
pub const SECTOR: usize = 2352;
/// The tables count from two seconds before the first song.
pub const LEAD_IN: u32 = 150;
/// What lies between the songs of an "enhanced" disc and its files, in sectors.
const SESSION_GAP: u32 = 11_400;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Track {
    pub number: u8,
    /// Its first sector.
    pub start: u32,
    /// A song (`false`: files for a computer).
    pub audio: bool,
}

/// What is on a disc, as its table says.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Toc {
    pub tracks: Vec<Track>,
    /// Where the last track ends.
    pub end: u32,
}

/// A song on a disc: its number, its first sector, how many.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Song {
    pub number: u8,
    pub start: u32,
    pub sectors: u32,
}

impl Song {
    pub fn secs(&self) -> f64 {
        f64::from(self.sectors) / f64::from(PER_SECOND)
    }
}

impl Toc {
    /// The disc whose table says this. `None`: no song on it, or a table that makes no sense.
    pub fn of(mut tracks: Vec<Track>, mut end: u32) -> Option<Toc> {
        // (an "enhanced" disc's files come after its songs, in a part of their own)
        while let Some(last) = tracks.last()
            && !last.audio
            && tracks.iter().any(|t| t.audio)
        {
            end = last.start.saturating_sub(SESSION_GAP);
            tracks.pop();
        }
        let ends = (tracks.iter().map(|t| t.start).skip(1)).chain([end]);
        let fine = tracks.len() < 100
            && tracks.iter().any(|t| t.audio)
            && tracks.iter().zip(ends).all(|(t, to)| t.start < to)
            && (tracks.windows(2)).all(|t| t[0].number.checked_add(1) == Some(t[1].number));
        fine.then_some(Toc { tracks, end })
    }

    /// The songs, in the disc's order.
    pub fn songs(&self) -> impl Iterator<Item = Song> + '_ {
        let ends = (self.tracks.iter().map(|t| t.start).skip(1)).chain([self.end]);
        (self.tracks.iter().zip(ends))
            .filter(|(t, _)| t.audio)
            .map(|(t, to)| Song {
                number: t.number,
                start: t.start,
                sectors: to - t.start,
            })
    }

    pub fn song(&self, number: u8) -> Option<Song> {
        self.songs().find(|s| s.number == number)
    }

    /// The length of all the songs (s).
    pub fn secs(&self) -> f64 {
        self.songs().map(|s| s.secs()).sum()
    }
}

/// The path of a disc's song.
pub fn path(disc: &str, number: u8) -> PathBuf {
    [SCHEME, disc, &format!("{number:02}")].iter().collect()
}

/// Whether `path` is a song on a disc. No drive is looked at.
pub fn is_cd(path: &Path) -> bool {
    (path.as_os_str().as_encoded_bytes()).starts_with(SCHEME.as_bytes())
}

/// The disc and the number of the song at `path`.
pub fn parse(path: &Path) -> Option<(&str, u8)> {
    let mut parts = path.iter();
    (parts.next()? == SCHEME).then_some(())?;
    let disc = parts.next()?.to_str()?;
    let number = parts.next()?.to_str()?.parse().ok()?;
    parts.next().is_none().then_some((disc, number))
}

/// What a disc, or one of its songs, is called and who plays it; empty: not known.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Name {
    #[serde(skip_serializing_if = "String::is_empty")]
    pub title: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub artist: String,
}

/// A disc's names.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Names {
    pub disc: Name,
    /// By the song's number.
    pub songs: std::collections::BTreeMap<u8, Name>,
}

impl Names {
    /// Nothing that could be shown.
    pub fn is_empty(&self) -> bool {
        self.disc.title.is_empty() && self.songs.values().all(|n| n.title.is_empty())
    }

    fn tidy(&mut self) {
        let line = |t: &mut String| *t = crate::bookmarks::named(t);
        for n in self.songs.values_mut().chain([&mut self.disc]) {
            line(&mut n.title);
            line(&mut n.artist);
        }
        self.songs.retain(|&n, name| {
            (1..100).contains(&n) && !(name.title.is_empty() && name.artist.is_empty())
        });
    }
}

/// A piece of CD-Text: what it is about, the song it begins with, its order, and 12 bytes of text.
const PACK: usize = 18;

/// The names in a disc's CD-Text (the packs as the drive gives them, 18 bytes each): its first language.
// ponytail: Latin letters only. The few discs in Shift-JIS say nothing here, and their songs are found online.
pub fn cd_text(packs: &[u8]) -> Option<Names> {
    let packs = packs.as_chunks::<PACK>().0;
    // (the disc's own word on its letters: the first of the three "size" packs)
    let letters = packs.iter().find(|p| p[0] == 0x8F && p[1] == 0);
    if letters.is_some_and(|p| p[4] > 1) {
        return None;
    }
    let mut names = Names::default();
    for (kind, title) in [(0x80, true), (0x81, false)] {
        let mut text = Vec::new();
        let mut first = None;
        // (bits 4 to 6 of the fourth byte: the language; bit 7: two bytes a letter)
        for p in packs.iter().filter(|p| p[0] == kind && p[3] & 0xF0 == 0) {
            first.get_or_insert(p[1] & 0x7F);
            text.extend_from_slice(&p[4..16]);
        }
        let Some(mut number) = first else { continue };
        let mut before = String::new();
        for part in text.split(|b| *b == 0) {
            let said: String = part.iter().map(|b| char::from(*b)).collect();
            // (a lone tab: as the one before)
            let said = match said.as_str() {
                "\t" => before.clone(),
                _ => said,
            };
            if !said.is_empty() {
                let name = match number {
                    0 => &mut names.disc,
                    n => names.songs.entry(n).or_default(),
                };
                match title {
                    true => name.title = said.clone(),
                    false => name.artist = said.clone(),
                }
            }
            before = said;
            match number {
                99.. => break,
                n => number = n + 1,
            }
        }
    }
    names.tidy();
    (!names.is_empty()).then_some(names)
}

/// The most discs kept.
const MAX_DISCS: usize = 5000;

/// The names found online, by disc: `cds.toml`, the last found first.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Found {
    disc: Vec<Known>,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
struct Known {
    id: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    title: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    artist: String,
    song: Vec<KnownSong>,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
struct KnownSong {
    number: u8,
    #[serde(flatten)]
    name: Name,
}

impl Found {
    /// The file: beside the settings.
    pub fn path() -> Option<PathBuf> {
        crate::settings::config_dir().map(|d| d.join("cds.toml"))
    }

    /// What the file says. One that does not read is put aside as `cds.toml.corrupt`, never written over.
    pub fn load(path: &Path) -> Found {
        let Ok(bytes) = std::fs::read(path) else {
            return Found::default();
        };
        toml::from_str(&String::from_utf8_lossy(&bytes)).unwrap_or_else(|_| {
            let _ = std::fs::rename(path, path.with_extension("toml.corrupt"));
            Found::default()
        })
    }

    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        let body = toml::to_string_pretty(self).map_err(std::io::Error::other)?;
        let head = "# The names of your CDs' songs, as MusicBrainz.org gave them.\n\n";
        crate::settings::write_private(path, &format!("{head}{body}"))
    }

    pub fn of(&self, disc: &str) -> Option<Names> {
        let d = self.disc.iter().find(|d| d.id == disc)?;
        let (title, artist) = (d.title.clone(), d.artist.clone());
        let songs = d.song.iter().map(|s| (s.number, s.name.clone())).collect();
        let disc = Name { title, artist };
        let mut names = Names { disc, songs };
        names.tidy();
        (!names.is_empty()).then_some(names)
    }

    pub fn set(&mut self, disc: &str, mut names: Names) {
        names.tidy();
        self.disc.retain(|d| d.id != disc);
        let one = |(number, name)| KnownSong { number, name };
        self.disc.insert(
            0,
            Known {
                id: disc.into(),
                title: names.disc.title,
                artist: names.disc.artist,
                song: names.songs.into_iter().map(one).collect(),
            },
        );
        self.disc.truncate(MAX_DISCS);
    }
}

#[cfg(test)]
#[path = "cd_tests.rs"]
mod tests;
