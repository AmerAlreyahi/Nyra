// SPDX-License-Identifier: GPL-3.0-or-later
//! The library follows a file the Viewer trashed, brought back or renamed (AC-TR-1, AC-TR-3).
use super::*;
use crate::viewer::files::Change;

impl Library {
    /// The grid and the catalog follow `change` at once, and the database follows after it:
    /// a copy of the catalog without the item (or with its new name) is made off the UI thread
    /// and shown like any new catalog, then the file's root is scanned again (it sweeps the path
    /// that is gone, finds the file that came back, and re-reads a renamed one under its new
    /// path: the same asset, a content id).
    // ponytail: a rescan of the whole root per change (the scan queue keeps one waiting, so a run
    // of Dels costs two); a `Cmd::Moved(from, to)` that updates the one row (and the search
    // index) when a big library makes the walk felt.
    pub fn changed(&mut self, change: &Change) -> Task<Msg> {
        let Some(cat) = self.catalog.clone() else {
            return Task::none();
        };
        if let Some(root) = cat.root_of(change.path()) {
            self.send(Cmd::Rescan(Some(cat.roots[root].id)));
        }
        let (change, made_at) = (change.clone(), self.generation);
        Task::perform(
            crate::jobs::blocking("lucidra-library-edit", move || patched(&cat, &change)),
            move |r| Msg::Patched(made_at, r.flatten()),
        )
    }
}

/// `cat` with `change` made (`None`: nothing to show differently: a file that came back is the
/// scan's to show, and a file the catalog does not hold needs nothing).
fn patched(cat: &Catalog, change: &Change) -> Option<Arc<Catalog>> {
    let edited = match change {
        Change::Removed(path) => cat.without(cat.find(path)?),
        Change::Renamed { from, to } => cat.renamed(cat.find(from)?, to.file_name()?),
        Change::Added(_) => None,
    };
    edited.map(Arc::new)
}

#[cfg(test)]
#[path = "files_tests.rs"]
mod tests;
