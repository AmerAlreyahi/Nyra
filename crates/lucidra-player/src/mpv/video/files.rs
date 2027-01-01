// SPDX-License-Identifier: GPL-3.0-or-later
//! Which files mpv is given, and the subtitle files beside a film.

use super::*;
use crate::disc;

/// Why a file is not handed to mpv, if it is not (event thread; reads the file's metadata and,
/// for `.ts`, its first packets).
pub fn refuse(path: &Path) -> Option<&'static str> {
    // (every kind of address, not only those `film::link` allows: a link reaches here only when the user
    // did not open one, for example from inside a list)
    if path.to_str().is_some_and(|p| p.contains("://")) && !path.exists() {
        return Some("an address, not a file");
    }
    // (a file that is not there: mpv says so in its own words)
    let meta = std::fs::metadata(path).ok()?;
    if disc::is_image(path) {
        return Some("an image that is not of a DVD or a Blu-ray");
    }
    if !meta.is_file() {
        // a pipe would block mpv's open forever; a folder would play as a playlist
        return Some("not a regular file (a folder, a pipe or a device)");
    }
    let ts = path
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("ts"));
    if ts && !is_transport_stream(path) {
        // `.ts` is also TypeScript: only an MPEG transport stream goes to mpv
        return Some("not an MPEG transport stream (a .ts that is not a video)");
    }
    None
}

/// An MPEG transport stream: the 0x47 sync byte twice, one packet (188 or 192 bytes) apart, in
/// its first packets (a recording may start mid-packet).
pub fn is_transport_stream(path: &Path) -> bool {
    use std::io::Read;
    let mut head = [0u8; 192 * 3];
    let mut n = 0;
    if let Ok(mut f) = std::fs::File::open(path) {
        while n < head.len() {
            match f.read(&mut head[n..]) {
                Ok(0) | Err(_) => break,
                Ok(k) => n += k,
            }
        }
    }
    let head = &head[..n];
    // 188-byte packets (broadcast `.ts`), or 192 (`.m2ts`-style, a 4-byte time code first)
    [188usize, 192].into_iter().any(|p| {
        (0..p).any(|i| {
            i + p < n
                && head[i] == 0x47
                && head[i + p] == 0x47
                && head.get(i + 2 * p).is_none_or(|&b| b == 0x47)
        })
    })
}

/// The subtitle files that load with `film` (AC-VIDEO-7): `film.srt`, `film.<anything>.srt` (and
/// the other subtitle extensions; the name's case aside, as mpv's `sub-auto` matched) beside it or
/// in a `Subs/` folder there (any case: `subs/`, `SUBS/`); regular files under the size caps;
/// sorted by name, at most [`MAX_SUBTITLES`]. Each folder is read once, from its parent's listing,
/// so a case-insensitive file system (NTFS, APFS) never lists a folder twice.
pub fn subtitles_for(film: &Path) -> Vec<PathBuf> {
    let (Some(dir), Some(stem)) = (film.parent(), film.file_stem()) else {
        return Vec::new();
    };
    let mut prefix = stem.as_encoded_bytes().to_vec();
    prefix.push(b'.');
    let mut out = Vec::new();
    let mut sub_dirs = Vec::new();
    collect(dir, &prefix, &mut out, Some(&mut sub_dirs));
    sub_dirs.sort();
    for d in sub_dirs {
        if out.len() >= MAX_SUBTITLES {
            break;
        }
        collect(&d, &prefix, &mut out, None);
    }
    out.truncate(MAX_SUBTITLES);
    out
}

/// The matching subtitle files of one folder, sorted, appended to `out`; with `sub_dirs`, also
/// its `Subs/` folders (any case).
pub(super) fn collect(
    dir: &Path,
    prefix: &[u8],
    out: &mut Vec<PathBuf>,
    mut sub_dirs: Option<&mut Vec<PathBuf>>,
) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let mut here = Vec::new();
    for e in entries.flatten() {
        let name = e.file_name();
        if let Some(dirs) = sub_dirs.as_deref_mut()
            && SUB_DIRS.iter().any(|d| name.eq_ignore_ascii_case(d))
        {
            if std::fs::metadata(e.path()).is_ok_and(|m| m.is_dir()) {
                dirs.push(e.path());
            }
            continue;
        }
        let bytes = name.as_encoded_bytes();
        if bytes.len() <= prefix.len() || !bytes[..prefix.len()].eq_ignore_ascii_case(prefix) {
            continue;
        }
        let Some(ext) = Path::new(&name).extension().and_then(OsStr::to_str) else {
            continue;
        };
        let ext = ext.to_ascii_lowercase();
        if !SUBTITLE_EXTENSIONS.contains(&ext.as_str()) {
            continue;
        }
        let cap = match ext.as_str() {
            "sup" | "sub" | "idx" => MAX_PICTURE_SUBTITLE,
            _ => MAX_TEXT_SUBTITLE,
        };
        // (metadata follows a link: a link loop or a dangling link is skipped)
        match std::fs::metadata(e.path()) {
            Ok(m) if m.is_file() && m.len() <= cap => here.push(e.path()),
            _ => {}
        }
    }
    here.sort();
    out.extend(here);
}
