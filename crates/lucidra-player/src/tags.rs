// SPDX-License-Identifier: GPL-3.0-or-later
//! Tags and cover art (AC-AUDIO-5), read with `lofty`. Blocking file IO: call from a worker
//! thread, never the UI thread.
use std::path::{Path, PathBuf};

use lofty::config::ParseOptions;
use lofty::picture::PictureType;
use lofty::prelude::*;
use lofty::probe::Probe;
use lofty::tag::ItemKey;

/// The file extensions Lucidra opens as audio (AC-AUDIO-1); mpv decides whether it plays.
pub const EXTENSIONS: &[&str] = &[
    "mp3", "flac", "ogg", "oga", "opus", "m4a", "m4b", "aac", "alac", "wav", "wave",
];

/// `path` looks like audio Lucidra opens (by its extension, any case).
pub fn is_audio(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| EXTENSIONS.iter().any(|x| x.eq_ignore_ascii_case(e)))
}

/// Where a track's cover comes from.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Art {
    /// A picture inside the file (this file).
    Embedded(PathBuf),
    /// An image beside it (`cover.jpg`, `folder.png`, …).
    Folder(PathBuf),
}

impl Art {
    /// The file the art is read from (the cache key).
    pub fn source(&self) -> &Path {
        match self {
            Art::Embedded(p) | Art::Folder(p) => p,
        }
    }
}

/// What the queue shows of a track.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Tags {
    pub title: Option<String>,
    pub artist: Option<String>,
    pub album: Option<String>,
    pub track: Option<u32>,
    /// The release year.
    pub year: Option<u32>,
    /// Length (s), from the stream's properties.
    pub seconds: Option<f64>,
    pub sample_rate: Option<u32>,
    pub bit_depth: Option<u8>,
    /// The codec as people name it (`FLAC`, `MP3`, `AAC`, `ALAC`, `Opus`, `Vorbis`, `WAV`).
    pub codec: Option<&'static str>,
    /// ReplayGain from the tags (dB): per track and per album.
    pub gain_track: Option<f32>,
    pub gain_album: Option<f32>,
    pub art: Option<Art>,
}

impl Tags {
    /// The title, or the file name without its extension.
    pub fn title_or(&self, path: &Path) -> String {
        self.title.clone().unwrap_or_else(|| file_title(path))
    }
}

/// A file's name without its extension (a track without a title tag).
pub fn file_title(path: &Path) -> String {
    path.file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// Reads `path`'s tags (and notes where its art is; the picture itself is not kept: see
/// [`cover`]). A file lofty cannot parse gives empty tags and, maybe, folder art: it may still
/// play. `folder_art` is the folder's cover image when the caller has looked it up already
/// (one lookup per folder).
pub fn read(path: &Path, folder_art: Option<&Path>) -> Tags {
    let mut tags = Tags::default();
    // (a FIFO, socket or device named like audio would block the read: regular files only)
    if !path.is_file() {
        return tags;
    }
    let parsed = Probe::open(path)
        .and_then(|p| Ok(p.guess_file_type()?))
        .and_then(|p| p.options(ParseOptions::new()).read());
    if let Ok(file) = parsed {
        let props = file.properties();
        let secs = props.duration().as_secs_f64();
        tags.seconds = (secs > 0.0).then_some(secs);
        tags.sample_rate = props.sample_rate();
        tags.bit_depth = props.bit_depth();
        use lofty::file::FileType as F;
        tags.codec = match file.file_type() {
            F::Flac => Some("FLAC"),
            F::Mpeg => Some("MP3"),
            F::Aac => Some("AAC"),
            // (MP4 audio with a bit depth is lossless: ALAC; without, AAC)
            F::Mp4 if props.bit_depth().is_some() => Some("ALAC"),
            F::Mp4 => Some("AAC"),
            F::Opus => Some("Opus"),
            F::Vorbis => Some("Vorbis"),
            F::Wav => Some("WAV"),
            F::Aiff => Some("AIFF"),
            _ => None,
        };
        if let Some(tag) = file.primary_tag().or_else(|| file.first_tag()) {
            let clean = |s: Option<std::borrow::Cow<'_, str>>| {
                s.map(|s| s.trim().to_string()).filter(|s| !s.is_empty())
            };
            tags.title = clean(tag.title());
            tags.artist = clean(tag.artist()).or_else(|| {
                tag.get_string(&ItemKey::AlbumArtist)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(String::from)
            });
            tags.album = clean(tag.album());
            tags.track = tag.track();
            let gain = |key: &ItemKey| tag.get_string(key).and_then(parse_gain);
            tags.gain_track = gain(&ItemKey::ReplayGainTrackGain);
            tags.gain_album = gain(&ItemKey::ReplayGainAlbumGain);
            tags.year = tag.year().filter(|y| (1..=9999).contains(y));
            if !tag.pictures().is_empty() {
                tags.art = Some(Art::Embedded(path.to_path_buf()));
            }
        }
    }
    if tags.art.is_none() {
        tags.art = folder_art.map(|p| Art::Folder(p.to_path_buf()));
    }
    tags
}

/// A ReplayGain tag value (`-6.20 dB`, `+1.5dB`, `-6.2`) in dB; junk and absurd values: none.
pub fn parse_gain(s: &str) -> Option<f32> {
    let t = s.trim();
    let t = t
        .strip_suffix("dB")
        .or_else(|| t.strip_suffix("db"))
        .unwrap_or(t)
        .trim();
    let v: f32 = t.replace('\u{2212}', "-").parse().ok()?;
    (v.is_finite() && (-60.0..=60.0).contains(&v)).then_some(v)
}

/// The names a folder's cover goes by (any case), most usual first.
const COVER_NAMES: &[&str] = &["cover", "folder", "front", "album"];
const COVER_EXTS: &[&str] = &["jpg", "jpeg", "png"];

/// The cover image in folder `dir`, if any (one directory listing).
pub fn folder_cover(dir: &Path) -> Option<PathBuf> {
    let mut best: Option<(usize, PathBuf)> = None;
    for entry in std::fs::read_dir(dir).ok()?.flatten() {
        let path = entry.path();
        let (Some(stem), Some(ext)) = (
            path.file_stem().and_then(|s| s.to_str()),
            path.extension().and_then(|s| s.to_str()),
        ) else {
            continue;
        };
        if !COVER_EXTS.iter().any(|e| e.eq_ignore_ascii_case(ext)) {
            continue;
        }
        if let Some(rank) = COVER_NAMES
            .iter()
            .position(|n| n.eq_ignore_ascii_case(stem))
            && best.as_ref().is_none_or(|(r, _)| rank < *r)
        {
            best = Some((rank, path));
        }
    }
    best.map(|(_, p)| p)
}

/// The art's encoded bytes (JPEG / PNG): the front cover inside the file, else its first
/// picture; or the folder image. `None` when it is gone or unreadable.
pub fn cover(art: &Art) -> Option<Vec<u8>> {
    match art {
        Art::Folder(p) => {
            let size = std::fs::metadata(p).ok().filter(|m| m.is_file())?.len();
            (size <= 24 * 1024 * 1024)
                .then(|| std::fs::read(p).ok())
                .flatten()
        }
        Art::Embedded(p) => {
            let file = Probe::open(p)
                .and_then(|p| Ok(p.guess_file_type()?))
                .and_then(|p| p.read())
                .ok()?;
            let tag = file.primary_tag().or_else(|| file.first_tag())?;
            let pictures = tag.pictures();
            let front = pictures
                .iter()
                .find(|p| p.pic_type() == PictureType::CoverFront)
                .or_else(|| pictures.first())?;
            // (a picture past 24 MB is not a cover worth reading into memory)
            (front.data().len() <= 24 * 1024 * 1024).then(|| front.data().to_vec())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ac_audio_1_audio_is_known_by_its_extension() {
        for ok in [
            "a.mp3",
            "b.FLAC",
            "c.ogg",
            "d.opus",
            "e.m4a",
            "f.aac",
            "g.wav",
            "سهر.mp3",
        ] {
            assert!(is_audio(Path::new(ok)), "{ok}");
        }
        for no in ["a.jpg", "b", "c.mp4", ".mp3x", "notes.txt"] {
            assert!(!is_audio(Path::new(no)), "{no}");
        }
    }

    #[test]
    fn ac_audio_6_replaygain_values_parse_and_junk_does_not() {
        assert_eq!(parse_gain("-6.20 dB"), Some(-6.2));
        assert_eq!(parse_gain("+1.5dB"), Some(1.5));
        assert_eq!(parse_gain(" -0.3 "), Some(-0.3));
        for junk in ["", "garbage", "+999 dB", "-inf dB", "nan", "NaN dB"] {
            assert_eq!(parse_gain(junk), None, "{junk:?}");
        }
    }

    #[test]
    fn ac_audio_5_a_file_that_is_not_audio_gives_empty_tags_and_its_name() {
        let dir = std::env::temp_dir().join(format!("lucidra-tags-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let junk = dir.join("Not really.mp3");
        std::fs::write(&junk, b"\0\0\0 not audio at all").unwrap();
        let t = read(&junk, None);
        assert_eq!(t.title, None);
        assert_eq!(t.title_or(&junk), "Not really");
        assert_eq!(t.art, None);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
