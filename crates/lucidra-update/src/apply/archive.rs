// SPDX-License-Identifier: GPL-3.0-or-later
//! The payload of the archive channels: a `.tar.gz` unpacked into a fresh folder. Entries that
//! would land outside it (`..`, absolute paths, links through earlier links) are skipped by `tar`.
use std::fs::File;
use std::path::{Path, PathBuf};

use crate::error::Error;

/// Unpacks `archive` into the new folder `dest`; returns the folder whose entries are the app's
/// files: `dest`, or with `strip_wrapper` its only entry when that is a folder (a wrapper such as
/// `nyra-linux-x64/`; not for the macOS payload, whose one entry is the app itself).
pub fn unpack(archive: &Path, dest: &Path, strip_wrapper: bool) -> Result<PathBuf, Error> {
    std::fs::create_dir_all(dest)?;
    let gz = flate2::read::GzDecoder::new(File::open(archive)?);
    tar::Archive::new(gz)
        .unpack(dest)
        .map_err(|e| Error::ApplyFailed(format!("unpacking: {e}")))?;
    let mut entries = std::fs::read_dir(dest)?.flatten();
    match (entries.next(), entries.next()) {
        (Some(only), None) if strip_wrapper && only.path().is_dir() => Ok(only.path()),
        (None, _) => Err(Error::ApplyFailed("the archive is empty".into())),
        _ => Ok(dest.to_path_buf()),
    }
}
