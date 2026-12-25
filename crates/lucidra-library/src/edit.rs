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
        // (a server's item has a folder of its own, which the tree leaves out: its id is in it)
        let of_server = lucidra_core::remote::parse(path);
        if of_server.is_some() {
            names.pop();
        }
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
            .find(|&i| match &of_server {
                Some(at) => self.items[i as usize].id == at.id(),
                None => *self.items[i as usize].name == *file,
            })
    }

    /// The catalog without `item`: every index after it moves down by one (folders' lists, the
    /// Timeline, the songs), and the counts and sizes follow.
    pub fn without(&self, item: u32) -> Option<Catalog> {
        self.without_many(&[item])
    }

    /// The catalog without every item in `gone` (any order; one that is not there is ignored):
    /// ONE pass and one copy however many (a selection of 1,000 trashes is not 1,000 copies).
    /// `None`: nothing to remove.
    pub fn without_many(&self, gone: &[u32]) -> Option<Catalog> {
        let mut drop = vec![false; self.items.len()];
        let mut any = false;
        for &i in gone {
            if let Some(d) = drop.get_mut(i as usize) {
                any |= !std::mem::replace(d, true);
            }
        }
        if !any {
            return None;
        }
        // where each item goes (`u32::MAX`: gone)
        let mut at = Vec::with_capacity(drop.len());
        let mut next = 0u32;
        for &d in &drop {
            at.push(if d { u32::MAX } else { next });
            next += u32::from(!d);
        }
        let mut c = self.clone();
        for (it, _) in self.items.iter().zip(&drop).filter(|(_, d)| **d) {
            match it.kind {
                Kind::Image => c.images -= 1,
                Kind::Video => c.videos -= 1,
                Kind::Audio => c.audio -= 1,
            }
            c.dirs[it.dir as usize].bytes -= it.size;
            // ponytail: saturating: a hand-made catalog (tests) may not carry sizes; a real one does
            let (slot, root) = (
                crate::catalog::Sizes::slot(it.kind),
                c.dirs[it.dir as usize].root as usize,
            );
            c.sizes.by_kind[slot] = c.sizes.by_kind[slot].saturating_sub(it.size);
            if let Some(b) = c.sizes.by_root.get_mut(root) {
                *b = b.saturating_sub(it.size);
            }
            let mut dir = Some(it.dir);
            while let Some(d) = dir {
                c.dirs[d as usize].total -= 1;
                dir = c.dirs[d as usize].parent;
            }
        }
        let mut i = 0;
        c.items.retain(|_| {
            i += 1;
            !drop[i - 1]
        });
        c.item_ids = std::mem::take(&mut c.item_ids)
            .into_iter()
            .filter(|(i, _)| at[*i as usize] != u32::MAX)
            .map(|(i, id)| (at[i as usize], id))
            .collect();
        let remap = |list: &mut Vec<u32>| {
            list.retain(|&i| at[i as usize] != u32::MAX);
            list.iter_mut().for_each(|i| *i = at[*i as usize]);
        };
        for d in &mut c.dirs {
            remap(&mut d.items);
        }
        remap(&mut c.timeline);
        c.films.retain(|f| at[f.item as usize] != u32::MAX);
        for f in &mut c.films {
            f.item = at[f.item as usize];
            f.poster = f.poster.map(|p| at[p as usize]).filter(|p| *p != u32::MAX);
        }
        c.both.retain(|b| at[b.0 as usize] != u32::MAX);
        c.both.iter_mut().for_each(|b| b.0 = at[b.0 as usize]);
        c.songs.retain(|s| at[s.item as usize] != u32::MAX);
        for s in &mut c.songs {
            s.item = at[s.item as usize];
        }
        Some(c)
    }

    /// The catalog with every item in `items` marked (or unmarked): one copy for the batch.
    pub fn favored_many(&self, items: &[u32], on: bool) -> Option<Catalog> {
        let mut c = self.clone();
        let mut any = false;
        for &i in items {
            if let Some(it) = c.items.get_mut(i as usize) {
                it.favorite = on;
                any = true;
            }
        }
        any.then_some(c)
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
