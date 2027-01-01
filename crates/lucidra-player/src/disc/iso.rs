// SPDX-License-Identifier: GPL-3.0-or-later
//! The image of a disc (`.iso`). A DVD's carries the old, simple file system (ISO 9660), which is read here. A
//! Blu-ray's has UDF alone.
use super::*;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};

const SECTOR: u64 = 2048;
/// The descriptors start here.
const FIRST: u64 = 16;

/// What the image `path` holds.
// ponytail: a Blu-ray's image is only known by its file system, so its titles are not listed and its main film
// plays; read UDF 2.50 here if asked for.
pub(super) fn look(path: &Path) -> Option<Disc> {
    let mut f = File::open(path).ok()?;
    let stem = path
        .file_stem()
        .and_then(|n| n.to_str())
        .unwrap_or_default();
    if let Some((mut image, label)) = Image::open(&mut f)
        && image.find("VIDEO_TS/VIDEO_TS.IFO").is_some()
    {
        let mut disc = dvd::read(&mut image, &label, path)?;
        if disc.name.is_empty() {
            disc.name = words(stem);
        }
        return Some(disc);
    }
    udf(&mut f).then(|| Disc {
        kind: Kind::BluRay,
        name: words(stem),
        titles: Vec::new(),
        locked: false,
        root: path.to_path_buf(),
    })
}

fn sector(f: &mut File, at: u64) -> Option<[u8; SECTOR as usize]> {
    let mut b = [0; SECTOR as usize];
    f.seek(SeekFrom::Start(at.checked_mul(SECTOR)?)).ok()?;
    f.read_exact(&mut b).ok()?;
    Some(b)
}

/// The image says it has UDF, among its descriptors.
fn udf(f: &mut File) -> bool {
    (FIRST..FIRST + 32)
        .map_while(|at| sector(f, at))
        .any(|b| matches!(&b[1..6], b"NSR02" | b"NSR03"))
}

/// A file or a folder in the image: its name, where it starts (sectors), its length, whether a folder.
struct Entry {
    name: String,
    at: u64,
    len: u64,
    folder: bool,
}

struct Image<'a> {
    file: &'a mut File,
    root: (u64, u64),
}

impl<'a> Image<'a> {
    /// The image's file system and its label.
    fn open(file: &'a mut File) -> Option<(Image<'a>, String)> {
        let b = (FIRST..FIRST + 16)
            .map_while(|at| sector(file, at))
            .find(|b| b[0] == 1 && &b[1..6] == b"CD001")?;
        let label = String::from_utf8_lossy(&b[40..72]).trim().to_string();
        let root = entry(&b[156..190])?;
        let root = (root.at, root.len);
        Some((Image { file, root }, label))
    }

    fn bytes(&mut self, at: u64, len: u64) -> Option<Vec<u8>> {
        let mut out = Vec::new();
        (self.file)
            .seek(SeekFrom::Start(at.checked_mul(SECTOR)?))
            .ok()?;
        // (read as it comes: a length that is not true takes no memory)
        (&mut *self.file)
            .take(len.min(MAX_FILE))
            .read_to_end(&mut out)
            .ok()?;
        (out.len() as u64 == len).then_some(out)
    }

    fn folder(&mut self, (at, len): (u64, u64)) -> Vec<Entry> {
        let Some(b) = self.bytes(at, len) else {
            return Vec::new();
        };
        let (mut out, mut row) = (Vec::new(), 0);
        while let Some(&n) = b.get(row) {
            // (an entry never crosses into the next sector: a 0 fills the rest)
            if n == 0 {
                row = (row / SECTOR as usize + 1) * SECTOR as usize;
                continue;
            }
            let Some(e) = b.get(row..row + usize::from(n)).and_then(entry) else {
                break;
            };
            out.push(e);
            row += usize::from(n);
        }
        out
    }

    fn find(&mut self, name: &str) -> Option<Entry> {
        let (mut at, mut found) = (self.root, None);
        for part in name.split('/') {
            let e = self.folder(at).into_iter().find(|e| e.name == part)?;
            at = (e.at, e.len);
            found = Some(e);
        }
        found
    }
}

/// One row of a folder.
fn entry(b: &[u8]) -> Option<Entry> {
    let le32 = |at: usize| {
        let b = b.get(at..at + 4)?;
        Some(u64::from(u32::from_le_bytes([b[0], b[1], b[2], b[3]])))
    };
    let name = b.get(33..33 + usize::from(*b.get(32)?))?;
    let name = String::from_utf8_lossy(name).to_ascii_uppercase();
    let name = name.split(';').next().unwrap_or_default();
    Some(Entry {
        name: name.trim_end_matches('.').to_string(),
        at: le32(2)?,
        len: le32(10)?,
        folder: b.get(25)? & 2 != 0,
    })
}

impl Files for Image<'_> {
    fn list(&mut self, dir: &str) -> Vec<String> {
        let at = self.find(dir).filter(|e| e.folder).map(|e| (e.at, e.len));
        let here = at.map(|at| self.folder(at)).unwrap_or_default();
        here.into_iter().map(|e| e.name).collect()
    }

    fn read(&mut self, name: &str) -> Option<Vec<u8>> {
        let e = self.find(name).filter(|e| !e.folder && e.len <= MAX_FILE)?;
        self.bytes(e.at, e.len)
    }

    fn middle(&mut self, name: &str) -> Option<Vec<u8>> {
        let e = self.find(name).filter(|e| !e.folder)?;
        let len = e.len.min(MIDDLE * SECTOR);
        self.bytes(e.at + (e.len - len) / SECTOR / 2, len)
    }
}
