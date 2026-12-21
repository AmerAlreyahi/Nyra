// SPDX-License-Identifier: GPL-3.0-or-later
//! The Trash page's messages and jobs. Every job runs on a worker thread; the UI thread only
//! applies answers.
use std::sync::Arc;
use std::time::Instant;

use iced::Task;
use lucidra_library::trash::{Key as RowKey, Row};
use lucidra_platform::fileop::Failure;

use super::{GRID, Trash};
use crate::app::{Message, Modal, State};
use crate::files::{self, Change, Slot, Sweep};
use crate::route::Route;
use crate::select::Act;

#[derive(Debug, Clone)]
pub enum Msg {
    /// Handles found for rows just recorded.
    Handles(Vec<(RowKey, Vec<u8>)>),
    /// The grid scrolled or was laid out: offset, height, width.
    Scrolled(f32, f32, f32),
    /// A press on tile `i` (a plain click selects), its check disc, a key on it.
    Press(usize),
    Check(usize),
    Key(usize, Act),
    /// Select all, Done, Ctrl+A.
    All,
    Done,
    /// Restore the selection, Restore all, one tile's menu.
    Restore,
    RestoreAll,
    /// Empty Trash…, and its card: confirm, cancel.
    AskEmpty,
    ConfirmEmpty,
    Cancel,
    /// Workers' answers.
    Swept(Sweep),
    Restored(Vec<(RowKey, Result<(), Failure>)>),
    Emptied(Vec<(RowKey, Result<(), Failure>)>),
    /// The beat that takes the note away.
    Beat(Instant),
}

impl State {
    /// After every message: the summary, the page opening and closing, rows that arrived, and the
    /// reconcile's triggers (the first idle after a scan, then once a day, and the page opening).
    pub(crate) fn follow_trash(&mut self) -> Task<Message> {
        if self.trash.summary != self.library.trash_summary || self.trash.count_label.is_empty() {
            self.trash.summary = self.library.trash_summary;
            self.trash.count_label = crate::view::library::group(self.trash.summary.count);
        }
        let here = self.route() == Route::Trash;
        let mut asks = false;
        match (here, self.trash.open) {
            (true, false) => {
                self.trash.open = true;
                self.trash.sweep_wanted = true;
                asks = true;
            }
            (false, true) => {
                self.trash.open = false;
                self.trash.rows = Arc::from(Vec::new());
                self.trash.keys.clear();
                self.trash.sel.clear();
                *self.trash.grid.borrow_mut() = None;
            }
            // (rows asked for by Empty Trash on the Storage card stay while its card is open)
            (false, false) if self.modal != Modal::EmptyTrash && !self.trash.rows.is_empty() => {
                self.trash.rows = Arc::from(Vec::new());
                self.trash.keys.clear();
            }
            _ => {}
        }
        // the first idle after the start's scan, and one a day
        if self.library.idles > self.trash.seen_idles {
            self.trash.seen_idles = self.library.idles;
            let due = self
                .trash
                .last_sweep
                .is_none_or(|t| super::now_ms() - t >= lucidra_library::trash::SWEEP_EVERY);
            if due && self.trash.summary.count > 0 {
                self.trash.sweep_wanted = true;
                asks = true;
            }
        }
        let mut tasks = Vec::new();
        if asks {
            self.trash.generation += 1;
            self.library
                .send(lucidra_library::Cmd::ListTrash(self.trash.generation));
        }
        if let Some((g, rows)) = self.library.trash_rows.take() {
            if g == self.trash.generation {
                self.set_rows(rows.clone());
                if std::mem::take(&mut self.trash.sweep_wanted) {
                    self.trash.last_sweep = Some(super::now_ms());
                    let wall = super::now_ms();
                    tasks.push(Task::perform(
                        crate::jobs::blocking("lucidra-trash-sweep", move || {
                            // (the expiry reads the trash clock, not the wall: a jump forward
                            // must not empty the Trash)
                            let now = lucidra_core::paths::data_dir()
                                .map_or(wall, |d| crate::trash_clock::now(&d, wall));
                            files::sweep(rows.to_vec(), now)
                        }),
                        |r| Message::Trash(Msg::Swept(r.unwrap_or_default())),
                    ));
                }
            } else {
                self.library.trash_rows = Some((g, rows));
            }
        }
        Task::batch(tasks)
    }

    fn set_rows(&mut self, rows: Arc<[Row]>) {
        // (a sweep without the page: nothing is kept for drawing; Empty Trash's card keeps them)
        if !self.trash.open && self.modal != Modal::EmptyTrash {
            return;
        }
        self.trash.keys = rows.iter().map(Trash::key_of).collect();
        self.trash.sel.keep_keys(&self.trash.keys);
        self.trash.rows = rows;
        *self.trash.grid.borrow_mut() = None;
    }

    pub(crate) fn trash_msg(&mut self, msg: Msg) -> Task<Message> {
        match msg {
            Msg::Handles(found) => {
                self.undo.set_handles(&found);
                if !found.is_empty() {
                    self.library.send(lucidra_library::Cmd::Handles(found));
                }
            }
            Msg::Scrolled(y, h, w) => self.trash.scroll = (y, h, w),
            Msg::Press(i) | Msg::Check(i) => self.trash_press(i),
            Msg::Key(i, act) => return self.trash_key(i, act),
            Msg::All | Msg::Done => match msg {
                Msg::All => self.trash.sel.select_all_keys(GRID, &self.trash.keys),
                _ => self.trash.sel.clear(),
            },
            Msg::Restore => {
                let rows: Vec<Slot> = self
                    .trash
                    .selected()
                    .into_iter()
                    .filter(|r| !self.trash.offline.contains(&r.key))
                    .map(|r| (r.key.clone(), r.handle.clone()))
                    .collect();
                return self.restore_job(rows);
            }
            Msg::RestoreAll => {
                let rows: Vec<Slot> = self
                    .trash
                    .rows
                    .iter()
                    .filter(|r| !self.trash.offline.contains(&r.key))
                    .map(|r| (r.key.clone(), r.handle.clone()))
                    .collect();
                return self.restore_job(rows);
            }
            Msg::AskEmpty => {
                // (from the Storage card the page is not open: its rows are asked for now, and
                // are here before the card's answer)
                let held = !self.trash.rows.is_empty() || self.library.trash_summary.count > 0;
                if !self.trash.busy && held {
                    if self.trash.rows.is_empty() {
                        self.trash.generation += 1;
                        self.library
                            .send(lucidra_library::Cmd::ListTrash(self.trash.generation));
                    }
                    self.modal = Modal::EmptyTrash;
                    return self.remember_focus();
                }
            }
            Msg::Cancel => return self.close_modal(),
            Msg::ConfirmEmpty => return self.empty_job(),
            Msg::Swept(sw) => return self.swept(sw),
            Msg::Restored(done) => return self.restored_rows(done),
            Msg::Emptied(done) => return self.emptied(done),
            Msg::Beat(t) => {
                if self.trash.note.as_ref().is_some_and(|(at, _)| {
                    t.saturating_duration_since(*at) >= crate::viewer::files::FAILED_FOR
                }) {
                    self.trash.note = None;
                }
            }
        }
        Task::none()
    }

    /// A plain click selects (there is no Viewer for a trashed file); Shift extends the range.
    fn trash_press(&mut self, i: usize) {
        let Some(&key) = self.trash.keys.get(i) else {
            return;
        };
        let held = lucidra_kit::wrap::held();
        match held.shift() {
            true => self
                .trash
                .sel
                .range_keys(GRID, &self.trash.keys, i, held.command()),
            false => self.trash.sel.toggle(GRID, key),
        }
    }

    fn trash_key(&mut self, i: usize, act: Act) -> Task<Message> {
        let n = self.trash.keys.len();
        match act {
            Act::Toggle => self.trash_press(i),
            Act::Clear => self.trash.sel.clear(),
            Act::Open => {
                // Enter restores the selection, or this tile when nothing is selected
                if let Some(&k) = self.trash.keys.get(i)
                    && !self.trash.sel.has(&k)
                {
                    self.trash.sel.toggle(GRID, k);
                }
                return self.trash_msg(Msg::Restore);
            }
            Act::Trash => {}
            // (an empty page has nothing to move over: `clamp(0, -1)` would panic)
            Act::Move { .. } if n == 0 => {}
            Act::Move { dx, dy, extend } => {
                let cols = self.trash_columns().max(1) as i32;
                let rtl = lucidra_kit::dir::rtl();
                let step = match (dx, dy) {
                    (dx, 0) => {
                        if rtl {
                            -dx
                        } else {
                            dx
                        }
                    }
                    (_, dy) => dy * cols,
                };
                let j = (i as i32 + step).clamp(0, n as i32 - 1) as usize;
                match extend {
                    true => self.trash.sel.range_keys(GRID, &self.trash.keys, j, false),
                    false => {
                        if let Some(&k) = self.trash.keys.get(j) {
                            self.trash.sel.set_cursor_pub(k);
                        }
                    }
                }
            }
        }
        Task::none()
    }

    /// How many tiles a row of the page's grid holds now.
    pub(crate) fn trash_columns(&self) -> usize {
        self.trash_grid()
            .map_or(1, |g| match g.rows.first().map(|r| r.kind) {
                Some(crate::grid::Kind::Tiles { items }) => (items.1 - items.0) as usize,
                _ => 1,
            })
    }

    fn restore_job(&mut self, rows: Vec<Slot>) -> Task<Message> {
        if self.trash.busy || rows.is_empty() {
            return Task::none();
        }
        self.trash.busy = true;
        Task::perform(
            crate::jobs::blocking("lucidra-trash-restore", move || files::restore_rows(rows)),
            |r| Message::Trash(Msg::Restored(r.unwrap_or_default())),
        )
    }

    fn empty_job(&mut self) -> Task<Message> {
        let closed = self.close_modal();
        if self.trash.busy {
            return closed;
        }
        let rows: Vec<Slot> = self
            .trash
            .rows
            .iter()
            .filter(|r| !self.trash.offline.contains(&r.key))
            .map(|r| (r.key.clone(), r.handle.clone()))
            .collect();
        self.trash.busy = true;
        Task::batch([
            closed,
            Task::perform(
                crate::jobs::blocking("lucidra-trash-empty", move || files::purge(rows)),
                |r| Message::Trash(Msg::Emptied(r.unwrap_or_default())),
            ),
        ])
    }

    fn swept(&mut self, sw: Sweep) -> Task<Message> {
        self.trash.offline = sw.offline.into_iter().collect();
        if !sw.handles.is_empty() {
            self.library.send(lucidra_library::Cmd::Handles(sw.handles));
        }
        if !sw.drop.is_empty() {
            self.library.send(lucidra_library::Cmd::Untrash(sw.drop));
        }
        if self.trash.open {
            self.trash.generation += 1;
            self.library
                .send(lucidra_library::Cmd::ListTrash(self.trash.generation));
        }
        Task::none()
    }

    /// The rows restored leave the page in one update, reach their grids in one catalog update,
    /// and leave the Undo stack; a failure is said once.
    fn restored_rows(&mut self, done: Vec<(RowKey, Result<(), Failure>)>) -> Task<Message> {
        self.trash.busy = false;
        let s = crate::i18n::s();
        let ok: Vec<RowKey> = done
            .iter()
            .filter(|(_, r)| r.is_ok())
            .map(|(k, _)| k.clone())
            .collect();
        let failed = done
            .iter()
            .filter_map(|(_, r)| r.as_ref().err())
            .collect::<Vec<_>>();
        let done_failed_denied: Vec<RowKey> = done
            .iter()
            .filter(|(_, r)| matches!(r, Err(Failure::Denied)))
            .map(|(k, _)| k.clone())
            .collect();
        let mut line = Vec::new();
        if !ok.is_empty() {
            line.push(crate::i18n::fmt(s.tr_restored_n, &[&ok.len()]));
        }
        if let Some(why) = failed.first() {
            line.push(format!(
                "{} {}",
                crate::i18n::fmt(s.tr_restore_failed_n, &[&failed.len()]),
                crate::viewer::files::words::failure(why, s)
            ));
        }
        self.trash.note = (!line.is_empty()).then(|| (self.now, line.join(" ")));
        let changes: Vec<Change> = ok.iter().map(|k| Change::Added(k.0.clone())).collect();
        self.undo.forget_paths(ok.iter().map(|k| k.0.as_path()));
        self.trash.sel.clear();
        self.library.send(lucidra_library::Cmd::Untrash(ok));
        if self.trash.open {
            self.trash.generation += 1;
            self.library
                .send(lucidra_library::Cmd::ListTrash(self.trash.generation));
        }
        let shown = self.show_in_trash(&done_failed_denied);
        Task::batch([
            self.library.changed_many(&changes).map(Message::Library),
            shown,
        ])
    }

    /// macOS, moving out of the Trash refused (privacy protection): "Show in Trash" instead, the item
    /// revealed in Finder (the user drags it out or uses Put Back).
    fn show_in_trash(&self, denied: &[RowKey]) -> Task<Message> {
        if !cfg!(target_os = "macos") {
            return Task::none();
        }
        let Some(h) = denied
            .first()
            .and_then(|k| self.trash.rows.iter().find(|r| r.key == *k))
            .and_then(|r| r.handle.clone())
        else {
            return Task::none();
        };
        Task::perform(
            crate::jobs::blocking("lucidra-reveal", move || {
                let p = std::path::PathBuf::from(String::from_utf8_lossy(&h).into_owned());
                let _ = lucidra_platform::reveal::show_in_folder(&p);
            }),
            |_| Message::Trash(Msg::Beat(std::time::Instant::now())),
        )
    }

    fn emptied(&mut self, done: Vec<(RowKey, Result<(), Failure>)>) -> Task<Message> {
        self.trash.busy = false;
        let s = crate::i18n::s();
        let gone: Vec<RowKey> = done
            .iter()
            .filter(|(_, r)| r.is_ok())
            .map(|(k, _)| k.clone())
            .collect();
        let mut line = vec![crate::i18n::fmt(s.tr_emptied_n, &[&gone.len()])];
        // what could not be deleted keeps its row (the Trash page still lists it), and is said
        let failed: Vec<&Failure> = done.iter().filter_map(|(_, r)| r.as_ref().err()).collect();
        if let Some(why) = failed.first() {
            line.push(format!(
                "{} {}",
                crate::i18n::fmt(s.tr_empty_failed_n, &[&failed.len()]),
                crate::viewer::files::words::failure(why, s)
            ));
        }
        if !self.trash.offline.is_empty() {
            line.push(crate::i18n::fmt(
                s.tr_kept_offline_n,
                &[&self.trash.offline.len()],
            ));
        }
        self.trash.note = Some((self.now, line.join(" ")));
        self.trash.sel.clear();
        self.library.send(lucidra_library::Cmd::Untrash(gone));
        if self.trash.open {
            self.trash.generation += 1;
            self.library
                .send(lucidra_library::Cmd::ListTrash(self.trash.generation));
        }
        Task::none()
    }
}
