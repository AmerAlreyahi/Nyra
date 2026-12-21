// SPDX-License-Identifier: GPL-3.0-or-later
//! XMP sidecars for tags and item identity (`docs/specs/tagging.md` AC-TAG-13..17,
//! `docs/research/2026-12-17-xmp-conventions.md`).
//!
//! Photo files are never opened for writing; sidecars are written atomically via temp file +
//! rename in the photo's own folder.
pub mod pass;
pub mod read;
pub mod write;

use std::ffi::OsStr;
use std::path::{Path, PathBuf};

/// Nyra's custom XMP namespace URI (ISO 16684-1 compliant, trailing `/`).
pub const NS_NYRA: &str = "https://github.com/AmerAlreyahi/Nyra/ns/xmp/1.0/";
pub const NS_X: &str = "adobe:ns:meta/";
pub const NS_RDF: &str = "http://www.w3.org/1999/02/22-rdf-syntax-ns#";
pub const NS_DC: &str = "http://purl.org/dc/elements/1.1/";
pub const NS_LR: &str = "http://ns.adobe.com/lightroom/1.0/";
pub const NS_DIGIKAM: &str = "http://www.digikam.org/ns/1.0/";
pub const NS_XMP: &str = "http://ns.adobe.com/xap/1.0/";

/// Prefix for Nyra-managed hierarchical categories in `lr:hierarchicalSubject`.
pub const HIER_PREFIX_LR: &str = "Nyra|Categories|";
/// Prefix for Nyra-managed hierarchical categories in `digiKam:TagsList`.
pub const HIER_PREFIX_DK: &str = "Nyra/Categories/";

/// Sidecar path for `photo` (`<photo file name>.xmp`, e.g. `IMG_1.jpg.xmp`, `IMG_1.CR3.xmp`).
/// Preserves arbitrary OS bytes (Arabic, non-UTF-8 on Linux).
pub fn sidecar_path(photo: &Path) -> PathBuf {
    let mut s = photo.as_os_str().to_os_string();
    s.push(".xmp");
    PathBuf::from(s)
}

/// Fallback stem-based sidecar path (`<stem>.xmp`, e.g. `IMG_1.xmp`), read-only on first sight
/// when only one media file in the folder shares that stem (AC-TAG-15b).
pub fn stem_sidecar_path(photo: &Path) -> Option<PathBuf> {
    let stem = photo.file_stem()?;
    let mut name = stem.to_os_string();
    name.push(".xmp");
    Some(match photo.parent() {
        Some(dir) if !dir.as_os_str().is_empty() => dir.join(name),
        _ => PathBuf::from(name),
    })
}

/// Whether `name` ends with `.xmp` (ASCII case-insensitive, byte-safe for non-UTF-8 names).
pub fn is_xmp_name(name: &OsStr) -> bool {
    let b = name.as_encoded_bytes();
    b.len() > 4 && b[b.len() - 4..].eq_ignore_ascii_case(b".xmp")
}

/// BLAKE3 digest of sidecar bytes (`sidecars.written_hash`).
pub fn content_hash(bytes: &[u8]) -> [u8; 32] {
    *blake3::hash(bytes).as_bytes()
}

/// Maximum sidecar file size Nyra reads (16 MiB).
pub const MAX_SIDECAR_BYTES: u64 = 16 << 20;

/// Reads a sidecar, refusing one over [`MAX_SIDECAR_BYTES`].
pub fn read_bounded(path: &Path) -> std::io::Result<Vec<u8>> {
    use std::io::Read;
    let f = std::fs::File::open(path)?;
    let meta = f.metadata()?;
    if meta.len() > MAX_SIDECAR_BYTES {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            "sidecar larger than 16 MiB",
        ));
    }
    let mut buf = Vec::with_capacity(meta.len() as usize);
    f.take(MAX_SIDECAR_BYTES).read_to_end(&mut buf)?;
    Ok(buf)
}

#[cfg(test)]
#[path = "mod_tests.rs"]
mod tests;
