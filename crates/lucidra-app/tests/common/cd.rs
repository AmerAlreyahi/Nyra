// SPDX-License-Identifier: GPL-3.0-or-later
//! A CD drive made of memory, for the app's own tests and its picture tests.
#![allow(dead_code)]
use std::io;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};

use lucidra_core::cd::{Name, Names, PER_SECOND, Toc, Track};
use lucidra_platform::cd::{Cd, Reads};

/// A drive with a disc whose every sector is `LOUD`.
pub struct Drive {
    pub toc: Toc,
    pub out: AtomicBool,
    /// Every sector is a scratch.
    pub bad: AtomicBool,
    /// How often it was opened, and is open now.
    pub opened: AtomicU32,
    pub open: Arc<Mutex<u32>>,
    /// It refuses to eject this often first.
    pub busy: Mutex<u32>,
}

pub const LOUD: u8 = 0x21;

struct Open {
    toc: Toc,
    bad: bool,
    count: Arc<Mutex<u32>>,
}

impl Drop for Open {
    fn drop(&mut self) {
        *self.count.lock().unwrap() -= 1;
    }
}

impl Reads for Open {
    fn toc(&self) -> io::Result<Option<Toc>> {
        Ok(Some(self.toc.clone()))
    }

    fn sectors(&self, _: u32, to: &mut [u8]) -> io::Result<()> {
        if self.bad {
            return Err(io::ErrorKind::Other.into());
        }
        to.fill(LOUD);
        Ok(())
    }
}

impl Cd for Drive {
    fn open(&self) -> io::Result<Arc<dyn Reads>> {
        if self.out.load(Ordering::SeqCst) {
            return Err(io::ErrorKind::NotFound.into());
        }
        self.opened.fetch_add(1, Ordering::SeqCst);
        *self.open.lock().unwrap() += 1;
        Ok(Arc::new(Open {
            toc: self.toc.clone(),
            bad: self.bad.load(Ordering::SeqCst),
            count: self.open.clone(),
        }))
    }

    fn eject(&self) -> io::Result<()> {
        let mut busy = self.busy.lock().unwrap();
        if *busy > 0 {
            *busy -= 1;
            return Err(io::ErrorKind::ResourceBusy.into());
        }
        self.out.store(true, Ordering::SeqCst);
        Ok(())
    }
}

/// A disc whose songs last `secs`.
pub fn drive(secs: &[u32]) -> Arc<Drive> {
    let mut start = 0;
    let track = |(i, secs): (usize, &u32)| {
        let t = Track {
            number: i as u8 + 1,
            start,
            audio: true,
        };
        start += secs * PER_SECOND;
        t
    };
    let tracks = secs.iter().enumerate().map(track).collect();
    Arc::new(Drive {
        toc: Toc::of(tracks, start).unwrap(),
        out: AtomicBool::new(false),
        bad: AtomicBool::new(false),
        opened: AtomicU32::new(0),
        open: Arc::default(),
        busy: Mutex::new(0),
    })
}

/// How long the songs of the drawn disc are.
pub const SHORE: [u32; 7] = [252, 208, 241, 187, 305, 226, 203];

/// The drawn disc's names.
pub fn shoreline() -> Names {
    let name = |title: &str, artist: &str| Name {
        title: title.into(),
        artist: artist.into(),
    };
    let songs = [
        "First Light",
        "Salt Air",
        "Low Water",
        "Harbour Bells",
        "Long Way Round",
        "Paper Boats",
        "Shoreline",
    ];
    let songs = songs.iter().enumerate();
    Names {
        disc: name("Shoreline", "Mira Sol"),
        songs: songs.map(|(i, t)| (i as u8 + 1, name(t, ""))).collect(),
    }
}
