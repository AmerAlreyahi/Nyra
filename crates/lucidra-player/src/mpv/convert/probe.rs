// SPDX-License-Identifier: GPL-3.0-or-later
//! What a conversion has to know of a film before it starts, and of the file it made.
use std::path::Path;
use std::time::{Duration, Instant};

use super::super::grab::session::{Ev, Session};
use super::super::path_c;

const WITHIN: Duration = Duration::from_secs(30);

#[derive(Debug, Clone)]
pub(super) struct About {
    pub length: f64,
    /// The picture as stored (0: none).
    pub width: i64,
    pub height: i64,
    /// Brighter than the usual colours can show (PQ or HLG).
    pub hdr: bool,
    /// mpv's list of its encoders, as it prints it.
    pub encoders: String,
}

impl About {
    pub fn encodes(&self, name: &str) -> bool {
        self.encoders.contains(&format!("\"{name}\""))
    }

    /// The shorter side (a film with no picture: 1080, which limits nothing).
    pub fn side(&self) -> u32 {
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
    let text = |name| {
        (s.client().get_string(name)).map_or(String::new(), |v| v.to_string_lossy().into_owned())
    };
    let number = |name| s.client().get_i64(name).unwrap_or(0);
    let about = open.then(|| About {
        length: s.duration().unwrap_or(0.0),
        width: number(c"video-params/w"),
        height: number(c"video-params/h"),
        hdr: matches!(text(c"video-params/gamma").as_str(), "pq" | "hlg"),
        encoders: text(c"encoder-list"),
    });
    s.finish();
    about
}
