// SPDX-License-Identifier: GPL-3.0-or-later
//! Editing a catalog in memory after the user moved, renamed or trashed a file (the Viewer's Del
//! and F2): the grid drops or renames the item at once, and the root's rescan that follows makes
//! the database say the same. Never touches the disk or SQLite; the copies are made off the UI
//! thread by the caller.
use std::ffi::OsStr;
use std::path::{Component, Path};

use crate::catalog::Catalog;
use crate::kind::Kind;

impl Catalog {
    /// The root (an index into `roots`) whose folder holds `path`: the deepest, when roots nest.
    pub fn root_of(&self, path: &Path) -> Option<usize> {
        (0..self.roots.len())
            .filter(|&i| path.starts_with(&self.roots[i].path))
            .max_by_key(|&i| self.roots[i].path.components().count())
    }

    /// The item at `path`, by walking the folder tree (no search of the whole catalog).
    pub fn find(&self, path: &Path) -> Option<u32> {
        let root = self.root_of(path)?;
        let rel = path.strip_prefix(&self.roots[root].path).ok()?;
        let mut names: Vec<&OsStr> = rel
            .components()
            .filter_map(|c| match c {
                Component::Normal(n) => Some(n),
                _ => None,
            })
            .collect();
        let file = names.pop()?;
        let mut dir = *self.root_dirs.get(root)?;
        for part in names {
            dir = *self.dirs[dir as usize]
                .children
                .iter()
                .find(|&&c| *self.dirs[c as usize].name == *part)?;
        }
        self.dirs[dir as usize]
            .items
            .iter()
            .copied()
            .find(|&i| *self.items[i as usize].name == *file)
    }

    /// The catalog without `item`: every index after it moves down by one (folders' lists, the
    /// Timeline, the songs), and the counts and sizes follow.
    pub fn without(&self, item: u32) -> Option<Catalog> {
        let gone = self.items.get(item as usize)?;
        let mut c = self.clone();
        let (kind, size, mut dir) = (gone.kind, gone.size, Some(gone.dir));
        c.items.remove(item as usize);
        c.item_ids = std::mem::take(&mut c.item_ids)
            .into_iter()
            .filter(|(i, _)| *i != item)
            .map(|(i, id)| (if i > item { i - 1 } else { i }, id))
            .collect();
        match kind {
            Kind::Image => c.images -= 1,
            Kind::Video => c.videos -= 1,
            Kind::Audio => c.audio -= 1,
        }
        c.dirs[gone.dir as usize].bytes -= size;
        c.sizes.by_kind[crate::catalog::Sizes::slot(kind)] -= size;
        c.sizes.by_root[c.dirs[gone.dir as usize].root as usize] -= size;
        while let Some(d) = dir {
            c.dirs[d as usize].total -= 1;
            dir = c.dirs[d as usize].parent;
        }
        let shift = |i: &mut u32| {
            if *i > item {
                *i -= 1;
            }
        };
        for d in &mut c.dirs {
            d.items.retain(|&i| i != item);
            d.items.iter_mut().for_each(shift);
        }
        c.timeline.retain(|&i| i != item);
        c.timeline.iter_mut().for_each(shift);
        c.songs.retain(|s| s.item != item);
        for s in &mut c.songs {
            shift(&mut s.item);
        }
        Some(c)
    }

    /// The catalog with `item` marked (or unmarked) as a favourite (the grid and the Viewer show
    /// it at once; the database follows from `Cmd::Favorite`).
    pub fn favored(&self, item: u32, on: bool) -> Option<Catalog> {
        self.items.get(item as usize)?;
        let mut c = self.clone();
        c.items[item as usize].favorite = on;
        Some(c)
    }

    /// The catalog with `item` named `name` (the same asset, a new path).
    pub fn renamed(&self, item: u32, name: &OsStr) -> Option<Catalog> {
        self.items.get(item as usize)?;
        let mut c = self.clone();
        c.items[item as usize].name = name.into();
        Some(c)
    }
}

#[cfg(test)]
#[path = "edit_tests.rs"]
mod tests;
