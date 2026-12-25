// SPDX-License-Identifier: GPL-3.0-or-later
//! OpenSubsonic's API (Navidrome, Gonic, Ampache, ...), as far as Nyra needs it (docs/specs/music-servers.md;
//! checked against Navidrome 0.66). Blocking: every call belongs on a worker thread.
//!
//! The password never leaves this computer: a request carries MD5(password + salt), a new salt each time.
//! Requests are form posts, so that is in no address either.
use std::hash::{BuildHasher, Hasher};
use std::io::Read;
use std::path::Path;

use lucidra_core::remote::{ItemId, Song};
use serde::Deserialize;
use serde::de::DeserializeOwned;

use crate::cert::Print;
use crate::immich::{Fault, Rights, Server};
use crate::pieces::File;

/// Songs asked for at once.
pub const PAGE: u32 = 500;
/// The longest answer read (a page of songs is ~0.5 MB).
const LONGEST: u64 = 64 << 20;
const COVER: u64 = 32 << 20;

/// How the server's library was at its last scan: the same again, nothing in it changed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Scan {
    pub at: String,
    pub songs: u64,
}

/// A playlist, without its songs.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Playlist {
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    song_count: u64,
    changed: Option<String>,
}

impl Playlist {
    pub fn songs(&self) -> u64 {
        self.song_count
    }

    /// The same words again: nothing in it changed. `None`: the server does not say when it did.
    pub fn stamp(&self) -> Option<String> {
        let at = self.changed.as_ref()?;
        Some(format!("{at} {}", self.song_count))
    }
}

#[derive(Clone)]
pub struct Subsonic {
    base: String,
    user: String,
    password: String,
    trusted: Option<Print>,
    agent: ureq::Agent,
}

impl std::fmt::Debug for Subsonic {
    /// (never the password)
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Subsonic")
            .field("base", &self.base)
            .finish_non_exhaustive()
    }
}

impl Subsonic {
    pub fn base(&self) -> &str {
        &self.base
    }

    /// `base` as [`crate::address::base`] gives it.
    pub fn new(base: &str, user: &str, password: &str) -> Subsonic {
        Subsonic {
            base: base.to_string(),
            user: user.trim().to_string(),
            password: password.to_string(),
            trusted: None,
            agent: crate::web::agent(),
        }
    }

    /// Takes the certificate the user trusted, and no other.
    pub fn trusting(self, print: Option<Print>) -> Subsonic {
        Subsonic {
            trusted: print,
            agent: crate::web::agent_for(print),
            ..self
        }
    }

    /// Asks the server who it is and whether it knows the user (one press of "Test connection").
    pub fn check(&self) -> Result<Server, Fault> {
        let a: Empty = self.get("ping", &[])?;
        let word = |w: Option<String>| w.unwrap_or_default();
        let name = format!("{} {}", word(a.kind), word(a.server_version));
        // (how many songs is an extra: a server that cannot say it now is still the right one)
        let songs = self.scan().ok().flatten().map_or(0, |s| s.songs);
        Ok(Server {
            version: name.trim().chars().take(60).collect(),
            source: crate::immich::source(&self.base, self.user.to_lowercase().as_bytes()),
            user: self.user.clone(),
            photos: 0,
            videos: 0,
            songs,
            bytes: 0,
            room: None,
            rights: Rights {
                download: true,
                upload: false,
                trash: false,
            },
        })
    }

    /// `None`: it is being scanned now, or does not say.
    pub fn scan(&self) -> Result<Option<Scan>, Fault> {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Body {
            scan_status: Status,
        }
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Status {
            #[serde(default)]
            scanning: bool,
            #[serde(default)]
            count: u64,
            last_scan: Option<String>,
        }
        let s = self.get::<Body>("getScanStatus", &[])?.scan_status;
        Ok((s.last_scan.filter(|_| !s.scanning)).map(|at| Scan { at, songs: s.count }))
    }

    /// The songs from number `from` on, [`PAGE`] at most; fewer: they are the last.
    pub fn songs(&self, from: u32) -> Result<Vec<Song>, Fault> {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Body {
            #[serde(default)]
            search_result3: raw::Songs,
        }
        let (from, page) = (from.to_string(), PAGE.to_string());
        // (an empty search is every song: OpenSubsonic's rule)
        let ask = [
            ("query", ""),
            ("artistCount", "0"),
            ("albumCount", "0"),
            ("songCount", &page),
            ("songOffset", &from),
        ];
        let b: Body = self.get("search3", &ask)?;
        Ok(b.search_result3.read())
    }

    /// The songs with a heart.
    pub fn favorites(&self) -> Result<Vec<Song>, Fault> {
        #[derive(Deserialize)]
        struct Body {
            #[serde(default)]
            starred2: raw::Songs,
        }
        Ok(self.get::<Body>("getStarred2", &[])?.starred2.read())
    }

    pub fn favorite(&self, songs: &[&str], on: bool) -> Result<(), Fault> {
        let ids: Vec<(&str, &str)> = songs.iter().map(|id| ("id", *id)).collect();
        self.get::<Empty>(if on { "star" } else { "unstar" }, &ids)
            .map(drop)
    }

    /// The user's playlists, and the ones others share with them.
    pub fn playlists(&self) -> Result<Vec<Playlist>, Fault> {
        #[derive(Deserialize)]
        struct Body {
            #[serde(default)]
            playlists: All,
        }
        #[derive(Deserialize, Default)]
        struct All {
            #[serde(default)]
            playlist: Vec<Playlist>,
        }
        Ok(self.get::<Body>("getPlaylists", &[])?.playlists.playlist)
    }

    /// The songs of playlist `id`, in its order.
    pub fn playlist(&self, id: &str) -> Result<Vec<ItemId>, Fault> {
        #[derive(Deserialize)]
        struct Body {
            #[serde(default)]
            playlist: raw::Songs,
        }
        let songs = self.get::<Body>("getPlaylist", &[("id", id)])?.playlist;
        Ok(songs.read().into_iter().map(|s| s.item).collect())
    }

    /// Tells the server that song `id` plays now, or (`whole`) was heard.
    pub fn played(&self, id: &str, whole: bool) -> Result<(), Fault> {
        let whole = if whole { "true" } else { "false" };
        self.get::<Empty>("scrobble", &[("id", id), ("submission", whole)])
            .map(drop)
    }

    /// Writes cover `id`, about `side` pixels, to `to`: whole or not at all.
    pub fn cover(
        &self,
        id: &str,
        side: u32,
        to: &Path,
        stop: &dyn Fn() -> bool,
    ) -> Result<(), Fault> {
        let side = side.to_string();
        let a = self.ask("getCoverArt", &[("id", id), ("size", &side)])?;
        // (a refusal comes as a page of words with status 200)
        let kind = a.headers().get("content-type");
        if !kind.is_some_and(|k| k.as_bytes().starts_with(b"image/")) {
            return Err(read::<Empty>(a).err().unwrap_or(Fault::Gone));
        }
        crate::web::save(a.into_body().into_reader(), to, COVER, stop)
            .map_err(|e| Fault::Unreachable(e.to_string()))
    }

    /// Song `id`, the file it is, read piece by piece by this client: the sign-in goes to no other program and
    /// into no address.
    // ponytail: a server that cannot give a part of a file (none tried) plays nothing; read such a song whole.
    pub fn song(&self, id: &str) -> Result<File, Fault> {
        let form = |c: &Subsonic, id: &str| c.form(&[("id", id), ("format", "raw")]);
        let ask = move |c: &Subsonic, id: &str, range: String| {
            let request = ureq::http::Request::builder()
                .method("POST")
                .uri(format!("{}/rest/stream", c.base))
                .header("Content-Type", "application/x-www-form-urlencoded")
                .header("Range", range)
                .body(form(c, id));
            c.agent.run(request?)
        };
        let lost = |e| crate::web::lost(&e, &self.base, self.trusted.is_some());
        let first = passed(ask(self, id, "bytes=0-0".into()).map_err(lost)?)?;
        let size = first.headers().get("content-range");
        let size = size.and_then(|r| r.to_str().ok()?.rsplit_once('/')?.1.parse().ok());
        let Some(size) = size else {
            // (a refusal comes as words with status 200)
            return Err(read::<Empty>(first).err().unwrap_or(Fault::Gone));
        };
        let (me, id) = (self.clone(), id.to_string());
        let name = format!("{} {id}", self.base);
        Ok(File::of(&name, size, move |from, to| {
            let r = ask(&me, &id, format!("bytes={from}-{to}"));
            crate::pieces::answered(r.map_err(|_| std::io::Error::other("no answer"))?)
        }))
    }

    /// Writes song `id`'s own file to `to`, whole or not at all.
    pub fn original(
        &self,
        id: &str,
        most: u64,
        to: &Path,
        stop: &dyn Fn() -> bool,
    ) -> Result<(), Fault> {
        let body = self.song(id)?.read_from(0);
        crate::web::save(body, to, most, stop).map_err(crate::web::unsaved)
    }

    fn form(&self, more: &[(&str, &str)]) -> String {
        // (std's own random keys: a salt has to be new, not secret)
        let salt = || std::hash::RandomState::new().build_hasher().finish();
        let salt = format!("{:016x}{:016x}", salt(), salt());
        let token = format!("{:x}", md5::compute(format!("{}{salt}", self.password)));
        let mut out = String::new();
        let who = [
            ("u", &*self.user),
            ("t", &token),
            ("s", &salt),
            ("v", "1.16.1"),
            ("c", "Nyra"),
            ("f", "json"),
        ];
        for (name, value) in who.iter().chain(more) {
            if !out.is_empty() {
                out.push('&');
            }
            out.push_str(name);
            out.push('=');
            for b in value.bytes() {
                match b {
                    b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => {
                        out.push(b.into());
                    }
                    b => out.push_str(&format!("%{b:02X}")),
                }
            }
        }
        out
    }

    fn get<T: DeserializeOwned>(&self, what: &str, more: &[(&str, &str)]) -> Result<T, Fault> {
        read(self.ask(what, more)?)
    }

    /// The one place that talks to the server.
    // ponytail: form posts are an OpenSubsonic extension (`formPost`); every server tried has it. An older
    // Subsonic that lacks it says "parameter missing": send those as addresses if someone has one.
    fn ask(&self, what: &str, more: &[(&str, &str)]) -> Result<Answer, Fault> {
        let words = |e: String| Fault::Unreachable(e);
        let request = ureq::http::Request::builder()
            .method("POST")
            .uri(format!("{}/rest/{what}", self.base))
            .header("Content-Type", "application/x-www-form-urlencoded")
            .body(self.form(more))
            .map_err(|e| words(e.to_string()))?;
        let lost = |e| crate::web::lost(&e, &self.base, self.trusted.is_some());
        let answer = self.agent.run(request).map_err(lost)?;
        passed(answer)
    }
}

type Answer = ureq::http::Response<ureq::Body>;

/// The answer, when it is one.
fn passed(answer: Answer) -> Result<Answer, Fault> {
    match answer.status().as_u16() {
        200..=299 => Ok(answer),
        401 => Err(Fault::WrongKey),
        403 => Err(Fault::NotAllowed),
        404 => Err(Fault::OtherServer),
        n => Err(Fault::Refused(n)),
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Empty {
    #[serde(rename = "type")]
    kind: Option<String>,
    server_version: Option<String>,
}

fn read<T: DeserializeOwned>(answer: ureq::http::Response<ureq::Body>) -> Result<T, Fault> {
    #[derive(Deserialize)]
    struct Whole {
        #[serde(rename = "subsonic-response")]
        response: serde_json::Value,
    }
    #[derive(Deserialize)]
    struct Head {
        status: String,
        error: Option<Error>,
    }
    #[derive(Deserialize)]
    struct Error {
        code: u16,
    }
    let mut text = Vec::new();
    let mut body = answer.into_body().into_reader().take(LONGEST);
    (body.read_to_end(&mut text)).map_err(|e| Fault::Unreachable(e.to_string()))?;
    let not = |_| Fault::OtherServer;
    let whole = serde_json::from_slice::<Whole>(&text)
        .map_err(not)?
        .response;
    let head = Head::deserialize(&whole).map_err(not)?;
    match (&*head.status, head.error.map_or(0, |e| e.code)) {
        ("ok", _) => serde_json::from_value(whole).map_err(not),
        (_, 40 | 41 | 44) => Err(Fault::WrongKey),
        (_, 50) => Err(Fault::NotAllowed),
        (_, 70) => Err(Fault::Gone),
        (_, n) => Err(Fault::Refused(n)),
    }
}

/// The number of the song the server calls `id` (its words are of any length and kind).
fn item(id: &str) -> ItemId {
    let mut out = [0; 16];
    out.copy_from_slice(&blake3::hash(id.as_bytes()).as_bytes()[..16]);
    out
}

/// The answers, as they come.
mod raw {
    use super::*;

    #[derive(Deserialize, Default)]
    pub struct Songs {
        /// (a playlist calls them entries)
        #[serde(default, alias = "entry")]
        song: Vec<One>,
    }

    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct One {
        id: String,
        #[serde(default)]
        title: String,
        artist: Option<String>,
        album: Option<String>,
        genre: Option<String>,
        track: Option<u32>,
        disc_number: Option<u32>,
        year: Option<u32>,
        duration: Option<u32>,
        size: Option<u64>,
        suffix: Option<String>,
        cover_art: Option<String>,
        created: Option<String>,
        starred: Option<String>,
    }

    impl Songs {
        pub fn read(self) -> Vec<Song> {
            let said = |t: Option<String>| t.filter(|t| !t.trim().is_empty());
            let real = |n: Option<u32>| n.filter(|n| *n > 0);
            (self.song.into_iter().filter(|o| !o.id.is_empty()))
                .map(|o| Song {
                    item: item(&o.id),
                    id: o.id,
                    title: o.title,
                    artist: said(o.artist),
                    album: said(o.album),
                    genre: said(o.genre),
                    track: real(o.track),
                    disc: real(o.disc_number),
                    year: real(o.year),
                    seconds: real(o.duration),
                    size: o.size.unwrap_or(0),
                    ending: o.suffix.unwrap_or_default(),
                    cover: said(o.cover_art),
                    added: o.created.as_deref().and_then(crate::immich::instant),
                    favorite: o.starred.is_some(),
                })
                .collect()
        }
    }
}

#[cfg(test)]
#[path = "subsonic_tests.rs"]
mod tests;
