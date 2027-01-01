// SPDX-License-Identifier: GPL-3.0-or-later
//! What kind of media a file is (AC-LIB-3): by its extension first (no read for the thousands of
//! files that are not media), then by content for images (a `.jpg` that is a PNG is still an
//! image; a `.mp4` that is a JPEG is an image). The extension lists are the players' and the
//! Viewer's (`lucidra-player::{tags,video}::EXTENSIONS`, `lucidra-media::image::Format`); an app
//! test keeps them equal (the library may not depend on the player crate, PLAN.md §3).
use std::path::Path;

use lucidra_media::image::Format;

/// A file's kind (the `assets.kind` column).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Kind {
    Image,
    Video,
    Audio,
}

impl Kind {
    /// Its value in the database.
    pub fn as_str(self) -> &'static str {
        match self {
            Kind::Image => "image",
            Kind::Video => "video",
            Kind::Audio => "audio",
        }
    }

    pub fn of_str(s: &str) -> Option<Kind> {
        match s {
            "image" => Some(Kind::Image),
            "video" => Some(Kind::Video),
            "audio" => Some(Kind::Audio),
            _ => None,
        }
    }
}

/// The video extensions (= `lucidra_player::video::EXTENSIONS`).
pub const VIDEO: &[&str] = &[
    "mkv", "mp4", "m4v", "mov", "webm", "avi", "wmv", "flv", "ts", "m2ts", "mts", "mpg", "mpeg",
    "ogv", "3gp", "vob", "asf", "divx", "mxf", "rm", "rmvb", "3g2", "f4v", "m2v", "m1v", "mpe",
    "ogm", "dv", "mk3d", "qt", "tp", "trp",
];
/// The audio extensions (= `lucidra_player::tags::EXTENSIONS`).
pub const AUDIO: &[&str] = &[
    "mp3", "flac", "ogg", "oga", "opus", "m4a", "m4b", "aac", "alac", "wav", "wave", "wma", "ac3",
    "eac3", "dts", "aif", "aiff", "aifc", "mka", "wv", "ape", "mpc", "tta", "tak", "caf", "amr",
    "mp2", "spx", "dsf", "dff", "au",
];

/// The kind `path`'s extension names (case-insensitive); `None`: not media.
pub fn by_extension(path: &Path) -> Option<Kind> {
    let ext = path.extension()?.to_str()?;
    if Format::of_path(path).is_some_and(Format::supported) {
        return Some(Kind::Image);
    }
    let is = |list: &[&str]| list.iter().any(|x| x.eq_ignore_ascii_case(ext));
    if is(VIDEO) {
        Some(Kind::Video)
    } else if is(AUDIO) {
        Some(Kind::Audio)
    } else {
        None
    }
}

/// The kind of a file the extension called `named`, now that its first bytes `prefix` are read:
/// an image signature makes it an image whatever its name; a file named as an image without an
/// image signature stays an image only when its format has no signature (TGA) or the content is
/// too short to tell; video and audio trust the name (their containers are many).
pub fn confirm(named: Kind, prefix: &[u8], path: &Path) -> Option<Kind> {
    if Format::sniff(prefix).is_some_and(Format::supported) {
        return Some(Kind::Image);
    }
    match named {
        Kind::Image => {
            let signatureless = Format::of_path(path) == Some(Format::Tga);
            (signatureless || prefix.len() < 16).then_some(Kind::Image)
        }
        other => Some(other),
    }
}

#[cfg(test)]
#[path = "kind_tests.rs"]
mod tests;
