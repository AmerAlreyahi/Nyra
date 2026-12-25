// SPDX-License-Identifier: GPL-3.0-or-later
//! Playlist files (`.m3u`, `.m3u8`): what one lists, and the Up next list written as one
//! (docs/specs/player-features.md AC-PF-10). Read by Nyra, never by mpv: a link in one is played only when
//! the user asks for it.
use std::path::{Path, PathBuf};

use lucidra_core::film;

pub const EXTENSIONS: &[&str] = &["m3u8", "m3u"];
/// A larger file is no playlist of anyone's.
const MAX_BYTES: u64 = 8 << 20;
const MAX_ENTRIES: usize = 10_000;

pub fn is_playlist(path: &Path) -> bool {
    path.extension()
        .is_some_and(|e| EXTENSIONS.iter().any(|x| e.eq_ignore_ascii_case(x)))
}

/// What the playlist file lists that Nyra can play. Blocking.
pub fn read(path: &Path) -> Vec<PathBuf> {
    let small = std::fs::metadata(path).is_ok_and(|m| m.is_file() && m.len() <= MAX_BYTES);
    let bytes = small.then(|| std::fs::read(path).ok()).flatten();
    let dir = path.parent().unwrap_or(Path::new(""));
    bytes.map_or(Vec::new(), |b| parse(&b, dir))
}

pub fn parse(bytes: &[u8], dir: &Path) -> Vec<PathBuf> {
    // (an old .m3u is in the PC's own code page: Latin-1 is the most common)
    let text = match std::str::from_utf8(bytes) {
        Ok(t) => t.to_string(),
        Err(_) => bytes.iter().map(|b| char::from(*b)).collect(),
    };
    text.trim_start_matches('\u{feff}')
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .filter_map(|l| entry(l, dir))
        .take(MAX_ENTRIES)
        .collect()
}

fn entry(line: &str, dir: &Path) -> Option<PathBuf> {
    if let Some(rest) = line.strip_prefix("file://") {
        // (as VLC writes them: "file:///C:/films/a%20b.mkv")
        let path = unescape(rest);
        let b = path.as_bytes();
        let drive = b.len() > 2 && b[0] == b'/' && b[1].is_ascii_alphabetic() && b[2] == b':';
        // (a whole path of its own, on whichever system the playlist was written)
        return match drive {
            true => known(PathBuf::from(&path[1..])),
            false => named(&path, dir),
        };
    }
    if line.contains("://") {
        return film::link(line).map(PathBuf::from);
    }
    named(line, dir)
}

/// The file `words` names, seen from `dir`, if Nyra plays it. One on another computer only when the playlist
/// is on that same share: Windows signs in to whatever computer a path names, so a playlist from anywhere
/// could collect the user's sign-in.
fn named(words: &str, dir: &Path) -> Option<PathBuf> {
    let plain = words.replace('\\', "/");
    if plain.starts_with("//") {
        let theirs = share(Path::new(words));
        if theirs.is_none() || theirs != share(dir) {
            return None;
        }
    }
    // (Windows' inner names, `\??\UNC\server`: no player writes them)
    if plain.starts_with("/??") || plain.contains("/??/") {
        return None;
    }
    known(dir.join(words))
}

fn known(path: PathBuf) -> Option<PathBuf> {
    let plays = lucidra_player::video::is_video(&path) || lucidra_player::tags::is_audio(&path);
    plays.then_some(path)
}

/// The computer and share of a network path (`\\server\share`, in either slash), else `None`.
fn share(path: &Path) -> Option<String> {
    let whole = path.to_string_lossy().replace('\\', "/").to_lowercase();
    let mut parts = whole.strip_prefix("//")?.split('/');
    let (server, share) = (parts.next()?, parts.next()?);
    // (`\\?\` and `\\.\` are not computers but Windows' other way in)
    let named = !matches!(server, "" | "?" | ".") && !share.is_empty();
    named.then(|| format!("{server}/{share}"))
}

/// `%20` and the like as the bytes they stand for.
fn unescape(s: &str) -> String {
    let b = s.as_bytes();
    let (mut out, mut i) = (Vec::with_capacity(b.len()), 0);
    while i < b.len() {
        let hex = (b[i] == b'%')
            .then(|| b.get(i + 1..i + 3))
            .flatten()
            .and_then(|h| std::str::from_utf8(h).ok())
            .and_then(|h| u8::from_str_radix(h, 16).ok());
        match hex {
            Some(v) => {
                out.push(v);
                i += 3;
            }
            None => {
                out.push(b[i]);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// The list as an `.m3u8` in `dir`: a film there or below by its name alone (the folder can be moved),
/// any other by its whole path.
pub fn write<'a>(films: impl Iterator<Item = (&'a Path, Option<f64>)>, dir: &Path) -> String {
    let mut out = String::from("#EXTM3U\n");
    for (path, length) in films {
        let secs = length.map_or(-1, |l| l.round() as i64);
        let title = super::playlist::title_of(path).replace(['\r', '\n'], " ");
        let place = path.strip_prefix(dir).unwrap_or(path).to_string_lossy();
        out.push_str(&format!("#EXTINF:{secs},{title}\n{place}\n"));
    }
    out
}

/// Writes `text` as `to`, whole or not at all. Blocking.
pub fn save(to: &Path, text: &str) -> std::io::Result<()> {
    let beside = to.with_extension(format!("{}.tmp", std::process::id()));
    std::fs::write(&beside, text)
        .and_then(|()| std::fs::rename(&beside, to))
        .inspect_err(|_| {
            let _ = std::fs::remove_file(&beside);
        })
}

#[cfg(test)]
#[path = "m3u_tests.rs"]
mod tests;
