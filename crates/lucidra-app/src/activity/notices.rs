// SPDX-License-Identifier: GPL-3.0-or-later
//! Notices: one list, three ways to show (ADR 0027 §7). Raised only through `Notices::notify`
//! (the toast host's single entry, guard `ac_act_guard_one_notify`).
//!
//! - Error or Warning with an action: the page banner (one at a time) and the history.
//! - Info: a toast and the history.
//! - A keyed condition (a drive that is offline) replaces its own entry in place and is removed
//!   when the condition ends.
//!
//! The history is this session only, at most [`KEEP`] entries, oldest dropped first (§8).
use std::collections::VecDeque;
use std::path::PathBuf;
use std::time::{Duration, Instant};

/// Entries kept (ADR 0027 §8).
pub const KEEP: usize = 50;
/// How long an info toast stays.
pub const TOAST_FOR: Duration = lucidra_kit::motion::COPIED_FOR;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Severity {
    Info,
    Warning,
    Error,
}

/// A condition that can end: its notice is replaced, then removed, never repeated.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Key {
    DriveOffline(i64),
    Unreadable(i64),
    Indexing,
    /// An update that could not be verified or installed.
    Update,
    /// Sidecars that could not be written (one entry, replaced by the next pass's count).
    Sidecars,
}

/// What happened, as data: the words are made when drawn, in the language then in use.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum What {
    /// `Drive D: disconnected`: the drive's name and the photos on it.
    DriveOffline {
        drive: String,
        photos: u64,
    },
    Unreadable {
        count: u64,
    },
    /// Indexing stopped (the library could not be written): how many files are already done.
    IndexingStopped {
        done: u64,
    },
    SaverOn,
    Copied,
    PathCopied,
    /// A playlist file with nothing Nyra can play.
    PlaylistEmpty,
    /// A server was disconnected, but its key or some of its pictures could not be removed.
    ServerLeft,
    /// Something of a server's was to be changed as a file is.
    ReadOnly,
    /// The server did not take a favourite.
    HeartFailed,
    /// A drive did not let go of its disc.
    DriveKeeps,
    /// "Nyra 0.2.0 is ready · Restart now · Later": once per version (R2); stays until answered.
    UpdateReady {
        version: String,
    },
    /// "Updated to Nyra 0.2.0": after the first start of a new version.
    Updated {
        version: String,
    },
    /// The update could not be verified or installed ("Update failed · Retry").
    UpdateFailed,
    /// XMP sidecars could not be written: how many.
    SidecarsFailed {
        count: u64,
    },
}

impl What {
    /// A toast that stays until the user answers it, instead of leaving after `TOAST_FOR`.
    pub fn stays(&self) -> bool {
        matches!(self, What::UpdateReady { .. })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    /// Settings › Library on that root.
    Show(i64),
    /// Opens the notice's list in the card.
    Details,
    TryAgain,
    /// Settings is not asked: the update is applied again.
    RetryUpdate,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Notice {
    pub id: u64,
    pub key: Option<Key>,
    pub what: What,
    pub severity: Severity,
    pub at: Instant,
    pub action: Option<Action>,
    /// Files it lists (unreadable: at most 50).
    pub paths: Vec<PathBuf>,
    /// The banner's ✕ was pressed: hidden until the condition changes. The entry stays.
    pub banner_hidden: bool,
}

#[derive(Debug, Clone, Default)]
pub struct Notices {
    /// Newest first.
    list: VecDeque<Notice>,
    next: u64,
    /// The info toast showing and since when.
    pub toast: Option<(u64, Instant)>,
    /// The notice whose file list is open in the card.
    pub expanded: Option<u64>,
}

/// A notice to raise.
#[derive(Debug, Clone)]
pub struct New {
    pub what: What,
    pub severity: Severity,
    pub key: Option<Key>,
    pub action: Option<Action>,
    pub paths: Vec<PathBuf>,
}

impl New {
    pub fn info(what: What) -> New {
        New {
            what,
            severity: Severity::Info,
            key: None,
            action: None,
            paths: Vec::new(),
        }
    }
}

impl Notices {
    /// Raises `n`. A notice with a key replaces the one with that key in place; its banner stays
    /// hidden unless what it says changed. An Info notice also shows as a toast.
    pub fn notify(&mut self, n: New, now: Instant) -> u64 {
        let place = n
            .key
            .and_then(|k| self.list.iter().position(|o| o.key == Some(k)));
        let id = match place {
            Some(i) => {
                let old = &mut self.list[i];
                let same = old.what == n.what;
                old.what = n.what;
                old.severity = n.severity;
                old.action = n.action;
                old.paths = n.paths;
                old.at = now;
                old.banner_hidden = old.banner_hidden && same;
                old.id
            }
            None => {
                self.next += 1;
                self.list.push_front(Notice {
                    id: self.next,
                    key: n.key,
                    what: n.what,
                    severity: n.severity,
                    at: now,
                    action: n.action,
                    paths: n.paths,
                    banner_hidden: false,
                });
                self.list.truncate(KEEP);
                self.next
            }
        };
        if n.severity == Severity::Info {
            self.toast = Some((id, now));
        }
        id
    }

    /// The condition behind `key` ended: its entry goes.
    pub fn resolve(&mut self, key: Key) {
        let gone: Vec<u64> = self
            .list
            .iter()
            .filter(|n| n.key == Some(key))
            .map(|n| n.id)
            .collect();
        for id in gone {
            self.dismiss(id);
        }
    }

    pub fn dismiss(&mut self, id: u64) {
        self.list.retain(|n| n.id != id);
        if self.toast.is_some_and(|(t, _)| t == id) {
            self.toast = None;
        }
        if self.expanded == Some(id) {
            self.expanded = None;
        }
    }

    pub fn clear(&mut self) {
        self.list.clear();
        self.toast = None;
        self.expanded = None;
    }

    /// Hides one notice's banner (the history keeps it).
    pub fn hide_banner(&mut self, id: u64) {
        if let Some(n) = self.list.iter_mut().find(|n| n.id == id) {
            n.banner_hidden = true;
        }
    }

    pub fn get(&self, id: u64) -> Option<&Notice> {
        self.list.iter().find(|n| n.id == id)
    }

    /// The history, newest first.
    pub fn iter(&self) -> impl Iterator<Item = &Notice> {
        self.list.iter()
    }

    pub fn len(&self) -> usize {
        self.list.len()
    }

    pub fn is_empty(&self) -> bool {
        self.list.is_empty()
    }

    /// Open notices of severity Error (the pill's count).
    pub fn errors(&self) -> u32 {
        self.list
            .iter()
            .filter(|n| n.severity == Severity::Error)
            .count() as u32
    }

    /// The page banner: Error or Warning, with an action, not hidden; the highest severity, then
    /// the newest (the list is newest first, `max_by_key` keeps the last of equals so scan
    /// from the back).
    pub fn banner(&self) -> Option<&Notice> {
        self.list
            .iter()
            .rev()
            .filter(|n| n.severity >= Severity::Warning && n.action.is_some() && !n.banner_hidden)
            .max_by_key(|n| n.severity)
    }

    /// The toast on screen, if any.
    pub fn toast_notice(&self) -> Option<&Notice> {
        self.toast.and_then(|(id, _)| self.get(id))
    }

    /// The toast will leave by itself (so the beat is wanted): not one that waits for an answer.
    pub fn toast_expires(&self) -> bool {
        self.toast_notice().is_some_and(|n| !n.what.stays())
    }

    /// Takes the toast away once it has been up for `TOAST_FOR`.
    pub fn expire(&mut self, now: Instant) {
        if self.toast_expires()
            && self
                .toast
                .is_some_and(|(_, at)| now.saturating_duration_since(at) >= TOAST_FOR)
        {
            self.toast = None;
        }
    }
}

#[cfg(test)]
#[path = "notices_tests.rs"]
mod tests;
