// SPDX-License-Identifier: GPL-3.0-or-later
//! What a conversion has to know of a film before it starts, and of the file it made; and what a TV needs to know of
//! it (docs/specs/cast.md).
use std::ffi::CStr;
use std::path::Path;
use std::time::{Duration, Instant};

use super::super::grab::session::{Ev, Session};
use super::super::{cstring, path_c};

const WITHIN: Duration = Duration::from_secs(30);

/// A sound inside the film.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sound {
    /// mpv's number for it.
    pub id: i64,
    pub codec: String,
    /// The film says to start with it.
    pub first: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct About {
    pub length: f64,
    /// The picture as stored (0: none).
    pub width: i64,
    pub height: i64,
    /// Brighter than the usual colours can show (PQ or HLG).
    pub hdr: bool,
    /// mpv's list of its encoders, as it prints it.
    pub encoders: String,
    /// What kind of file, picture and pixels, in FFmpeg's words: "mov,mp4,m4a,3gp,3g2,mj2", "h264", "yuv420p".
    pub container: String,
    pub codec: String,
    pub pixels: String,
    /// Pictures a second (0: it doesn't say).
    pub fps: f64,
    /// The film says to show it turned.
    pub turned: bool,
    /// Its pixels are not square.
    pub stretched: bool,
    pub sounds: Vec<Sound>,
}

impl About {
    pub(super) fn encodes(&self, name: &str) -> bool {
        self.encoders.contains(&format!("\"{name}\""))
    }

    /// The shorter side (a film with no picture: 1080, which limits nothing).
    pub(super) fn side(&self) -> u32 {
        match self.width.min(self.height) {
            n if n > 0 => n as u32,
            _ => 1080,
        }
    }
}

/// Opens `film` and shuts it again; `None` when it does not play.
pub(super) fn probe(film: &Path) -> Option<About> {
    let mut s = Session::with(&[(c"aid", c"auto".into())]).ok()?;
    s.load(&path_c(film));
    let end = Instant::now() + WITHIN;
    let mut open = false;
    while Instant::now() < end {
        match s.wait(0.2) {
            Ev::FileLoaded => {
                open = true;
                // (a file with sound alone shows no picture to wait for)
                if s.client()
                    .get_string(c"vid")
                    .is_none_or(|v| v.as_bytes() == b"no")
                {
                    break;
                }
            }
            Ev::Restart => break,
            Ev::EndFile { .. } | Ev::Shutdown => {
                open = false;
                break;
            }
            _ => {}
        }
    }
    let text = |name: &CStr| {
        (s.client().get_string(name)).map_or(String::new(), |v| v.to_string_lossy().into_owned())
    };
    let number = |name| s.client().get_i64(name).unwrap_or(0);
    let sounds = || {
        let count = number(c"track-list/count").clamp(0, 256);
        let of = |n: i64, what: &str| text(&cstring(&format!("track-list/{n}/{what}")));
        (0..count)
            .filter(|n| of(*n, "type") == "audio")
            .map(|n| Sound {
                id: of(n, "id").parse().unwrap_or(0),
                codec: of(n, "codec"),
                first: of(n, "default") == "yes",
            })
            .collect()
    };
    let about = open.then(|| About {
        length: s.duration().unwrap_or(0.0),
        width: number(c"video-params/w"),
        height: number(c"video-params/h"),
        hdr: matches!(text(c"video-params/gamma").as_str(), "pq" | "hlg"),
        encoders: text(c"encoder-list"),
        container: text(c"file-format"),
        codec: text(c"current-tracks/video/codec"),
        pixels: text(c"video-params/pixelformat"),
        fps: (s.client().get_double(c"container-fps")).unwrap_or(0.0),
        turned: number(c"video-params/rotate") != 0,
        stretched: (s.client().get_double(c"video-params/par"))
            .is_some_and(|p| p > 0.0 && (p - 1.0).abs() > 0.01),
        sounds: sounds(),
    });
    s.finish();
    about
}
