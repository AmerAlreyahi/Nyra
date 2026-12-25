// SPDX-License-Identifier: GPL-3.0-or-later
//! What a YouTube link plays (docs/specs/youtube.md, ADR 0032): yt-dlp, packed with Nyra, is asked for a
//! video's addresses or a playlist's videos. Everything here blocks; a set `stop` ends it at once.
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

pub use pieces::File;
use serde::Deserialize;

mod pieces;
mod run;
mod signed;
pub mod update;

/// The helpers: yt-dlp, and QuickJS for the scripts YouTube wants answered.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tool {
    pub program: PathBuf,
    pub script: PathBuf,
}

const PROGRAM: &str = if cfg!(windows) {
    "yt-dlp.exe"
} else {
    "yt-dlp"
};
const SCRIPT: &str = if cfg!(windows) { "qjs.exe" } else { "qjs" };

impl Tool {
    /// The ones beside the program `exe`, or a newer yt-dlp kept in `data`. `None`: this build has none.
    pub fn find(exe: &Path, data: &Path) -> Option<Tool> {
        let beside = exe.parent()?;
        let packed = [beside.join("tube"), beside.join("../Resources/tube")]
            .into_iter()
            .find(|d| d.join(PROGRAM).is_file())?;
        let kept = update::folder(data);
        let newer =
            kept.join(PROGRAM).is_file() && update::version(&kept) > update::version(&packed);
        Some(Tool {
            program: if newer { &kept } else { &packed }.join(PROGRAM),
            script: packed.join(SCRIPT),
        })
    }
}

/// Why a link does not play. The words are the helper's own, for "Show details".
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Trouble {
    /// Private, removed, not offered here, or not begun yet.
    Gone(String),
    /// For signed-in people only: an age limit, a member's video.
    SignIn(String),
    Offline(String),
    /// Anything else: most often YouTube changed.
    Broken(String),
    /// This build has no helper.
    Missing,
    Stopped,
}

/// A video ready to play.
#[derive(Debug, Clone, PartialEq)]
pub struct Film {
    pub title: String,
    pub url: String,
    /// The sound, where it is apart from the picture.
    pub sound: Option<String>,
    pub agent: String,
    pub chapters: Vec<(f32, Option<String>)>,
}

impl Film {
    /// `url` (the picture's or the sound's) as a file to read piece by piece; `None`: a live stream's list.
    pub fn file(&self, url: &str) -> Option<File> {
        File::at(url, &self.agent)
    }
}

/// One video of a playlist.
#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    pub id: String,
    pub title: String,
    pub length: Option<f64>,
}

/// No list is longer than this here.
pub const MOST: usize = 200;
/// A mix never ends, and comes 25 at a time.
const MIX: usize = 50;

/// Up to Full HD, the fastest, and H.264 of the same: every graphics card decodes it.
// ponytail: no choice of quality; one in the player's menu when asked for.
const PICK: [&str; 4] = ["-f", "bv*+ba/b", "-S", "res:1080,fps,vcodec:h264"];

/// The addresses of the video `id`: the quick way, then with the script (AC-YT-4).
pub fn film(tool: &Tool, id: &str, stop: &AtomicBool) -> Result<Film, Trouble> {
    let ask = |script: bool| -> Result<Asked, Trouble> {
        let mut args: Vec<String> = PICK.map(String::from).to_vec();
        args.extend([
            "--no-playlist".into(),
            "-O".into(),
            "%(.{fulltitle,title,url,protocol,http_headers,chapters,is_live,requested_formats})j"
                .into(),
        ]);
        if script {
            args.push("--js-runtimes".into());
            args.push(format!("quickjs:{}", tool.script.display()));
        }
        let said = run::ask(&tool.program, &args, &lucidra_core::tube::video(id), stop)?;
        read(said.lines().next().unwrap_or_default())
    };
    // One set of addresses in six or so serves a film's first part alone (measured 2026-12-25); the next set
    // is most often good, and three times as quick to have as the script's.
    for _ in 0..2 {
        match ask(false) {
            Ok(a) if a.whole && run::answers(&a.film) => return Ok(a.film),
            Ok(a) if a.whole => {}
            Err(e @ (Trouble::Stopped | Trouble::Offline(_) | Trouble::SignIn(_))) => {
                return Err(e);
            }
            // (a video the quick way calls gone is asked for with the script: it cannot see every kind)
            Ok(_) | Err(_) => break,
        }
    }
    let film = ask(true)?.film;
    match run::answers(&film) {
        true => Ok(film),
        false => Err(Trouble::Broken("its address was refused".into())),
    }
}

/// The videos of the playlist `list`; a mix is one only beside its `video`.
pub fn list(
    tool: &Tool,
    list: &str,
    video: Option<&str>,
    stop: &AtomicBool,
) -> Result<Vec<Row>, Trouble> {
    let at = match video {
        Some(v) => format!("{}&list={list}", lucidra_core::tube::video(v)),
        None => format!("https://www.youtube.com/playlist?list={list}"),
    };
    let most = if list.starts_with("RD") { MIX } else { MOST };
    let args = [
        "--flat-playlist",
        "--yes-playlist",
        "-I",
        &format!("1:{most}"),
        "-O",
        "%(.{id,title,duration})j",
    ]
    .map(String::from);
    let said = run::ask(&tool.program, &args, &at, stop)?;
    let rows: Vec<Row> = said.lines().filter_map(row).take(most).collect();
    match rows.is_empty() {
        true => Err(Trouble::Gone("the playlist is empty".into())),
        false => Ok(rows),
    }
}

struct Asked {
    film: Film,
    /// Picture and sound as YouTube keeps them apart, or a live stream's list: not the one small file that is
    /// left when the rest was held back.
    whole: bool,
}

#[derive(Deserialize)]
struct Said {
    /// (`title` carries the date and time of a live one)
    fulltitle: Option<String>,
    title: Option<String>,
    is_live: Option<bool>,
    chapters: Option<Vec<Chapter>>,
    requested_formats: Option<Vec<Part>>,
    #[serde(flatten)]
    alone: Part,
}

#[derive(Deserialize)]
struct Part {
    url: Option<String>,
    protocol: Option<String>,
    #[serde(default)]
    http_headers: std::collections::HashMap<String, String>,
}

#[derive(Deserialize)]
struct Chapter {
    start_time: f64,
    title: Option<String>,
}

/// A name fit for one line on screen.
fn name(s: &str) -> String {
    s.chars().filter(|c| !c.is_control()).take(300).collect()
}

/// An address of YouTube's own video servers (AC-YT-8).
fn theirs(url: &str) -> bool {
    let host = lucidra_core::film::link_host(url).to_ascii_lowercase();
    // (a name before the host, or a port, is none of theirs)
    let plain = url
        .split('/')
        .nth(2)
        .is_some_and(|h| h.eq_ignore_ascii_case(&host));
    url.starts_with("https://") && plain && host.ends_with(".googlevideo.com")
}

fn read(line: &str) -> Result<Asked, Trouble> {
    let broken = |why: &str| Trouble::Broken(why.into());
    let said: Said = serde_json::from_str(line).map_err(|_| broken("no answer to read"))?;
    let apart = said.requested_formats.is_some();
    let mut parts = said.requested_formats.unwrap_or_default().into_iter();
    let picture = parts.next().unwrap_or(said.alone);
    let sound = parts.next().and_then(|p| p.url);
    let url = picture.url.ok_or_else(|| broken("no address"))?;
    if !theirs(&url) || sound.as_deref().is_some_and(|s| !theirs(s)) {
        return Err(broken("an address elsewhere"));
    }
    let list = picture.protocol.is_some_and(|p| p.contains("m3u8"));
    let agent = (picture.http_headers.get("User-Agent")).map_or(String::new(), |a| name(a));
    let chapters = said.chapters.unwrap_or_default().into_iter();
    Ok(Asked {
        whole: apart || list || said.is_live == Some(true),
        film: Film {
            title: name(&said.fulltitle.or(said.title).unwrap_or_default()),
            url,
            sound,
            agent,
            chapters: chapters
                .filter(|c| c.start_time.is_finite() && c.start_time >= 0.0)
                .map(|c| (c.start_time as f32, c.title.map(|t| name(&t))))
                .collect(),
        },
    })
}

fn row(line: &str) -> Option<Row> {
    #[derive(Deserialize)]
    struct Line {
        id: String,
        title: Option<String>,
        duration: Option<f64>,
    }
    let l: Line = serde_json::from_str(line).ok()?;
    // (only ids YouTube makes go back into an address)
    let id = lucidra_core::tube::page(&lucidra_core::tube::video(&l.id))?.video?;
    Some(Row {
        id,
        title: name(&l.title.unwrap_or_default()),
        length: l.duration.filter(|d| d.is_finite() && *d > 0.0),
    })
}

#[cfg(test)]
#[path = "tube_tests.rs"]
mod tests;
