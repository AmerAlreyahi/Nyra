// SPDX-License-Identifier: GPL-3.0-or-later
//! An audio CD as macOS shows it: a folder with one AIFF file a song ("3 Track 3.aiff") and the disc's table in
//! `.TOC.plist`. Here it is read as the disc it is.
use std::collections::BTreeMap;
use std::fs::File;
use std::io;
use std::os::unix::fs::FileExt;
use std::path::{Path, PathBuf};

use lucidra_core::cd::{LEAD_IN, SECTOR, Toc, Track};

use super::Reads;

pub struct Folder {
    toc: Option<Toc>,
    songs: BTreeMap<u8, PathBuf>,
}

impl Folder {
    pub fn open(at: &Path) -> io::Result<Folder> {
        let plist = std::fs::read(at.join(".TOC.plist"))?;
        let mut songs = BTreeMap::new();
        for e in std::fs::read_dir(at)?.flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            let digits: String = name.chars().take_while(char::is_ascii_digit).collect();
            let sound = name.to_lowercase().ends_with(".aiff");
            if let (true, Ok(n)) = (sound, digits.parse()) {
                songs.insert(n, e.path());
            }
        }
        Ok(Folder {
            toc: table(&String::from_utf8_lossy(&plist)),
            songs,
        })
    }
}

/// The disc's table in `.TOC.plist` (keys and values in a row, as the system writes it).
fn table(plist: &str) -> Option<Toc> {
    // ponytail: the few keys there are, found as text; a whole plist reader is a crate for one file.
    let mut tracks = BTreeMap::new();
    let (mut number, mut data, mut start, mut end) = (None, false, None, None);
    let mut keep = |number: &mut Option<u32>, start: &mut Option<u32>, data: bool| {
        if let (Some(n @ 1..100), Some(s)) = (number.take(), start.take()) {
            tracks.insert(n as u8, (s, !data));
        }
    };
    for part in plist.split("<key>").skip(1) {
        let Some((key, value)) = part.split_once("</key>") else {
            continue;
        };
        let value = value.trim_start();
        let whole = || {
            let v = value.strip_prefix("<integer>")?;
            v.split_once('<')?.0.trim().parse::<u32>().ok()
        };
        match key.trim() {
            "Data" => data = value.starts_with("<true"),
            "Point" => number = whole(),
            "Start Block" => start = whole(),
            "Leadout Block" => end = whole().max(end),
            _ => {}
        }
        // (a track's keys come together, in the order of their names: its place is the last)
        if start.is_some() {
            keep(&mut number, &mut start, data);
        }
    }
    // (counted from two seconds before the first song on, or from it)
    let from = match tracks.values().next()?.0 {
        LEAD_IN.. => LEAD_IN,
        _ => 0,
    };
    let tracks = tracks.into_iter().map(|(number, (start, audio))| Track {
        number,
        start: start.saturating_sub(from),
        audio,
    });
    Toc::of(tracks.collect(), end?.saturating_sub(from))
}

/// Where an AIFF file's sound begins, and whether its bytes are in this computer's order.
fn sound(f: &File) -> io::Result<(u64, bool)> {
    let bad = || io::Error::from(io::ErrorKind::InvalidData);
    let mut head = [0; 12];
    f.read_exact_at(&mut head, 0)?;
    if &head[..4] != b"FORM" {
        return Err(bad());
    }
    let (mut at, mut little) = (12u64, false);
    for _ in 0..64 {
        let mut chunk = [0; 8];
        f.read_exact_at(&mut chunk, at)?;
        let size = u64::from(u32::from_be_bytes([chunk[4], chunk[5], chunk[6], chunk[7]]));
        match &chunk[..4] {
            // (AIFC says how its samples are written after the 18 bytes every AIFF has)
            b"COMM" if &head[8..] == b"AIFC" => {
                let mut how = [0; 4];
                f.read_exact_at(&mut how, at + 8 + 18)?;
                little = &how == b"sowt";
            }
            b"SSND" => {
                let mut skip = [0; 4];
                f.read_exact_at(&mut skip, at + 8)?;
                return Ok((at + 16 + u64::from(u32::from_be_bytes(skip)), little));
            }
            _ => {}
        }
        at += 8 + size + size % 2;
    }
    Err(bad())
}

impl Reads for Folder {
    fn toc(&self) -> io::Result<Option<Toc>> {
        Ok(self.toc.clone())
    }

    fn sectors(&self, at: u32, to: &mut [u8]) -> io::Result<()> {
        let none = || io::Error::from(io::ErrorKind::NotFound);
        let mut songs = self.toc.iter().flat_map(|t| t.songs());
        let song = songs.find(|s| (s.start..s.start + s.sectors).contains(&at));
        let song = song.ok_or_else(none)?;
        let f = File::open(self.songs.get(&song.number).ok_or_else(none)?)?;
        let (from, little) = sound(&f)?;
        f.read_exact_at(to, from + u64::from(at - song.start) * SECTOR as u64)?;
        if !little {
            to.as_chunks_mut::<2>()
                .0
                .iter_mut()
                .for_each(|s| s.reverse());
        }
        Ok(())
    }
}
