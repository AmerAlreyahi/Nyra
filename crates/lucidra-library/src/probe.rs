// SPDX-License-Identifier: GPL-3.0-or-later
//! One file's facts for the catalog (AC-LIB-3, AC-LIB-4): its first 64 KiB read once (probe +
//! hash; an image whose header is past them reads on to 1 MiB, [`PROBE_MAX`]), the kind confirmed by content, the quick id, then per kind: an image's header and EXIF
//! (`lucidra_media::image::probe`), a video's ISO-BMFF boxes (`mp4`), an audio file's tags
//! (lofty). Blocking; an indexer worker calls it with its own reused buffers.
use std::fs::File;
use std::io::{BufReader, Read, Seek, SeekFrom};
use std::path::Path;

use lofty::config::ParseOptions;
use lofty::prelude::*;
use lofty::probe::Probe;

use crate::db::Facts;
use crate::ident::{self, CHUNK};
use crate::kind::{self, Kind};
use crate::mp4;
use crate::walk::Found;

/// How far an image's probe reads when its header is not in the first chunk (a camera JPEG's
/// EXIF segment alone may be 64 KiB; the frame header comes after it). The quick id still hashes
/// only the first chunk of these bytes.
pub const PROBE_MAX: u64 = 1 << 20;

/// A worker's buffers, reused for every file (no allocation per file once grown).
#[derive(Default)]
pub struct Buffers {
    first: Vec<u8>,
    rest: Vec<u8>,
}

/// Why a file was skipped this scan (it is tried again on the next).
#[derive(Debug)]
pub enum Skip {
    Io(std::io::Error),
    /// Its content is not the media its name says (a text file named `.png`).
    NotMedia,
}

impl From<std::io::Error> for Skip {
    fn from(e: std::io::Error) -> Skip {
        Skip::Io(e)
    }
}

/// Opens `path` for reading without ever blocking in `open` (a file swapped for a FIFO since the
/// walk's stat would block a plain open until a writer comes: `O_NONBLOCK` returns at once; it
/// changes nothing for a regular file). The caller checks the handle is a file.
pub fn open_file(path: &Path) -> std::io::Result<File> {
    lucidra_core::cover_bytes::open(path)
}

/// The facts of `f`.
pub fn facts(f: &Found, buf: &mut Buffers) -> Result<Facts, Skip> {
    let mut file = open_file(&f.path)?;
    // (a file swapped for something else since the walk's stat: refuse what is not a file)
    let meta = file.metadata()?;
    if !meta.is_file() {
        return Err(Skip::NotMedia);
    }
    let size = meta.len();
    buf.first.clear();
    (&mut file)
        .take(size.min(CHUNK))
        .read_to_end(&mut buf.first)?;
    let kind = kind::confirm(f.kind, &buf.first, &f.path).ok_or(Skip::NotMedia)?;
    let id = ident::quick_id(&mut file, size, &buf.first, &mut buf.rest)?;
    let image = match kind {
        Kind::Image => image(&mut file, size, &f.path, &mut buf.first)?,
        _ => None,
    };
    let ext = f
        .path
        .extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    let file_name = f
        .path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let mut facts = Facts {
        id,
        kind,
        ext,
        size,
        width: None,
        height: None,
        orientation: None,
        duration_ms: None,
        taken_at: None,
        taken_sub_ms: None,
        modified_at: f.mtime,
        camera: None,
        lens: None,
        is_screenshot: false,
        is_selfie: false,
        title: None,
        artist: None,
        album: None,
        track_no: None,
        disc_no: None,
        year: None,
        genre: None,
        audio_codec: None,
    };
    match kind {
        Kind::Image => {
            if let Some(p) = image {
                facts.width = p.size.map(|s| s.0);
                facts.height = p.size.map(|s| s.1);
                facts.orientation = Some(p.orientation);
                facts.taken_at = p.taken_secs.or_else(|| {
                    p.taken
                        .as_deref()
                        .and_then(lucidra_media::image::probe::wall_seconds)
                });
                facts.taken_sub_ms = p.taken_sub_ms;
                facts.camera = p.camera;
                facts.lens = p.lens;
                let is_png = p.format == lucidra_media::image::format::Format::Png;
                let has_cam_or_lens = facts.camera.is_some() || facts.lens.is_some();
                facts.is_screenshot = crate::categories::is_screenshot(
                    true,
                    is_png,
                    p.size,
                    has_cam_or_lens,
                    &file_name,
                    p.user_comment.as_deref(),
                );
                facts.is_selfie =
                    crate::categories::is_selfie(true, facts.lens.as_deref(), &file_name);
            }
        }
        Kind::Video => {
            if let Some(v) = mp4::probe(&mut file, size) {
                facts.duration_ms = v.duration_ms;
                facts.width = v.size.map(|s| s.0);
                facts.height = v.size.map(|s| s.1);
            }
        }
        Kind::Audio => audio(&mut file, &mut facts),
    }
    Ok(facts)
}

/// An image's facts from `first` (the first chunk), read on to [`PROBE_MAX`] when its header is
/// past it (the file is then at the end of `first`'s bytes: `quick_id` seeks for what it reads).
fn image(
    file: &mut File,
    size: u64,
    path: &Path,
    first: &mut Vec<u8>,
) -> std::io::Result<Option<lucidra_media::image::probe::Probe>> {
    use lucidra_media::image::format::Format;
    let p = lucidra_media::image::probe::probe(first, path);
    let more = p.as_ref().is_some_and(|p| {
        p.size.is_none() && !matches!(p.format, Format::Svg | Format::Jxl | Format::Raw)
    }) && size > first.len() as u64;
    if !more {
        return Ok(p);
    }
    let have = first.len() as u64;
    file.seek(SeekFrom::Start(have))?;
    file.by_ref()
        .take(size.min(PROBE_MAX) - have)
        .read_to_end(first)?;
    Ok(lucidra_media::image::probe::probe(first, path))
}

/// An audio file's tags and length. The field mapping is `lucidra_player::tags::read`'s (the
/// library may not depend on the player crate, PLAN.md §3).
// ponytail: duplicates the player's lofty mapping for the fields the catalog keeps; move the tag
// reader into lucidra-media once the owner allows `player → media` in the dependency rule.
fn audio(file: &mut File, facts: &mut Facts) {
    // (the handle `facts` checked, not the path again: nothing can be swapped in between)
    if file.seek(SeekFrom::Start(0)).is_err() {
        return;
    }
    let parsed = Probe::new(BufReader::new(file))
        .guess_file_type()
        .map_err(lofty::error::LoftyError::from)
        .and_then(|p| p.options(ParseOptions::new()).read());
    let Ok(file) = parsed else { return };
    let ms = file.properties().duration().as_millis();
    facts.duration_ms = (ms > 0).then_some(ms as u64);
    use lofty::file::FileType as F;
    facts.audio_codec = match file.file_type() {
        F::Flac => Some("FLAC"),
        F::Mpeg => Some("MP3"),
        F::Aac => Some("AAC"),
        F::Mp4 if file.properties().bit_depth().is_some() => Some("ALAC"),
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
        facts.title = clean(tag.title());
        facts.artist = clean(tag.artist());
        facts.album = clean(tag.album());
        facts.track_no = tag.track();
        facts.disc_no = tag.disk();
        facts.year = tag.year().filter(|y| (1..=9999).contains(y));
        facts.genre = clean(tag.genre());
    }
}

/// The embedded cover of the audio file at `path` (front cover, else the first picture), at most
/// 24 MB; `None` when there is none. For the thumbnail generator (`lucidra_core::cover_bytes`,
/// the reader the player uses too).
pub fn audio_cover(path: &Path) -> Option<Vec<u8>> {
    lucidra_core::cover_bytes::embedded(path)
}

/// The bytes of the picture in the folder of the audio file at `path` (`folder_art`: `cover.jpg`
/// and its kin, one directory read per folder), at most 24 MB; `None` when there is none or it
/// is not a readable regular file (a folder, a link loop, a FIFO). For the thumbnail generator.
pub fn folder_cover(path: &Path) -> Option<Vec<u8>> {
    let art = lucidra_core::folder_art::shared().get(path.parent()?)?;
    lucidra_core::cover_bytes::file(&art)
}

#[cfg(test)]
#[path = "probe_tests.rs"]
mod tests;
