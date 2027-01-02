// SPDX-License-Identifier: GPL-3.0-or-later
//! Audio CDs in this computer's drives (docs/specs/audio-cds.md): what is on one, its songs' sound, and opening the
//! drive. Linux and Windows are asked for the disc's own sectors; macOS shows a CD as a folder of AIFF files, whose
//! sound is the same. Everything here blocks (a drive may have to start turning): worker threads'.
//!
//! No real drive is needed to test what uses this: see [`Cd`] and [`Reads`].
use std::io::{self, Read};
use std::sync::Arc;

use lucidra_core::cd::{PER_SECOND, SECTOR, Song, Toc};

#[cfg(any(target_os = "macos", all(test, unix)))]
mod files;
#[cfg(target_os = "linux")]
#[path = "cd/linux.rs"]
mod imp;
#[cfg(target_os = "macos")]
#[path = "cd/macos.rs"]
mod imp;
#[cfg(windows)]
#[path = "cd/windows.rs"]
mod imp;
#[cfg(not(any(target_os = "linux", target_os = "macos", windows)))]
mod imp {
    use super::*;
    pub fn names() -> Vec<String> {
        Vec::new()
    }
    pub fn open(_: &str) -> io::Result<Arc<dyn Reads>> {
        Err(io::ErrorKind::Unsupported.into())
    }
    pub fn eject(_: &str) -> io::Result<()> {
        Err(io::ErrorKind::Unsupported.into())
    }
}

/// A drive for discs.
pub trait Cd: Send + Sync {
    /// Opens it for reading. It is let go when the last copy of this goes: a drive held open does not eject.
    fn open(&self) -> io::Result<Arc<dyn Reads>>;
    fn eject(&self) -> io::Result<()>;
}

/// A disc, open for reading.
pub trait Reads: Send + Sync {
    /// Its table; `None`: no songs on it.
    fn toc(&self) -> io::Result<Option<Toc>>;
    /// The sectors from `at` on, as many as `to` holds ([`SECTOR`] bytes each, [`MOST`] at most).
    fn sectors(&self, at: u32, to: &mut [u8]) -> io::Result<()>;
    /// Its CD-Text as the drive gives it: packs of 18 bytes.
    fn text(&self) -> Option<Vec<u8>> {
        None
    }
}

/// How many sectors are asked for at once: what every system takes in one go (64 KB).
pub const MOST: usize = 26;

/// A drive of this computer, by the system's name for it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Drive(pub String);

impl Cd for Drive {
    fn open(&self) -> io::Result<Arc<dyn Reads>> {
        imp::open(&self.0)
    }

    fn eject(&self) -> io::Result<()> {
        imp::eject(&self.0)
    }
}

/// The audio CDs that are in now.
pub fn look() -> Vec<(Drive, Toc)> {
    (imp::names().into_iter())
        .filter_map(|name| {
            let drive = Drive(name);
            let toc = drive.open().ok()?.toc().ok()??;
            Some((drive, toc))
        })
        .collect()
}

/// The packs in a drive's answer: after its length (two bytes, which don't count themselves) and two zeros.
#[cfg_attr(not(any(test, windows, target_os = "linux")), allow(dead_code))]
fn packs(raw: &[u8]) -> Option<Vec<u8>> {
    let size = usize::from(u16::from_be_bytes([*raw.first()?, *raw.get(1)?]));
    let packs = raw.get(4..2 + size)?;
    (packs.len() >= 18).then(|| packs.to_vec())
}

/// A WAV file's head.
const HEAD: usize = 44;
/// A part that can't be read is silence for so long; then the song ends with an error (a scratch is no end, a disc
/// that is gone is one).
const SILENCE: u32 = 4 * PER_SECOND;

/// A song on a disc as the WAV file it would be.
#[derive(Clone)]
pub struct Wav {
    disc: Arc<dyn Reads>,
    song: Song,
}

impl Wav {
    /// `Err`: the disc is there, but the song's beginning can't be read.
    pub fn new(disc: Arc<dyn Reads>, song: Song) -> io::Result<Wav> {
        let mut first = vec![0; SECTOR * MOST.min(song.sectors as usize)];
        disc.sectors(song.start, &mut first)?;
        Ok(Wav { disc, song })
    }

    fn sound(&self) -> u32 {
        self.song.sectors * SECTOR as u32
    }

    pub fn size(&self) -> u64 {
        u64::from(self.sound()) + HEAD as u64
    }

    /// Its bytes from `at` on.
    pub fn read_from(&self, at: u64) -> impl Read + Send + 'static {
        Reading {
            wav: self.clone(),
            at,
            block: Vec::new(),
            first: 0,
            lost: 0,
        }
    }
}

fn head(sound: u32) -> [u8; HEAD] {
    const RATE: u32 = PER_SECOND * (SECTOR as u32);
    let mut out = [0; HEAD];
    let mut put = |at: usize, bytes: &[u8]| out[at..at + bytes.len()].copy_from_slice(bytes);
    put(0, b"RIFF");
    put(4, &(sound + HEAD as u32 - 8).to_le_bytes());
    put(8, b"WAVEfmt ");
    put(16, &16u32.to_le_bytes());
    put(20, &1u16.to_le_bytes()); // plain samples
    put(22, &2u16.to_le_bytes()); // channels
    put(24, &(RATE / 4).to_le_bytes()); // 44 100 a second
    put(28, &RATE.to_le_bytes());
    put(32, &4u16.to_le_bytes()); // bytes for both channels
    put(34, &16u16.to_le_bytes()); // bits
    put(36, b"data");
    put(40, &sound.to_le_bytes());
    out
}

struct Reading {
    wav: Wav,
    at: u64,
    /// The sectors read last, and which was the first of them.
    block: Vec<u8>,
    first: u32,
    /// Sectors lost in a row.
    lost: u32,
}

impl Reading {
    /// Fills `block` from the song's sector `n` on.
    fn fill(&mut self, n: u32) -> io::Result<()> {
        let Song { start, sectors, .. } = self.wav.song;
        let count = (sectors - n).min(MOST as u32);
        self.first = n;
        self.block.resize(count as usize * SECTOR, 0);
        if self.wav.disc.sectors(start + n, &mut self.block).is_ok() {
            self.lost = 0;
            return Ok(());
        }
        // a scratch: what can be read is, sector by sector
        for (i, one) in self.block.chunks_mut(SECTOR).enumerate() {
            match self.wav.disc.sectors(start + n + i as u32, one) {
                Ok(()) => self.lost = 0,
                Err(e) => {
                    self.lost += 1;
                    if self.lost > SILENCE {
                        self.block.clear();
                        return Err(e);
                    }
                    one.fill(0);
                }
            }
        }
        Ok(())
    }
}

impl Read for Reading {
    fn read(&mut self, to: &mut [u8]) -> io::Result<usize> {
        if self.at >= self.wav.size() || to.is_empty() {
            return Ok(0);
        }
        let n = match self.at.checked_sub(HEAD as u64) {
            None => {
                let head = &head(self.wav.sound())[self.at as usize..];
                let n = head.len().min(to.len());
                to[..n].copy_from_slice(&head[..n]);
                n
            }
            Some(at) => {
                let have = u64::from(self.first) * SECTOR as u64;
                let have = have..have + self.block.len() as u64;
                if !have.contains(&at) {
                    self.fill((at / SECTOR as u64) as u32)?;
                }
                let from = (at - u64::from(self.first) * SECTOR as u64) as usize;
                let left = &self.block[from..];
                let n = left.len().min(to.len());
                to[..n].copy_from_slice(&left[..n]);
                n
            }
        };
        self.at += n as u64;
        Ok(n)
    }
}

#[cfg(test)]
#[path = "cd/tests.rs"]
mod tests;
