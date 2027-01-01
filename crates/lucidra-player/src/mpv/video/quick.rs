// SPDX-License-Identifier: GPL-3.0-or-later
//! A film written in pieces shows its first picture at once (owner, 2026-12-24: a 57 min screen
//! recording took 5.5 s here, 0.7 s in VLC).
//!
//! libavformat reads the head of every piece, across the whole file, before the first picture: it
//! wants the table to seek by. So a film that starts at its start is opened without the table
//! (`ignidx`: 14 ms instead of 703 for 2 GB, an SSD, nothing in memory), and the first seek opens it
//! again, with the table, at the place asked for. Meanwhile the heads are read into the system's file
//! cache, several at once, so that second open finds them in memory. A film that starts further in
//! (Resume) needs its table first: the same reading runs ahead of libavformat's.
//!
//! The film says its own length then (`mp4::Pieces::length`); one that does not is opened as before.

use super::*;
use lucidra_core::mp4;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

/// A film opened without its table.
pub(super) struct Quick {
    /// How long the film is (mpv knows only what it has read).
    pub length: f64,
    /// Subtitle files added since: mpv forgets them when the film is opened again.
    pub subtitles: Vec<CString>,
    /// Sound files added since: the same.
    pub sounds: Vec<CString>,
    /// The tracks chosen since (`aid`, `sid`): the same.
    pub audio: Option<CString>,
    pub subtitle: Option<CString>,
    /// Another film, or the end: the reading ahead stops.
    _ahead: Ahead,
}

/// The reading of the pieces' heads; dropping it stops it.
struct Ahead(Arc<AtomicBool>);

impl Drop for Ahead {
    fn drop(&mut self) {
        self.0.store(true, Ordering::Relaxed);
    }
}

/// Heads read at once: a disk answers this many about as fast as one.
const READERS: usize = 8;
/// What is read at each piece: its head and what libavformat's own buffer takes with it.
const HEAD: usize = 64 << 10;

/// Reads the head of each piece of `path`, into the system's file cache only.
fn read_ahead(path: &Path, at: Vec<u64>) -> Ahead {
    let stop = Arc::new(AtomicBool::new(false));
    let (at, next) = (Arc::new(at), Arc::new(AtomicUsize::new(0)));
    for _ in 0..READERS.min(at.len()) {
        let (stop, at, next, path) = (stop.clone(), at.clone(), next.clone(), path.to_path_buf());
        // (no thread, no file: the film only opens as slowly as it did)
        let _ = std::thread::Builder::new()
            .name("lucidra-film-pieces".into())
            .spawn(move || {
                let Ok(mut f) = File::open(&path) else { return };
                let mut buf = vec![0u8; HEAD];
                while !stop.load(Ordering::Relaxed)
                    && let Some(&place) = at.get(next.fetch_add(1, Ordering::Relaxed))
                {
                    if f.seek(SeekFrom::Start(place)).is_err() || f.read(&mut buf).is_err() {
                        return;
                    }
                }
            });
    }
    Ahead(stop)
}

/// mpv is about to open `path` (event thread, mpv waits): how it opens a film in pieces.
pub(super) fn on_load(core: &Core, api: &ffi::VideoApi, path: &Path) {
    let Some(pieces) = File::open(path).ok().and_then(|mut f| {
        let len = f.metadata().ok()?.len();
        mp4::pieces(&mut f, len)
    }) else {
        return;
    };
    let from_start = {
        let s = core.shared();
        s.load.as_ref().is_some_and(|l| l.start == 0.0 && !l.again)
    };
    // (the table's reading jumps across the film: a small buffer throws less away at each jump)
    set(
        core,
        api,
        c"file-local-options/stream-buffer-size",
        c"16KiB",
    );
    let ahead = read_ahead(path, pieces.at);
    match pieces.length.filter(|_| from_start) {
        Some(length) => {
            set(
                core,
                api,
                c"file-local-options/demuxer-lavf-o",
                c"fflags=+ignidx",
            );
            core.shared().quick = Some(Quick {
                length,
                subtitles: Vec::new(),
                sounds: Vec::new(),
                audio: None,
                subtitle: None,
                _ahead: ahead,
            });
        }
        // (it runs ahead of mpv's own reading, which starts now, and ends by itself)
        None => std::mem::forget(ahead),
    }
}

pub(super) fn set(core: &Core, api: &ffi::VideoApi, name: &CStr, value: &CStr) {
    let mut p = value.as_ptr();
    // SAFETY: STRING data is a pointer to a `char *`, copied during the call; per-file options may be
    // set during on_load.
    unsafe {
        (api.set_property)(
            core.handle,
            name.as_ptr(),
            ffi::FORMAT_STRING,
            (&raw mut p).cast::<c_void>(),
        )
    };
}

impl Quick {
    /// The film is open again, with its table: what was chosen in it is chosen again.
    pub fn restore(self, core: &Core) {
        for sub in &self.subtitles {
            core.command(&[c"sub-add", sub, c"select"]);
        }
        for sound in &self.sounds {
            core.command(&[c"audio-add", sound, c"select"]);
        }
        for (name, chosen) in [(c"aid", self.audio), (c"sid", self.subtitle)] {
            if let Some(id) = chosen {
                core.set_string(name, &id);
            }
        }
    }
}

impl Core {
    /// A seek to `secs` in a film opened without its table: the film is opened again, with it, at
    /// `secs`. `false`: nothing of the kind, the seek is mpv's.
    pub(super) fn open_again(&self, secs: f64) -> bool {
        let (path, reply) = {
            let mut s = self.shared();
            if let Some(l) = s.load.as_mut().filter(|l| l.again) {
                // (still opening, a slider on its way: the last place counts)
                l.start = secs;
                return true;
            }
            if s.quick.is_none() || !s.loaded {
                return false;
            }
            let Some((_, file)) = s.current.clone() else {
                return false;
            };
            s.replies += 1;
            let path = path_c(&file);
            s.load = Some(Asked {
                reply: s.replies,
                again: true,
                path: path.clone(),
                file,
                id: None,
                replied: false,
                start: secs,
                pick: Pick::Film,
            });
            (path, s.replies)
        };
        self.frames.hold();
        self.command_with(reply, &[c"loadfile", &path, c"replace"]);
        true
    }
}
