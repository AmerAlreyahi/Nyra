// SPDX-License-Identifier: GPL-3.0-or-later
//! The moments kept in a film (docs/specs/bookmarks.md): Shift+B keeps one, the page behind the player's menu
//! lists them, the seek bar flags them. They live in `bookmarks.toml` on this computer; the film is never written to.
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Instant;

use iced::Task;
use lucidra_core::bookmarks::{self, Bookmarks, Mark};

use super::{Key, Menu, Msg, Video, key};

/// The name field's id.
pub const FIELD: &str = "video-mark-name";

#[derive(Debug, Clone)]
pub enum Marks {
    /// What is kept of the film of this key.
    Loaded(String, u64, Vec<Mark>),
    /// Keep this moment.
    Here,
    /// To the moment, to its name, and it away (each: the one at this time).
    Go(f64),
    Name(f64),
    Typed(String),
    /// The name as typed, or the old one back.
    Keep,
    Leave,
    Remove(f64),
    Undo,
    Over(Option<f64>),
    /// They could not be written.
    Failed,
}

/// A few words on what was just done, with its button, for a moment.
#[derive(Debug, Clone, PartialEq)]
pub enum Noted {
    Added(f64),
    Removed(Mark),
}

#[derive(Debug, Clone, Default)]
pub struct Marking {
    /// `bookmarks.toml` (`None`: nothing is kept, in tests and with `--no-settings`).
    pub file: Option<PathBuf>,
    /// The film's, in order.
    pub list: Vec<Mark>,
    /// The film's size, by which it is known after it moved (0: not known).
    size: u64,
    /// The pointer's row, and the one being named with what is typed.
    pub over: Option<f64>,
    pub naming: Option<(f64, String)>,
    pub note: Option<(Noted, Instant)>,
}

/// A film's list as the file has it.
fn read(file: &std::path::Path, film: &std::path::Path, key: &str) -> (u64, Vec<Mark>) {
    let size = match lucidra_core::remote::is_remote(film) {
        true => 0,
        false => std::fs::metadata(film).map_or(0, |m| m.len()),
    };
    let _one = WRITES.lock().unwrap_or_else(|e| e.into_inner());
    (size, Bookmarks::load(file).of(key, size))
}

/// One reader or writer at a time, and the last write of each film: an older one that comes late changes nothing.
static WRITES: Mutex<Option<HashMap<String, u64>>> = Mutex::new(None);
static NEXT: AtomicU64 = AtomicU64::new(1);

fn write(
    file: &std::path::Path,
    film: String,
    size: u64,
    list: Vec<Mark>,
    nth: u64,
) -> std::io::Result<()> {
    let mut last = WRITES.lock().unwrap_or_else(|e| e.into_inner());
    let last = last.get_or_insert_default().entry(film.clone());
    let last = last.or_default();
    if *last > nth {
        return Ok(());
    }
    *last = nth;
    // (read again: another window may have kept something meanwhile)
    let mut all = Bookmarks::load(file);
    all.set(&film, size, list);
    all.save(file)
}

impl Marking {
    /// Another film: what stays is where they are kept.
    pub(super) fn next(&mut self) -> Marking {
        Marking {
            file: self.file.take(),
            ..Marking::default()
        }
    }

    fn find(&self, at: f64) -> Option<usize> {
        self.list.iter().position(|m| m.at == at)
    }

    /// The moment at `at` s exactly, as the seek bar gives a flag's.
    pub fn flagged(&self, at: f32) -> Option<&Mark> {
        self.list.iter().find(|m| m.at as f32 == at)
    }
}

impl Video {
    /// Moments can be kept in what plays: a film on a disk or a server, not a link.
    pub fn markable(&self) -> bool {
        self.path.is_some() && !self.online() && self.disc.disc.is_none()
    }

    /// The film's moments, from the file.
    pub(super) fn load_marks(&self) -> Task<Msg> {
        let (Some(file), Some(film), true) = (&self.marks.file, &self.path, self.markable()) else {
            return Task::none();
        };
        let (file, film, name) = (file.clone(), film.clone(), key(film));
        let job = crate::jobs::blocking("lucidra-bookmarks", {
            let name = name.clone();
            move || read(&file, &film, &name)
        });
        Task::perform(job, move |found| {
            let (size, list) = found.unwrap_or_default();
            Msg::Marks(Marks::Loaded(name.clone(), size, list))
        })
    }

    fn save_marks(&self) -> Task<Msg> {
        let (Some(file), Some(film)) = (&self.marks.file, &self.path) else {
            return Task::none();
        };
        let (file, film) = (file.clone(), key(film));
        let (size, list) = (self.marks.size, self.marks.list.clone());
        let nth = NEXT.fetch_add(1, Ordering::Relaxed);
        // (started now: a moment kept just before the window closes is written too)
        let job = crate::jobs::at_once("lucidra-bookmarks", move || {
            write(&file, film, size, list, nth).is_ok()
        });
        Task::perform(job, |ok| ok == Some(true)).then(|ok| match ok {
            true => Task::none(),
            false => Task::done(Msg::Marks(Marks::Failed)),
        })
    }

    pub(super) fn mark(&mut self, msg: Marks) -> Task<Msg> {
        match msg {
            Marks::Loaded(film, size, list) => {
                if self.path.as_deref().map(key) != Some(film) {
                    return Task::none(); // an earlier film's
                }
                self.marks.size = size;
                // (one kept before the file was read: it goes among them)
                let early = std::mem::replace(&mut self.marks.list, list);
                for m in &early {
                    bookmarks::add(&mut self.marks.list, m.at);
                }
                if !early.is_empty() {
                    return self.save_marks();
                }
            }
            Marks::Here => {
                if !self.playable() || self.duration.is_none_or(|d| d <= 0.0) {
                    return Task::none();
                }
                if !self.markable() {
                    self.say(crate::i18n::s().p_marks_link.to_string());
                    return Task::none();
                }
                let now = self.position_now();
                let Some((i, new)) = bookmarks::add(&mut self.marks.list, now) else {
                    return Task::none();
                };
                // (the page shows it in its list)
                if self.menu != Some(Menu::Marks) {
                    self.noted(Noted::Added(self.marks.list[i].at));
                }
                if new {
                    return self.save_marks();
                }
            }
            Marks::Go(at) => {
                self.marks.note = None;
                self.resume = None;
                self.seek_to(at, true);
            }
            Marks::Name(at) => {
                let Some(i) = self.marks.find(at) else {
                    return Task::none();
                };
                let name = self.marks.list[i].name.clone();
                self.marks.naming = Some((at, name));
                self.marks.note = None;
                self.menu = Some(Menu::Marks);
                self.show_chrome();
                return Task::batch([
                    iced::widget::operation::focus(FIELD),
                    iced::widget::operation::select_all(FIELD),
                ]);
            }
            Marks::Typed(text) => {
                if let Some((_, typed)) = &mut self.marks.naming {
                    *typed = text;
                }
            }
            Marks::Keep => {
                let Some((at, typed)) = self.marks.naming.take() else {
                    return Task::none();
                };
                let name = bookmarks::named(&typed);
                let Some(i) = self.marks.find(at) else {
                    return Task::none();
                };
                let old = std::mem::replace(&mut self.marks.list[i].name, name);
                if old != self.marks.list[i].name {
                    return self.save_marks();
                }
            }
            Marks::Leave => self.marks.naming = None,
            Marks::Remove(at) => {
                let Some(i) = self.marks.find(at) else {
                    return Task::none();
                };
                let gone = self.marks.list.remove(i);
                self.marks.over = None;
                self.noted(Noted::Removed(gone));
                return self.save_marks();
            }
            Marks::Undo => {
                if let Some((Noted::Removed(mark), _)) = self.marks.note.take()
                    && let Some((i, true)) = bookmarks::add(&mut self.marks.list, mark.at)
                {
                    self.marks.list[i] = mark;
                    return self.save_marks();
                }
            }
            Marks::Over(at) => self.marks.over = at,
            Marks::Failed => self.say(crate::i18n::s().p_marks_failed.to_string()),
        }
        Task::none()
    }

    fn noted(&mut self, what: Noted) {
        self.saved = None;
        self.marks.note = Some((what, Instant::now()));
    }

    /// The note has been up long enough.
    pub(super) fn marks_beat(&mut self, now: Instant) {
        let over =
            |since: Instant| now.saturating_duration_since(since) >= lucidra_kit::motion::TOAST_FOR;
        if self.marks.note.as_ref().is_some_and(|n| over(n.1)) {
            self.marks.note = None;
        }
    }

    /// After every message: a name is kept when something else is used, and the page's pictures are made.
    pub(super) fn sync_marks(&mut self) -> Task<Msg> {
        if self.failure.is_some() {
            self.cut.open = None;
        }
        if !self.cutting() && self.menu == Some(Menu::Copy) {
            self.menu = None;
        }
        let open = self.menu == Some(Menu::Marks) && self.covers();
        let kept = match open {
            true => Task::none(),
            false => self.mark(Marks::Keep),
        };
        if !open {
            self.marks.over = None;
        }
        let at = match open {
            true => self.marks.list.iter().map(|m| m.at as f32).collect(),
            false if self.cutting() => self.strip(),
            false => self.cast_moment().into_iter().collect(),
        };
        Task::batch([kept, self.seek_page(at)])
    }

    /// Another control ends the naming, the name kept (a press on a field or Esc has its own way).
    pub(super) fn ends_naming(msg: &Msg) -> bool {
        matches!(
            msg,
            Msg::Key(_)
                | Msg::PlayPause
                | Msg::Seek(_)
                | Msg::Menu(_)
                | Msg::Marks(Marks::Here | Marks::Go(_) | Marks::Name(_) | Marks::Remove(_))
        ) && !matches!(msg, Msg::Key(Key::Bookmark))
    }

    /// Goldens: these are kept in the film.
    #[doc(hidden)]
    pub fn test_marks(&mut self, list: Vec<Mark>) {
        self.marks.list = list;
    }
}

#[cfg(test)]
#[path = "marks_tests.rs"]
mod tests;
