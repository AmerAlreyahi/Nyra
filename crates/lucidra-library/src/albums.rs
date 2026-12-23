// SPDX-License-Identifier: GPL-3.0-or-later
//! The Music page's groupings (docs/specs/music-views.md AC-MV-2..4, AC-MV-6): the albums, the
//! artists and the songs' sort orders, made once per catalog from its songs by one pass each.
//! Pure and `Send`: the app runs [`MusicIndex::of`] on a worker thread and hands the result to
//! the UI as an `Arc` (the UI never groups).
//!
//! An album is the songs that share an album tag in one folder (a folder holding two albums, or
//! an album split over folders, is as many albums); a song with no album tag is grouped by its
//! folder. ponytail: the catalog has no album-artist tag, so an album's artist is the one its
//! songs share, else "various"; group by album artist once the scanner reads that tag.
use std::collections::HashMap;

use lucidra_media::image::natural;

use crate::catalog::Catalog;

/// An album.
#[derive(Debug, Clone, PartialEq)]
pub struct Album {
    /// The album tag, else its folder's name (empty: neither: the view says "Unknown album").
    pub name: Box<str>,
    /// The artist all its songs share (`None`: they differ, or none is tagged).
    pub artist: Option<Box<str>>,
    /// Its songs have different artists.
    pub various: bool,
    /// Its songs (indices into `Catalog::songs`, in the catalog's order: disc, track).
    pub songs: Vec<u32>,
    /// When its newest song was added (the catalog's item date).
    pub added: i64,
}

/// An artist.
#[derive(Debug, Clone, PartialEq)]
pub struct Artist {
    /// Empty: the songs with no artist tag.
    pub name: Box<str>,
    /// How many songs.
    pub songs: u32,
    /// Its first song on its first album (an index into `Catalog::songs`): the artist's picture is
    /// this song's ([`MusicIndex::artist_cover`]).
    pub song: u32,
    /// The albums it has songs on (indices into [`MusicIndex::albums`], in their order).
    pub albums: Vec<u32>,
}

/// A column the song list sorts by.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Order {
    Title,
    Album,
    Time,
}

/// Everything the Music page's views group.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct MusicIndex {
    /// By name (natural order, case ignored).
    pub albums: Vec<Album>,
    /// Album indices, newest first (Recently added).
    pub added: Vec<u32>,
    /// By name.
    pub artists: Vec<Artist>,
    /// Song positions in `Catalog::songs` by title, by album and by length, ascending (the
    /// artist order is the catalog's own).
    pub by_title: Vec<u32>,
    pub by_album: Vec<u32>,
    pub by_time: Vec<u32>,
}

impl MusicIndex {
    /// The groupings of `cat`'s songs.
    pub fn of(cat: &Catalog) -> MusicIndex {
        let (albums, album_of) = albums(cat);
        let added = {
            let mut a: Vec<u32> = (0..albums.len() as u32).collect();
            a.sort_by_key(|&i| std::cmp::Reverse(albums[i as usize].added));
            a
        };
        let artists = artists(cat, &album_of);
        let title = |s: &crate::catalog::Song| match &s.title {
            Some(t) => t.to_lowercase(),
            None => cat.items[s.item as usize]
                .name
                .to_string_lossy()
                .to_lowercase(),
        };
        let mut by_title: Vec<u32> = (0..cat.songs.len() as u32).collect();
        by_title.sort_by_cached_key(|&i| (natural::key(&title(&cat.songs[i as usize])), i));
        // (an album's songs together, then in the catalog's order: the album's own order)
        let mut by_album: Vec<u32> = (0..cat.songs.len() as u32).collect();
        by_album.sort_by_key(|&i| (album_of[i as usize], i));
        let mut by_time: Vec<u32> = (0..cat.songs.len() as u32).collect();
        by_time.sort_by_key(|&i| {
            (
                cat.items[cat.songs[i as usize].item as usize].duration_ms,
                i,
            )
        });
        MusicIndex {
            albums,
            added,
            artists,
            by_title,
            by_album,
            by_time,
        }
    }

    /// The song positions in `order`, ascending.
    pub fn order(&self, order: Order) -> &[u32] {
        match order {
            Order::Title => &self.by_title,
            Order::Album => &self.by_album,
            Order::Time => &self.by_time,
        }
    }

    /// The item (an index into `Catalog::items`) whose picture is album `a`'s cover: its first
    /// song's.
    pub fn cover(&self, cat: &Catalog, a: u32) -> Option<u32> {
        let song = *self.albums.get(a as usize)?.songs.first()?;
        cat.songs.get(song as usize).map(|s| s.item)
    }

    /// The item whose picture is artist `a`'s: that of their first song ([`Self::song_cover`]).
    /// Not simply their first album's: songs without an album tag make one album per folder, so
    /// every artist of a folder got the picture of the folder's first song (owner's library,
    /// 2026-12-23).
    pub fn artist_cover(&self, cat: &Catalog, a: u32) -> Option<u32> {
        let ar = self.artists.get(a as usize)?;
        self.song_cover(cat, *ar.albums.first()?, ar.song)
    }

    /// The item whose picture is `song`'s in a list, on album `a`: the album's cover, or the
    /// song's own when it has no album tag (its "album" is only its folder).
    pub fn song_cover(&self, cat: &Catalog, a: u32, song: u32) -> Option<u32> {
        let s = cat.songs.get(song as usize)?;
        match s.album.as_deref().unwrap_or("").is_empty() {
            true => Some(s.item),
            false => self.cover(cat, a),
        }
    }
}

/// The albums (by name) and each song's album.
fn albums(cat: &Catalog) -> (Vec<Album>, Vec<u32>) {
    let mut made: Vec<Album> = Vec::new();
    let mut of_song = vec![0u32; cat.songs.len()];
    let mut at: HashMap<(String, u32), u32> = HashMap::new();
    for (i, song) in cat.songs.iter().enumerate() {
        let Some(it) = cat.items.get(song.item as usize) else {
            continue;
        };
        let tag = song.album.as_deref().unwrap_or("");
        let key = (tag.to_lowercase(), it.dir);
        let a = *at.entry(key).or_insert_with(|| {
            let name: Box<str> = match tag.is_empty() {
                false => tag.into(),
                true => cat
                    .dirs
                    .get(it.dir as usize)
                    .map(|d| d.name.to_string_lossy().into())
                    .unwrap_or_default(),
            };
            made.push(Album {
                name,
                artist: song.artist.clone(),
                various: false,
                songs: Vec::new(),
                added: i64::MIN,
            });
            made.len() as u32 - 1
        });
        let album = &mut made[a as usize];
        if album.artist != song.artist {
            album.artist = None;
            album.various = true;
        }
        album.songs.push(i as u32);
        album.added = album.added.max(it.date);
        of_song[i] = a;
    }
    // by name: the albums are renumbered, so the songs' album numbers are mapped through
    let mut order: Vec<u32> = (0..made.len() as u32).collect();
    order.sort_by_cached_key(|&a| (natural::key(&made[a as usize].name.to_lowercase()), a));
    let mut place = vec![0u32; made.len()];
    for (new, &old) in order.iter().enumerate() {
        place[old as usize] = new as u32;
    }
    let mut slots: Vec<Option<Album>> = made.into_iter().map(Some).collect();
    let sorted = order
        .iter()
        .filter_map(|&o| slots[o as usize].take())
        .collect();
    for a in &mut of_song {
        *a = place[*a as usize];
    }
    (sorted, of_song)
}

/// The artists (by name) with their song counts and albums.
fn artists(cat: &Catalog, album_of: &[u32]) -> Vec<Artist> {
    let mut at: HashMap<String, usize> = HashMap::new();
    let mut out: Vec<Artist> = Vec::new();
    for (i, song) in cat.songs.iter().enumerate() {
        let name = song.artist.as_deref().unwrap_or("");
        let k = *at.entry(name.to_lowercase()).or_insert_with(|| {
            out.push(Artist {
                name: name.into(),
                songs: 0,
                song: i as u32,
                albums: Vec::new(),
            });
            out.len() - 1
        });
        out[k].songs += 1;
        let a = album_of[i];
        if a < album_of[out[k].song as usize] {
            out[k].song = i as u32;
        }
        if !out[k].albums.contains(&a) {
            out[k].albums.push(a);
        }
    }
    for a in &mut out {
        a.albums.sort_unstable();
    }
    // (the untagged songs' artist last)
    out.sort_by_cached_key(|a| (a.name.is_empty(), natural::key(&a.name.to_lowercase())));
    out
}

#[cfg(test)]
#[path = "albums_tests.rs"]
mod tests;
