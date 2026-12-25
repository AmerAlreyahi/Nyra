// SPDX-License-Identifier: GPL-3.0-or-later
//! Items that live on a server (ADR 0031). Such an item has a path like every other, but no file at it:
//! `immich:/<source>/<year>/<month>/<item>/<file name>`, the two in 32 hex digits; a music server's song
//! `subsonic:/<source>/<artist>/<album>/<item>/<file name>`. [`parse`] is the one
//! test for it; whatever opens a file asks it first (`lucidra_sources::local`).
use std::path::{Path, PathBuf};

const PHOTOS: &str = "immich:";
const MUSIC: &str = "subsonic:";

/// A connected server (and user) as 16 bytes; an item's number on it.
pub type Source = [u8; 16];
pub type ItemId = [u8; 16];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Remote {
    pub source: Source,
    pub item: ItemId,
}

impl Remote {
    /// Its id in the library: the source, then the item.
    pub fn id(&self) -> [u8; 32] {
        let mut id = [0; 32];
        id[..16].copy_from_slice(&self.source);
        id[16..].copy_from_slice(&self.item);
        id
    }
}

/// A photo or a film on the server.
#[derive(Debug, Clone, PartialEq)]
pub struct Asset {
    pub item: ItemId,
    pub video: bool,
    /// A Live Photo: a film goes with it.
    pub live: bool,
    pub name: String,
    pub size: u64,
    pub width: u32,
    pub height: u32,
    /// When it was taken, by the clock on the wall there (seconds).
    pub taken: i64,
    /// When it changed on the server (ms).
    pub changed: i64,
    pub duration_ms: Option<u64>,
    pub favorite: bool,
    pub camera: Option<String>,
    pub lens: Option<String>,
    /// Its bytes' checksum: a new one is a new picture.
    pub checksum: String,
}

/// A song on a music server.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Song {
    /// Its number in Nyra: made of `id`.
    pub item: ItemId,
    /// The server's own word for it.
    pub id: String,
    pub title: String,
    pub artist: Option<String>,
    pub album: Option<String>,
    pub genre: Option<String>,
    pub track: Option<u32>,
    pub disc: Option<u32>,
    pub year: Option<u32>,
    /// Seconds.
    pub seconds: Option<u32>,
    pub size: u64,
    /// The file's ending: `mp3`.
    pub ending: String,
    /// The server's word for its picture.
    pub cover: Option<String>,
    /// When the server got it (ms).
    pub added: Option<i64>,
    pub favorite: bool,
}

/// One answer to "what is there?".
#[derive(Debug, Clone, PartialEq)]
pub struct Page {
    pub assets: Vec<Asset>,
    pub next: Option<u32>,
}

/// Days since 1970 as a date (Howard Hinnant's `civil_from_days`).
pub fn civil(day: i64) -> (i64, u32, u32) {
    let z = day + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (
        yoe + era * 400 + i64::from(m <= 2),
        m as u32,
        (doy - (153 * mp + 2) / 5 + 1) as u32,
    )
}

pub fn hex(id: &[u8; 16]) -> String {
    id.iter().map(|b| format!("{b:02x}")).collect()
}

/// 32 hex digits, or a UUID's 36 characters.
pub fn unhex(s: &str) -> Option<[u8; 16]> {
    let digits: Vec<u8> = match s.len() {
        32 => s.bytes().collect(),
        36 => s.bytes().filter(|b| *b != b'-').collect(),
        _ => return None,
    };
    let nib = |b: u8| char::from(b).to_digit(16).map(|d| d as u8);
    let mut out = [0; 16];
    if digits.len() != 32 {
        return None;
    }
    for (o, pair) in out.iter_mut().zip(digits.as_chunks::<2>().0) {
        *o = nib(pair[0])? << 4 | nib(pair[1])?;
    }
    Some(out)
}

/// The folder a photo server's items are in.
pub fn root(source: &Source) -> PathBuf {
    [PHOTOS, &hex(source)].iter().collect()
}

/// The folder a music server's songs are in.
pub fn music_root(source: &Source) -> PathBuf {
    [MUSIC, &hex(source)].iter().collect()
}

fn is_scheme(part: &std::ffi::OsStr) -> bool {
    part == PHOTOS || part == MUSIC
}

/// The item's path under its [`root`]. `name` is the server's word: whatever could lead elsewhere is taken
/// out of it.
pub fn rel(year: i64, month: u32, item: &ItemId, name: &str) -> PathBuf {
    [
        &format!("{year:04}"),
        &format!("{month:02}"),
        &hex(item),
        &plain(name, "item"),
    ]
    .iter()
    .collect()
}

/// A song's path under its [`music_root`].
pub fn song_rel(artist: &str, album: &str, item: &ItemId, name: &str) -> PathBuf {
    [
        &plain(artist, "-"),
        &plain(album, "-"),
        &hex(item),
        &plain(name, "item"),
    ]
    .iter()
    .collect()
}

/// A server's word as the name of one file or folder (`none`: there is nothing in it).
fn plain(name: &str, none: &str) -> String {
    let name: String = name
        .chars()
        .map(|c| match c {
            '/' | '\\' | ':' | '\0'..='\x1f' => '_',
            c => c,
        })
        .collect();
    match name.trim().trim_matches('.') {
        "" => none.into(),
        _ => name.trim().into(),
    }
}

/// The server whose folder `path` is, or is in.
pub fn source_of(path: &Path) -> Option<Source> {
    let mut parts = path.iter();
    is_scheme(parts.next()?).then_some(())?;
    unhex(parts.next()?.to_str()?)
}

/// Whether `path` is (in) a server's folder. No file is looked at.
pub fn is_remote(path: &Path) -> bool {
    let path = path.as_os_str().as_encoded_bytes();
    path.starts_with(PHOTOS.as_bytes()) || path.starts_with(MUSIC.as_bytes())
}

/// The server item at `path`.
pub fn parse(path: &Path) -> Option<Remote> {
    if !is_remote(path) {
        return None;
    }
    let mut parts = path.iter();
    is_scheme(parts.next()?).then_some(())?;
    let source = unhex(parts.next()?.to_str()?)?;
    let item = unhex(parts.nth(2)?.to_str()?)?;
    parts.next()?;
    Some(Remote { source, item })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ac_imm_a_path_says_its_server_and_item() {
        let (source, item) = ([0xab; 16], [7; 16]);
        let path = root(&source).join(rel(2026, 3, &item, "a b.jpg"));
        assert_eq!(parse(&path), Some(Remote { source, item }));
        assert!(is_remote(&root(&source)) && parse(&root(&source)).is_none());
        assert_eq!(
            (source_of(&path), source_of(&root(&source))),
            (Some(source), Some(source))
        );
        assert_eq!(source_of(Path::new("/home/a")), None);
        assert_eq!(path.file_name().unwrap(), "a b.jpg");
        for local in [
            "/home/a/immich:/x.jpg",
            "C:\\a.jpg",
            "immich.jpg",
            "a/immich:/b",
        ] {
            assert!(!is_remote(Path::new(local)), "{local}");
        }
    }

    #[test]
    fn ac_imm_a_servers_name_never_leaves_its_folder() {
        let item = [7; 16];
        for bad in [
            "../../etc/passwd",
            "..",
            "",
            "C:\\x",
            "/abs",
            "a\0b",
            "...",
            " . ",
        ] {
            let rel = rel(2026, 1, &item, bad);
            assert_eq!(rel.iter().count(), 4, "{bad}: {rel:?}");
            assert!(rel.iter().all(|p| p != "..") && !rel.has_root(), "{rel:?}");
            assert!(parse(&root(&[1; 16]).join(&rel)).is_some(), "{rel:?}");
        }
    }

    #[test]
    fn ac_sub_a_songs_path_is_a_servers_too() {
        let (source, item) = ([0xab; 16], [7; 16]);
        for artist in ["AC/DC", "..", "", "C:\\x"] {
            let path = music_root(&source).join(song_rel(artist, "a/../b", &item, "01 x.mp3"));
            assert_eq!(parse(&path), Some(Remote { source, item }), "{path:?}");
            assert_eq!((path.iter().count(), source_of(&path)), (6, Some(source)));
        }
    }

    #[test]
    fn ac_imm_uuids_read_both_ways() {
        let id = unhex("cd696c63-1152-40ac-bec3-b3b127a318c7").unwrap();
        assert_eq!(hex(&id), "cd696c63115240acbec3b3b127a318c7");
        assert_eq!(unhex(&hex(&id)), Some(id));
        for bad in ["", "zz696c63115240acbec3b3b127a318c7", "cd696c63-1152"] {
            assert_eq!(unhex(bad), None);
        }
    }
}
