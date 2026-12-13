// SPDX-License-Identifier: GPL-3.0-or-later
//! The one reader of a song's cover bytes (docs/specs/song-covers.md): the picture inside an audio
//! file ([`embedded`]) and the picture file in its folder ([`file`], found by [`crate::folder_art`]).
//! The library's thumbnails and the player's cover decode both read through here, so the rules are
//! the same everywhere: opened without blocking (a FIFO named `cover.jpg` is refused, not waited
//! on), regular files only, at most [`MAX_BYTES`]. Blocking IO: call from a worker thread.
use std::fs::File;
use std::io::{BufReader, Read};
use std::path::Path;

use lofty::picture::PictureType;
use lofty::prelude::*;
use lofty::probe::Probe;

/// Covers past this many bytes are not read (24 MB).
pub const MAX_BYTES: u64 = 24 * 1024 * 1024;

/// Opens `path` for reading without ever blocking in `open` (a file swapped for a FIFO since it was
/// listed would block a worker for good; opened non-blocking the read finds it is no file).
pub fn open(path: &Path) -> std::io::Result<File> {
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

/// `path` opened, if it is a regular file.
fn regular(path: &Path) -> Option<File> {
    let handle = open(path).ok()?;
    handle.metadata().ok()?.is_file().then_some(handle)
}

/// The bytes of the picture file at `path` (a folder's `cover.jpg`): `None` when it is not a
/// regular file, is unreadable, or is larger than [`MAX_BYTES`].
pub fn file(path: &Path) -> Option<Vec<u8>> {
    let handle = regular(path)?;
    let len = handle.metadata().ok()?.len();
    if len > MAX_BYTES {
        return None;
    }
    let mut bytes = Vec::with_capacity(len as usize);
    handle.take(len).read_to_end(&mut bytes).ok()?;
    Some(bytes)
}

/// The bytes of the picture inside the audio file at `path`: its front cover, else its first
/// picture. `None` when there is none, the file is no regular file, or the picture is larger than
/// [`MAX_BYTES`].
pub fn embedded(path: &Path) -> Option<Vec<u8>> {
    let handle = regular(path)?;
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
    (front.data().len() as u64 <= MAX_BYTES).then(|| front.data().to_vec())
}
