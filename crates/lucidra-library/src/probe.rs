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
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        std::fs::OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_NONBLOCK)
            .open(path)
    }
    #[cfg(not(unix))]
    {
        File::open(path)
    }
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
        modified_at: f.mtime,
        camera: None,
        title: None,
        artist: None,
        album: None,
        track_no: None,
        disc_no: None,
        year: None,
        audio_codec: None,
    };
    match kind {
        Kind::Image => {
            if let Some(p) = image {
                facts.width = p.size.map(|s| s.0);
                facts.height = p.size.map(|s| s.1);
                facts.orientation = Some(p.orientation);
                facts.taken_at = p
                    .taken
                    .as_deref()
                    .and_then(lucidra_media::image::probe::wall_seconds);
                facts.camera = p.camera;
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
    }
}

/// The embedded cover of the audio file at `path` (front cover, else the first picture), at most
/// 24 MB; `None` when there is none. For the thumbnail generator.
pub fn audio_cover(path: &Path) -> Option<Vec<u8>> {
    use lofty::picture::PictureType;
    let handle = open_file(path).ok()?;
    if !handle.metadata().ok()?.is_file() {
        return None;
    }
    let file = Probe::new(BufReader::new(handle))
        .guess_file_type()
        .map_err(lofty::error::LoftyError::from)
        .and_then(|p| p.read())
        .ok()?;
    let tag = file.primary_tag().or_else(|| file.first_tag())?;
    let pictures = tag.pictures();
    let front = pictures
        .iter()
        .find(|p| p.pic_type() == PictureType::CoverFront)
        .or_else(|| pictures.first())?;
    let data = front.data();
    (data.len() <= 24 * 1024 * 1024).then(|| data.to_vec())
}

/// The bytes of the picture in the folder of the audio file at `path` (`folder_art`: `cover.jpg`
/// and its kin, one directory read per folder), at most 24 MB; `None` when there is none or it
/// is not a readable file (a folder, a link loop). For the thumbnail generator.
pub fn folder_cover(path: &Path) -> Option<Vec<u8>> {
    use std::io::Read;
    let art = lucidra_core::folder_art::shared().get(path.parent()?)?;
    // (opened without blocking, so a swapped-in FIFO is refused, not waited on)
    let handle = open_file(&art).ok()?;
    let len = handle.metadata().ok().filter(|m| m.is_file())?.len();
    if len > 24 * 1024 * 1024 {
        return None;
    }
    let mut bytes = Vec::with_capacity(len as usize);
    handle.take(len).read_to_end(&mut bytes).ok()?;
    Some(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn found(path: &Path, kind: Kind) -> Found {
        let meta = std::fs::metadata(path).unwrap();
        Found {
            path: path.to_path_buf(),
            rel: path.file_name().unwrap().into(),
            kind,
            size: meta.len(),
            mtime: 7,
        }
    }

    #[cfg(unix)]
    #[test]
    fn review_a_fifo_swapped_in_after_the_walk_is_refused_not_waited_on() {
        let dir = std::env::temp_dir().join(format!("lucidra-probe-fifo-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("swapped.jpg");
        // the walk saw a file here; it is a FIFO by the time the worker opens it
        let status = std::process::Command::new("mkfifo")
            .arg(&path)
            .status()
            .unwrap();
        assert!(status.success());
        let f = Found {
            path: path.clone(),
            rel: "swapped.jpg".into(),
            kind: Kind::Image,
            size: 1000,
            mtime: 7,
        };
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let _ = tx.send(facts(&f, &mut Buffers::default()).is_err());
        });
        let refused = rx
            .recv_timeout(std::time::Duration::from_secs(5))
            .expect("the worker blocked opening a FIFO");
        assert!(refused);
        assert_eq!(audio_cover(&path), None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn ac_lib_3_image_and_video_facts() {
        let dir = std::env::temp_dir().join(format!("lucidra-probe-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let img = dir.join("p.jpg");
        std::fs::write(
            &img,
            lucidra_media::image::testing::solid_jpeg(30, 20, [1, 2, 3]),
        )
        .unwrap();
        let f = facts(&found(&img, Kind::Image), &mut Buffers::default()).unwrap();
        assert_eq!(
            (f.kind, f.width, f.height),
            (Kind::Image, Some(30), Some(20))
        );
        assert_eq!((f.ext.as_str(), f.modified_at), ("jpg", 7));
        let vid = dir.join("v.MP4");
        std::fs::write(&vid, crate::mp4::tests::mp4(61_500, 1280, 720, true)).unwrap();
        let f = facts(&found(&vid, Kind::Video), &mut Buffers::default()).unwrap();
        assert_eq!(
            (f.duration_ms, f.width, f.ext.as_str()),
            (Some(61_500), Some(1280), "mp4")
        );
        // a text file named .png is not media; a vanished file is an IO skip
        let txt = dir.join("fake.png");
        std::fs::write(&txt, b"just some words, long enough to tell").unwrap();
        assert!(matches!(
            facts(&found(&txt, Kind::Image), &mut Buffers::default()),
            Err(Skip::NotMedia)
        ));
        let gone = Found {
            path: dir.join("gone.jpg"),
            ..found(&img, Kind::Image)
        };
        assert!(matches!(
            facts(&gone, &mut Buffers::default()),
            Err(Skip::Io(_))
        ));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Owner 2026-12-12 (64 KiB chunks): a camera JPEG whose EXIF and other segments push the
    /// frame header past the first chunk still gets its size and date (the probe reads on), and
    /// its id is the 64 KiB quick id.
    #[test]
    fn owner_2026_12_12_an_image_header_past_the_first_chunk_is_still_read() {
        use lucidra_media::image::testing::{ExifEntry, jpeg_with_exif, solid_jpeg};
        let dir = std::env::temp_dir().join(format!("lucidra-probe-far-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let exif = jpeg_with_exif(
            &solid_jpeg(40, 30, [5, 6, 7]),
            &[ExifEntry::Ascii(0x010F, "Cam")],
            &[ExifEntry::Ascii(0x9003, "2026:12:06 14:30:00")],
            &[],
            None,
            None,
        );
        // SOI, APP1 (EXIF), then two 40 KB APP2 segments, then the rest (SOF …)
        let app1_end = 4 + usize::from(u16::from_be_bytes([exif[4], exif[5]]));
        let mut bytes = exif[..app1_end].to_vec();
        for _ in 0..2 {
            bytes.extend_from_slice(&[0xFF, 0xE2]);
            bytes.extend_from_slice(&40_002u16.to_be_bytes());
            bytes.resize(bytes.len() + 40_000, 0x55);
        }
        bytes.extend_from_slice(&exif[app1_end..]);
        assert!(bytes.len() as u64 > CHUNK);
        let img = dir.join("far.jpg");
        std::fs::write(&img, &bytes).unwrap();
        let f = facts(&found(&img, Kind::Image), &mut Buffers::default()).unwrap();
        assert_eq!(
            (f.width, f.height),
            (Some(40), Some(30)),
            "the header was read"
        );
        assert!(f.taken_at.is_some(), "the date was read");
        let c = CHUNK as usize;
        let mut h = blake3::Hasher::new();
        h.update(&(bytes.len() as u64).to_le_bytes());
        h.update(&bytes); // ≤ 3 chunks: hashed whole
        assert!(bytes.len() <= 3 * c);
        assert_eq!(f.id, *h.finalize().as_bytes());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn ac_lib_3_a_0_byte_and_a_truncated_file_are_handled() {
        let dir = std::env::temp_dir().join(format!("lucidra-probe0-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let empty = dir.join("empty.jpg");
        std::fs::write(&empty, b"").unwrap();
        // 0 bytes: kept as an image by name (too short to tell), no size
        let f = facts(&found(&empty, Kind::Image), &mut Buffers::default()).unwrap();
        assert_eq!((f.size, f.width), (0, None));
        let cut = dir.join("cut.jpg");
        let full = lucidra_media::image::testing::solid_jpeg(64, 64, [9, 9, 9]);
        std::fs::write(&cut, &full[..full.len() / 3]).unwrap();
        assert!(facts(&found(&cut, Kind::Image), &mut Buffers::default()).is_ok());
        let song = dir.join("broken.flac");
        std::fs::write(&song, b"fLaC but not really").unwrap();
        let f = facts(&found(&song, Kind::Audio), &mut Buffers::default()).unwrap();
        assert_eq!((f.kind, f.duration_ms), (Kind::Audio, None));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
