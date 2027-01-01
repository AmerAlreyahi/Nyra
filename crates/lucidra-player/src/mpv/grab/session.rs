// SPDX-License-Identifier: GPL-3.0-or-later
//! One headless mpv handle for frame grabs: no window (`vo=null`), no audio, no subtitles, no
//! scripts or config, and no event thread (the grabbing thread owns `mpv_wait_event` while it
//! grabs; nothing runs between grabs). Made by [`Session::new`], freed on a reaper thread by
//! [`Session::discard`] (`mpv_terminate_destroy` can wait on a stuck demuxer: never on a pool
//! thread).
use std::ffi::{CStr, CString, c_int};

use super::super::{Client, Error, ffi, library};

/// What a grab needs of mpv's events (everything else is `Other`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::mpv) enum Ev {
    /// Nothing within the wait.
    None,
    Shutdown,
    /// An async command finished (`error` < 0: it failed).
    Reply {
        id: u64,
        error: c_int,
    },
    FileLoaded,
    /// The file ended (`error`: it did not play).
    EndFile {
        error: bool,
    },
    /// A seek (or the first frame after a load) is shown.
    Restart,
    Other,
}

pub(in crate::mpv) struct Session {
    client: Client,
    replies: u64,
    /// A film was asked for and its `END_FILE` has not come yet: it must be stopped before the
    /// handle is reused.
    busy: std::cell::Cell<bool>,
    /// Frame files mpv may still write (a screenshot was asked and not yet answered): removed
    /// once the handle is idle again or freed, so a cancelled grab leaves none behind.
    files: std::cell::RefCell<Vec<std::path::PathBuf>>,
}

impl Session {
    pub(in crate::mpv) fn new() -> Result<Session, Error> {
        Self::with(&[])
    }

    /// [`Self::new`] with these options after its own (a conversion: `super::super::convert`).
    pub(in crate::mpv) fn with(more: &[(&CStr, CString)]) -> Result<Session, Error> {
        let lib = library()?;
        // SAFETY: mpv_create has no preconditions; NULL means it failed.
        let handle = unsafe { (lib.create)() };
        if handle.is_null() {
            return Err(Error::Init("mpv_create returned nothing".into()));
        }
        let client = Client { lib, handle };
        let opts: &[(&CStr, CString)] = &[
            // frames only: no window, no sound, no subtitles, no cover art "video"
            (c"vo", c"null".into()),
            (c"ao", c"null".into()),
            (c"aid", c"no".into()),
            (c"sid", c"no".into()),
            (c"audio-display", c"no".into()),
            (c"sub-auto", c"no".into()),
            (c"audio-file-auto", c"no".into()),
            (c"cover-art-auto", c"no".into()),
            // always software: one frame is not worth a GPU decoder's start (measured 2.75x slower
            // than software for a 1080p H.264 grab, docs/perf.md), whatever Settings say
            (c"hwdec", c"no".into()),
            // a playlist or EDL file named like a film is not followed: it could point at a URL
            // and turn a local file into a network request (AGENTS.md rule 4)
            (c"access-references", c"no".into()),
            (c"ytdl", c"no".into()),
            (c"config", c"no".into()),
            (c"load-scripts", c"no".into()),
            (c"load-stats-overlay", c"no".into()),
            (c"load-osd-console", c"no".into()),
            (c"load-auto-profiles", c"no".into()),
            (c"input-default-bindings", c"no".into()),
            (c"terminal", c"no".into()),
            (c"msg-level", c"all=no".into()),
            // one still frame: paused on load, exact seeks, JPEG screenshots; the handle stays
            // alive between films, and holds little (a small demuxer cache, one decode thread: a 4K
            // HEVC grab peaks at ~230 MB with one, ~330 MB with two, docs/perf.md)
            (c"idle", c"yes".into()),
            (c"pause", c"yes".into()),
            (c"hr-seek", c"yes".into()),
            (c"keep-open", c"yes".into()),
            (c"screenshot-format", c"jpeg".into()),
            (c"screenshot-jpeg-quality", c"85".into()),
            (c"cache", c"no".into()),
            (c"demuxer-max-bytes", c"8MiB".into()),
            (c"demuxer-max-back-bytes", c"0".into()),
            (c"vd-lavc-threads", c"1".into()),
        ];
        for (name, value) in opts.iter().chain(more) {
            // SAFETY: valid C strings; before initialisation, as the API requires.
            unsafe { (lib.set_option_string)(handle, name.as_ptr(), value.as_ptr()) };
        }
        // SAFETY: called once on a created handle.
        let r = unsafe { (lib.initialize)(handle) };
        if r < 0 {
            let why = client.error_text(r);
            // SAFETY: the handle is ours and no other thread uses it.
            unsafe { (lib.terminate_destroy)(handle) };
            return Err(Error::Init(why));
        }
        Ok(Session {
            client,
            replies: 0,
            busy: std::cell::Cell::new(false),
            files: std::cell::RefCell::new(Vec::new()),
        })
    }

    /// Queues `args` and returns the id its [`Ev::Reply`] will carry.
    pub(in crate::mpv) fn ask(&mut self, args: &[&CStr]) -> u64 {
        self.replies += 1;
        self.client.command_with(self.replies, args);
        self.replies
    }

    /// Asks mpv to play `file` (paused); `busy` until its `END_FILE`.
    pub(in crate::mpv) fn load(&mut self, file: &CStr) -> u64 {
        self.busy.set(true);
        self.ask(&[c"loadfile", file, c"replace"])
    }

    /// A frame file mpv is about to write.
    pub(in crate::mpv) fn track(&self, file: &std::path::Path) {
        self.files.borrow_mut().push(file.to_path_buf());
    }

    /// `file` is written and read, or known not to come: no longer watched.
    pub(in crate::mpv) fn forget(&self, file: &std::path::Path) {
        self.files.borrow_mut().retain(|f| f != file);
    }

    /// Removes every frame file still watched (mpv is idle or gone: nothing writes them now).
    pub(in crate::mpv) fn sweep(&self) {
        for f in self.files.borrow_mut().drain(..) {
            let _ = std::fs::remove_file(f);
        }
    }

    pub(in crate::mpv) fn busy(&self) -> bool {
        self.busy.get()
    }

    /// The next event, waiting at most `secs`.
    pub(in crate::mpv) fn wait(&self, secs: f64) -> Ev {
        // SAFETY: the handle is live; the event is read before the next wait.
        let ev = unsafe { &*(self.client.lib.wait_event)(self.client.handle, secs) };
        match ev.event_id {
            0 => Ev::None,
            ffi::EVENT_SHUTDOWN => Ev::Shutdown,
            ffi::EVENT_COMMAND_REPLY => Ev::Reply {
                id: ev.reply_userdata,
                error: ev.error,
            },
            ffi::EVENT_FILE_LOADED => Ev::FileLoaded,
            ffi::EVENT_END_FILE => {
                self.busy.set(false);
                Ev::EndFile {
                    // SAFETY: END_FILE carries an mpv_event_end_file (NULL checked).
                    error: ev.data.is_null()
                        || unsafe { (*(ev.data as *const ffi::mpv_event_end_file)).reason }
                            == ffi::END_ERROR,
                }
            }
            ffi::EVENT_PLAYBACK_RESTART => Ev::Restart,
            _ => Ev::Other,
        }
    }

    /// A string option or property as mpv reports it (the tests read the options back).
    #[cfg(test)]
    pub(in crate::mpv) fn string(&self, name: &CStr) -> Option<String> {
        self.client
            .get_string(name)
            .map(|s| s.to_string_lossy().into_owned())
    }

    pub(in crate::mpv) fn duration(&self) -> Option<f64> {
        self.client.get_double(c"duration").filter(|d| *d > 0.0)
    }

    pub(in crate::mpv) fn client(&self) -> &Client {
        &self.client
    }

    /// Frees the handle here and now, and waits for it: what mpv writes is whole only then.
    pub(in crate::mpv) fn finish(self) {
        // SAFETY: the handle is ours; no other thread uses it.
        unsafe { (self.client.lib.terminate_destroy)(self.client.handle) };
    }

    /// Frees the handle on a reaper thread (it may wait on a stuck demuxer); marked in
    /// [`super::hang`] until it is done.
    pub(in crate::mpv) fn discard(self) {
        let token = super::hang::begin();
        // ponytail: if the OS refuses the thread the handle leaks (and stays counted, which
        // makes grabs refuse sooner); nothing better to do at that point.
        let _ = std::thread::Builder::new()
            .name("lucidra-mpv-reaper".into())
            .spawn(move || {
                let session = self; // (the whole struct moves, not just its pointer)
                // SAFETY: the handle is ours; no thread waits on it.
                unsafe { (session.client.lib.terminate_destroy)(session.client.handle) };
                // (mpv may have written a frame after its grab gave up)
                session.sweep();
                // the last one out gives the heap mpv and FFmpeg left behind back to the system
                drop(token);
                if super::hang::count() == 0 {
                    // ponytail: glibc only (a no-op on Windows and macOS, where the freed heap
                    // stays); the helper process of ADR 0018 makes this go away
                    crate::trim_heap();
                }
            });
    }
}
