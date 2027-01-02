// SPDX-License-Identifier: GPL-3.0-or-later
//! The names of an audio CD's songs, asked of MusicBrainz.org (docs/specs/audio-cds.md): its web service, version 2,
//! by disc ID. No account and no key. What is sent: where each song of the disc begins. Blocking: a worker thread's.
use std::io::Read;

use lucidra_core::cd::{LEAD_IN, Name, Names, PER_SECOND, Toc};
use serde::Deserialize;

/// Where the names are.
pub const AT: &str = "https://musicbrainz.org";
/// Who asks: MusicBrainz wants a program's name, version and page, and nothing of its user.
const ASKS: &str = concat!(
    "Nyra/",
    env!("CARGO_PKG_VERSION"),
    " ( https://github.com/AmerAlreyahi/Nyra )"
);
/// The longest answer read: one of a disc that came out a hundred times is ~2 MB.
const LONGEST: u64 = 16 << 20;
/// How far a song's length may be from the one MusicBrainz has, when it knows another pressing only (ms).
const NEAR: f64 = 5_000.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fault {
    /// No answer, or none that reads.
    Unreachable,
    /// It asks to come back later.
    Busy,
    /// It knows no such disc.
    Unknown,
}

/// Where each track begins, as the tables count.
fn offsets(toc: &Toc) -> impl Iterator<Item = u32> + '_ {
    toc.tracks.iter().map(|t| t.start + LEAD_IN)
}

/// The disc ID of this table: the same in any drive, and nothing of whose the disc is.
pub fn id(toc: &Toc) -> String {
    let number = |t: Option<&lucidra_core::cd::Track>| t.map_or(0, |t| t.number);
    let mut words = format!(
        "{:02X}{:02X}{:08X}",
        number(toc.tracks.first()),
        number(toc.tracks.last()),
        toc.end + LEAD_IN
    );
    // (the table is always 99 long, the songs at their own numbers)
    let mut at = [0; 99];
    for (t, start) in toc.tracks.iter().zip(offsets(toc)) {
        if let Some(slot) = usize::from(t.number)
            .checked_sub(1)
            .and_then(|n| at.get_mut(n))
        {
            *slot = start;
        }
    }
    at.iter().for_each(|a| words += &format!("{a:08X}"));
    // (SHA-1 is how a disc is numbered there; nothing is kept safe with it)
    let sum = ring::digest::digest(&ring::digest::SHA1_FOR_LEGACY_USE_ONLY, words.as_bytes());
    base64(sum.as_ref())
}

/// Base64 in MusicBrainz's letters: none of them means anything in an address.
fn base64(bytes: &[u8]) -> String {
    const LETTERS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789._";
    let mut out = String::new();
    for three in bytes.chunks(3) {
        let n = (0..3).fold(0, |n, i| n << 8 | u32::from(*three.get(i).unwrap_or(&0)));
        for i in 0..4 {
            out.push(match i <= three.len() {
                true => LETTERS[(n >> (18 - 6 * i)) as usize & 63].into(),
                false => '-',
            });
        }
    }
    out
}

/// Asks the service at `base` ([`AT`]) what the disc and its songs are called.
pub fn find(base: &str, toc: &Toc) -> Result<Names, Fault> {
    let id = id(toc);
    let (first, last) = (toc.tracks.first(), toc.tracks.last());
    let (Some(first), Some(last)) = (first, last) else {
        return Err(Fault::Unknown);
    };
    let mut table = format!("{}+{}+{}", first.number, last.number, toc.end + LEAD_IN);
    offsets(toc).for_each(|o| table += &format!("+{o}"));
    let at = format!(
        "{base}/ws/2/discid/{id}?toc={table}&inc=recordings+artist-credits&cdstubs=no&fmt=json"
    );
    let asked = crate::web::agent()
        .get(&at)
        .header("User-Agent", ASKS)
        .call();
    let mut answer = asked.map_err(|_| Fault::Unreachable)?;
    match answer.status().as_u16() {
        200 => {}
        404 | 400 => return Err(Fault::Unknown),
        429 | 503 => return Err(Fault::Busy),
        _ => return Err(Fault::Unreachable),
    }
    let mut text = Vec::new();
    let mut body = answer.body_mut().as_reader().take(LONGEST);
    (body.read_to_end(&mut text)).map_err(|_| Fault::Unreachable)?;
    let answer: Answer = serde_json::from_slice(&text).map_err(|_| Fault::Unreachable)?;
    names(answer, &id, toc).ok_or(Fault::Unknown)
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct Answer {
    releases: Vec<Release>,
}

#[derive(Deserialize, Default)]
#[serde(default, rename_all = "kebab-case")]
struct Release {
    title: String,
    artist_credit: Vec<Credit>,
    media: Vec<Medium>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct Credit {
    name: String,
    joinphrase: String,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct Medium {
    title: String,
    position: u32,
    discs: Vec<Disc>,
    tracks: Vec<Song>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct Disc {
    id: String,
}

#[derive(Deserialize, Default)]
#[serde(default, rename_all = "kebab-case")]
struct Song {
    position: u32,
    title: String,
    /// (ms; not always known)
    length: Option<f64>,
    artist_credit: Vec<Credit>,
}

/// "Mira Sol feat. Idris Vane".
fn artist(credit: &[Credit]) -> String {
    (credit.iter().flat_map(|c| [&*c.name, &*c.joinphrase])).collect()
}

/// The names in the answer: of the release that has this very disc, or of one whose songs are as long.
fn names(answer: Answer, id: &str, toc: &Toc) -> Option<Names> {
    let all = || (answer.releases.iter()).flat_map(|r| r.media.iter().map(move |m| (r, m)));
    let alike = |m: &Medium| {
        m.tracks.len() == toc.songs().count()
            && toc.songs().zip(&m.tracks).all(|(s, t)| {
                let ms = f64::from(s.sectors) * 1000.0 / f64::from(PER_SECOND);
                t.length.is_none_or(|l| (l - ms).abs() < NEAR)
            })
    };
    let (release, disc) = all()
        .find(|(_, m)| m.discs.iter().any(|d| d.id == id))
        .or_else(|| all().find(|(_, m)| alike(m)))?;
    // (of an album on several discs: which one this is)
    let several = release.media.len() > 1;
    let title = match (&*disc.title, disc.position) {
        ("", n) if several && n > 0 => format!("{} ({n})", release.title),
        ("", _) => release.title.clone(),
        (own, _) => format!("{}: {own}", release.title),
    };
    let first = toc.tracks.first().map_or(1, |t| u32::from(t.number));
    let songs = disc.tracks.iter().filter_map(|t| {
        // (they are counted from 1 there, whatever number the disc begins with)
        let number = u8::try_from((t.position.checked_sub(1)?).checked_add(first)?).ok()?;
        let (title, artist) = (t.title.clone(), artist(&t.artist_credit));
        Some((number, Name { title, artist }))
    });
    let names = Names {
        disc: Name {
            title,
            artist: artist(&release.artist_credit),
        },
        songs: songs.collect(),
    };
    (!names.is_empty()).then_some(names)
}

#[cfg(test)]
#[path = "cd_names_tests.rs"]
mod tests;
