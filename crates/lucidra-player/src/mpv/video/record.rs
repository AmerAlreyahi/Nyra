// SPDX-License-Identifier: GPL-3.0-or-later
//! Recording a live link (docs/specs/record-live.md): mpv writes what it has read and goes on reading into a file,
//! exactly as it came (nothing is encoded anew). It starts at what is on screen, and does not care whether the film
//! is paused or taken back meanwhile.
//! Written for every libmpv a system may have (0.34 and later know `dump-cache`).

use super::*;

/// The reply id of a recording (loads count up from 1).
pub(super) const RECORDED: u64 = 1 << 62;
/// What may wait to be shown, in memory: a minute or more of 4K.
const AHEAD: &CStr = c"256MiB";
/// The same on the disk, where a long pause waits.
const AHEAD_ON_DISK: &CStr = c"64GiB";
/// What can be gone back to.
const BEHIND: &CStr = c"64MiB";

/// A recording under way.
#[derive(Debug, Default)]
pub(super) struct Recording {
    /// It was asked for and its answer did not come yet.
    on: bool,
    on_disk: bool,
}

impl Core {
    /// Begins at the picture on screen; the file is there at once and grows.
    pub(super) fn record(&self, to: &Path) {
        {
            let mut s = self.shared();
            if std::mem::replace(&mut s.recording.on, true) {
                return;
            }
            s.recording.on_disk = false;
        }
        self.set_string(c"demuxer-max-bytes", AHEAD);
        self.set_string(c"demuxer-max-back-bytes", BEHIND);
        let from = self.get_double(c"time-pos").unwrap_or(0.0).max(0.0);
        let from = cstring(&format!("{from:.3}"));
        self.command_with(RECORDED, &[c"dump-cache", &from, c"no", &path_c(to)]);
        if self.shared().paused {
            self.record_behind();
        }
    }

    /// Ends it: the file gets its last part and its index ([`VideoEvent::Recorded`] follows).
    pub(super) fn record_stop(&self) {
        if self.shared().recording.on {
            // (an empty name: no more of it)
            self.command(&[c"dump-cache", c"0", c"no", c""]);
        }
    }

    /// The film falls behind what is recorded (a pause, a step back): what comes in waits on the disk from here
    /// on, beside the recording's own file, so that a long pause neither fills the memory nor leaves a hole.
    pub(super) fn record_behind(&self) {
        let mut s = self.shared();
        if !s.recording.on || std::mem::replace(&mut s.recording.on_disk, true) {
            return;
        }
        drop(s);
        self.set_string(c"cache-on-disk", c"yes");
        self.set_string(c"demuxer-max-bytes", AHEAD_ON_DISK);
    }

    /// Where what waits on the disk waits. mpv removes it again (on Linux and macOS it never has a name).
    pub(super) fn record_folder(&self, folder: &Path) {
        for name in [c"demuxer-cache-dir", c"cache-dir"] {
            self.set_string(name, &path_c(folder));
        }
    }

    /// The answer to [`Core::record`]: it ended, by [`Core::record_stop`], the link's end or an error.
    pub(super) fn recorded(&self, error: c_int, on_event: &dyn Fn(VideoEvent)) {
        let was = std::mem::take(&mut self.shared().recording);
        if !was.on {
            return;
        }
        if was.on_disk {
            self.set_string(c"cache-on-disk", c"no");
        }
        self.set_string(c"demuxer-max-bytes", AHEAD);
        on_event(VideoEvent::Recorded(match error < 0 {
            true => Err(self.error_text(error)),
            false => Ok(()),
        }));
    }

    /// Whether what plays has no end yet: it can't be wound to any place, and it is as long as what came so far.
    /// (A film on a plain web server that can't be wound says its real length at once.)
    pub(super) fn is_live(&self) -> bool {
        let on = |name: &CStr| {
            self.get_string(name)
                .is_some_and(|v| v.as_bytes() == b"yes")
        };
        let (Some(length), Some(read)) = (
            self.get_double(c"duration"),
            self.get_double(c"demuxer-cache-time"),
        ) else {
            return false;
        };
        (!on(c"seekable") || on(c"partially-seekable"))
            && !on(c"demuxer-cache-idle")
            && length <= read + 1.0
    }
}
