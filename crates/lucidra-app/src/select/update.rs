// SPDX-License-Identifier: GPL-3.0-or-later
//! The selection's messages and the one place a tile press is decided (AC-SEL-1..4): every grid's
//! tile sends `Message::Tile`, so a plain click opens, Ctrl/Cmd starts or toggles, Shift selects a
//! range, and no grid can open a tile on its own (`library::Msg::Open` is built here only).
use std::collections::HashSet;
use std::time::Instant;

use iced::Task;
use lucidra_platform::fileop::Failure;

use super::actions::{Ask, Target};
use super::drag;
use super::keys::{self, Act};
use super::state::{Key, Selection};
use crate::app::{Message, State};
use crate::library::{self, From, Which};

#[derive(Debug, Clone)]
pub enum Msg {
    /// The disc of a tile (its hover check or ring) was pressed.
    Check(u32, Key, From),
    /// A key on the focused tile.
    Key(u32, Key, From, Act),
    /// The tile menu's Select (a right-click on a tile).
    Pick(Key),
    /// The mode bar's Select all, Ctrl/Cmd+A, Done and ✕.
    All,
    AllKey,
    Done,
    /// A day header's Select day (`true`) or Deselect day.
    Day(u32, bool),
    /// The action bar.
    Favorite,
    Trash,
    /// A tile menu's Move to Trash on one tile that is not selected.
    TrashTile(Key),
    /// The rectangle drag over empty space.
    Sweep(lucidra_kit::drag::Sweep),
    /// A frame of the clock while a rectangle is held (the edge scroll).
    Frame(Instant),
    /// The delete card: Move to Trash, "Don't ask again", and (the dim, Esc, Cancel) away.
    Confirm,
    DontAsk,
    Cancel,
    /// The tile the keyboard went to takes the focus (sent once it is built, so the tree it is
    /// found in already carries its id).
    FocusNow(Key),
    /// The worker's answer.
    Trashed(Vec<Target>, Vec<(std::path::PathBuf, Result<(), Failure>)>),
}

impl State {
    /// A press on tile `item` (asset `key`) of the grid on screen.
    pub(crate) fn tile_press(&mut self, item: u32, key: Key, from: From) -> Task<Message> {
        let Some(which) = self.library_grid().filter(|_| from != From::Cover) else {
            return self.open_tile(item, key, from);
        };
        let held = lucidra_kit::wrap::held();
        let (ctrl, shift) = (held.command(), held.shift());
        let selecting = self.select.active_in(which);
        match (selecting, ctrl, shift) {
            (false, false, false) => self.open_tile(item, key, from),
            (_, ctrl, true) => self.select_range(which, key, ctrl),
            _ => {
                self.select.toggle(which, key);
                Task::none()
            }
        }
    }

    /// The only place an item is opened from a grid.
    pub(crate) fn open_tile(&mut self, item: u32, key: Key, from: From) -> Task<Message> {
        self.library_msg(library::Msg::Open(item, key.asset, from))
    }

    fn select_range(&mut self, which: Which, key: Key, add: bool) -> Task<Message> {
        let lib = &self.library;
        if let Some(cat) = lib.catalog.as_ref() {
            let order = lib.items_of(which);
            if let Some(to) = Selection::position(cat, order, &key) {
                self.select.range(which, cat, order, to, add);
            }
        }
        Task::none()
    }

    pub(crate) fn select_msg(&mut self, msg: Msg) -> Task<Message> {
        let grid = self.library_grid();
        match msg {
            Msg::Check(item, key, from) => {
                let _ = (item, from);
                let Some(which) = grid else {
                    return Task::none();
                };
                match lucidra_kit::wrap::held().shift() {
                    true => return self.select_range(which, key, false),
                    false => self.select.toggle(which, key),
                }
            }
            Msg::Pick(key) => {
                if let Some(which) = grid {
                    self.select.toggle(which, key);
                }
            }
            Msg::Key(item, key, from, act) => return self.tile_key(grid, item, key, from, act),
            Msg::All | Msg::AllKey => {
                // (Ctrl+A with a field or a dialog having the keys is not the grid's)
                if let (Some(which), Some(cat)) = (grid, self.library.catalog.as_ref()) {
                    let order = self.library.items_of(which);
                    self.select.select_all(which, cat, order);
                }
            }
            Msg::Done => self.select.clear(),
            Msg::Day(sec, on) => {
                if let (Some(which), Some(cat)) = (grid, self.library.catalog.as_ref()) {
                    let (sections, _) = self.library.sections_of(which);
                    if let Some(&s) = sections.get(sec as usize) {
                        self.select
                            .day(which, cat, self.library.items_of(which), s, on);
                    }
                }
            }
            Msg::Favorite => return self.favorite_selected(),
            Msg::Trash => {
                if let Some(which) = self.select.grid() {
                    let files = self.targets_of(which, None);
                    return self.ask_trash(Ask {
                        files,
                        dont_ask: false,
                        viewer: false,
                    });
                }
            }
            Msg::TrashTile(key) => {
                if let Some(which) = grid {
                    let files = self.targets_of(which, Some(key));
                    return self.ask_trash(Ask {
                        files,
                        dont_ask: false,
                        viewer: false,
                    });
                }
            }
            Msg::Sweep(s) => return self.sweep(grid, s),
            Msg::Frame(now) => return self.sweep_frame(now),
            Msg::Confirm => return self.trash_confirmed(),
            Msg::DontAsk => {
                if let Some(a) = self.trash_ask.as_mut() {
                    a.dont_ask = !a.dont_ask;
                }
            }
            Msg::Cancel => {
                self.trash_cancelled();
                return self.close_modal();
            }
            Msg::FocusNow(key) => {
                return iced::widget::operation::focus(iced::widget::Id::from(key.tile_id()));
            }
            Msg::Trashed(files, answers) => return self.trashed(files, answers),
        }
        Task::none()
    }

    /// A key on the focused tile.
    fn tile_key(
        &mut self,
        grid: Option<Which>,
        item: u32,
        key: Key,
        from: From,
        act: Act,
    ) -> Task<Message> {
        let Some(which) = grid else {
            return Task::none();
        };
        match act {
            Act::Toggle => self.select.toggle(which, key),
            Act::Open => return self.open_tile(item, key, from),
            // (Esc with nothing selected is the window's: it ends a search, and so on)
            Act::Clear => match self.select.active() {
                true => self.select.clear(),
                false => return self.update(Message::Escape),
            },
            Act::Trash => {
                // (the selection when the tile is part of one, else the tile)
                let only = (!self.select.has(&key)).then_some(key);
                let files = self.targets_of(which, only);
                return self.ask_trash(Ask {
                    files,
                    dont_ask: false,
                    viewer: false,
                });
            }
            Act::Move { dx, dy, extend } => return self.move_cursor(which, key, dx, dy, extend),
        }
        Task::none()
    }

    /// An arrow: the keyboard's tile moves (and the selection extends from the anchor with Shift);
    /// the grid scrolls to show it and it takes the focus.
    fn move_cursor(
        &mut self,
        which: Which,
        from: Key,
        dx: i32,
        dy: i32,
        extend: bool,
    ) -> Task<Message> {
        let shape = self.shape_of(Some(which));
        let Some(w) = self.library.laid_width(which) else {
            return Task::none();
        };
        let grid = self.library.layout(which, w as f32, shape);
        let lib = &self.library;
        let Some(cat) = lib.catalog.as_ref() else {
            return Task::none();
        };
        let order = lib.items_of(which);
        let Some(k) = Selection::position(cat, order, &from) else {
            return Task::none();
        };
        let Some(j) = keys::step(
            &grid,
            k as u32,
            dx,
            dy,
            lucidra_kit::dir::rtl(),
            order.len() as u32,
        ) else {
            return Task::none();
        };
        let to = Key::of(&cat.items[order[j as usize] as usize]);
        match extend {
            true => {
                if !self.select.active_in(which) {
                    self.select.set_anchor(from);
                }
                self.select.range(which, cat, order, j as usize, false);
            }
            false => self.select.set_cursor(to),
        }
        self.select.focus = Some(to);
        // the grid shows the tile (a row above or below the screen)
        let (y, h) = (
            self.library.scroll.get(&which).map_or(0.0, |v| v.0),
            self.library.scroll.get(&which).map_or(0.0, |v| v.1),
        );
        match grid.place(j) {
            Some((_, ty, _, th)) if ty < y || ty + th > y + h => {
                let want = if ty < y { ty - 8.0 } else { ty + th - h + 8.0 };
                self.library
                    .scroll_to(which, want.max(0.0))
                    .map(Message::Library)
            }
            _ => Task::none(),
        }
    }

    /// The tile the keyboard went to takes the focus once it is built (a scroll puts it on
    /// screen a message later).
    pub(crate) fn follow_select(&mut self) -> Task<Message> {
        self.reconcile_selection();
        let Some(key) = self.select.focus else {
            return Task::none();
        };
        let Some(which) = self.select.grid() else {
            self.select.focus = None;
            return Task::none();
        };
        let shape = self.shape_of(Some(which));
        let Some(w) = self.library.laid_width(which) else {
            return Task::none();
        };
        let grid = self.library.layout(which, w as f32, shape);
        let (y, h) = self
            .library
            .scroll
            .get(&which)
            .map_or((0.0, 0.0), |v| (v.0, v.1));
        let lib = &self.library;
        let Some(cat) = lib.catalog.as_ref() else {
            return Task::none();
        };
        let order = lib.items_of(which);
        let built = Selection::position(cat, order, &key)
            .and_then(|k| grid.place(k as u32))
            .is_some_and(|(_, ty, _, th)| ty + th > y - h && ty < y + 2.0 * h);
        if !built {
            return Task::none();
        }
        self.select.focus = None;
        Task::done(Message::Select(Msg::FocusNow(key)))
    }

    /// The selection follows the grid: another page clears it; a new catalog, a filter or a new
    /// search keeps what is still shown (`reconcile`).
    fn reconcile_selection(&mut self) {
        let Some(sel) = self.select.grid() else {
            self.select.seen = None;
            return;
        };
        // (a grid under the Viewer, a dialog or the Player is not "left": it is covered)
        let Some(now) = self.library_grid() else {
            return;
        };
        let stamp = self.library.select_stamp();
        let generation = self.library.generation;
        let folder_moved = matches!((sel, now), (Which::Folder(_), Which::Folder(_)))
            && self.select.seen.is_some_and(|(_, g, _)| g != generation);
        if now != sel && !folder_moved {
            self.select.clear();
            return;
        }
        if folder_moved {
            self.select.retarget(now);
        }
        let seen = (now, generation, stamp);
        if self.select.seen != Some(seen) {
            self.select.seen = Some(seen);
            if let Some(cat) = self.library.catalog.as_ref() {
                self.select.reconcile(cat, self.library.items_of(now));
            }
        }
    }

    /// A rectangle: it starts where the press was, follows the pointer, and selects the tiles it
    /// touches (Ctrl/Cmd adds to what was selected).
    fn sweep(&mut self, grid: Option<Which>, s: lucidra_kit::drag::Sweep) -> Task<Message> {
        use lucidra_kit::drag::Sweep as S;
        // (the Years level shows covers, not items: nothing to sweep there)
        let Some(which) =
            grid.filter(|w| self.zoom_of(Some(*w)) != lucidra_core::zoom::Zoom::Years)
        else {
            return Task::none();
        };
        let (y, h) = self
            .library
            .scroll
            .get(&which)
            .map_or((0.0, 0.0), |v| (v.0, v.1));
        match s {
            S::Start(p) => {
                let base: HashSet<Key> = match lucidra_kit::wrap::held().command()
                    && self.select.grid() == Some(which)
                {
                    true => self.select.keys_clone(),
                    false => HashSet::new(),
                };
                let at = iced::Point::new(p.x, p.y + y);
                self.select.sweep = Some(drag::Sweeping::new(at, p, base, h));
            }
            S::Move(p) => {
                if let Some(sw) = self.select.sweep.as_mut() {
                    sw.to = iced::Point::new(p.x, p.y + y);
                    sw.view = p;
                }
                self.sweep_select(which);
            }
            S::End => self.select.sweep = None,
        }
        Task::none()
    }

    /// The tiles the rectangle touches now, over what was selected before it.
    fn sweep_select(&mut self, which: Which) {
        let shape = self.shape_of(Some(which));
        let Some(w) = self.library.laid_width(which) else {
            return;
        };
        let grid = self.library.layout(which, w as f32, shape);
        let Some(sw) = self.select.sweep.as_ref() else {
            return;
        };
        let hits = drag::touched(&grid, sw.from, sw.to);
        let (Some(cat), order) = (self.library.catalog.as_ref(), self.library.items_of(which))
        else {
            return;
        };
        let mut keys = sw.base.clone();
        keys.extend(
            hits.iter()
                .filter_map(|&k| order.get(k as usize))
                .filter_map(|&i| cat.items.get(i as usize))
                .map(Key::of),
        );
        self.select.set_keys(which, keys);
    }

    /// While the rectangle is held near the top or bottom edge the grid scrolls, and the
    /// rectangle keeps growing (its far end is the pointer in content coordinates).
    pub(crate) fn sweep_frame(&mut self, now: Instant) -> Task<Message> {
        let Some(which) = self.library_grid() else {
            return Task::none();
        };
        let Some(sw) = self.select.sweep.as_mut() else {
            return Task::none();
        };
        let dt = sw.last.replace(now).map_or(0.0, |t| {
            now.saturating_duration_since(t).as_secs_f32().min(0.05)
        });
        let speed = drag::scroll_speed(sw.view.y, sw.height);
        if speed == 0.0 || dt == 0.0 {
            return Task::none();
        }
        let shape = self.shape_of(Some(which));
        let content = self
            .laid(which, shape)
            .map_or(0.0, |g| g.height + self.clearance().max(16.0));
        let (y, h) = self
            .library
            .scroll
            .get(&which)
            .map_or((0.0, 0.0), |v| (v.0, v.1));
        let to = (y + speed * dt).clamp(0.0, (content - h).max(0.0));
        if (to - y).abs() < 0.01 {
            return Task::none();
        }
        if let Some(sw) = self.select.sweep.as_mut() {
            sw.to.y = sw.view.y + to;
        }
        self.sweep_select(which);
        self.library.scroll_to(which, to).map(Message::Library)
    }

    /// The grid `which` as the view last laid it out.
    fn laid(
        &self,
        which: Which,
        shape: crate::zoom::shape::Shape,
    ) -> Option<std::rc::Rc<crate::grid::Grid>> {
        let w = self.library.laid_width(which)?;
        Some(self.library.layout(which, w as f32, shape))
    }
}
