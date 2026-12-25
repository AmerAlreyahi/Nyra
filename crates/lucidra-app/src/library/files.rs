// SPDX-License-Identifier: GPL-3.0-or-later
//! The library follows a file the Viewer trashed, brought back or renamed (AC-TR-1, AC-TR-3).
use super::*;
use crate::files::Change;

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
        self.changed_many(std::slice::from_ref(change))
    }

    /// `changed` for a batch: ONE copy of the catalog and one rescan per root however many files
    /// (1,000 trashes are not 1,000 copies: AC-SEL-5).
    pub fn changed_many(&mut self, changes: &[Change]) -> Task<Msg> {
        let Some(cat) = self.catalog.clone() else {
            return Task::none();
        };
        let mut roots = Vec::new();
        for change in changes {
            if let Some(root) = cat.root_of(change.path()) {
                let id = cat.roots[root].id;
                if !roots.contains(&id) {
                    roots.push(id);
                }
            }
        }
        for id in roots {
            self.send(Cmd::Rescan(Some(id)));
        }
        let (changes, made_at) = (changes.to_vec(), self.generation);
        Task::perform(
            crate::jobs::blocking("lucidra-library-edit", move || patched(&cat, &changes)),
            move |r| Msg::Patched(made_at, r.flatten()),
        )
    }
}

/// `cat` with `changes` made (`None`: nothing to show differently: a file that came back is the
/// scan's to show, and a file the catalog does not hold needs nothing). Every removal is one
/// pass (`Catalog::without_many`); renames follow one by one (names do not move indexes).
fn patched(cat: &Catalog, changes: &[Change]) -> Option<Arc<Catalog>> {
    let gone: Vec<u32> = changes
        .iter()
        .filter_map(|c| match c {
            Change::Removed(path) => cat.find(path),
            _ => None,
        })
        .collect();
    let mut edited = (!gone.is_empty())
        .then(|| cat.without_many(&gone))
        .flatten();
    for change in changes {
        if let Change::Renamed { from, to } = change {
            let base = edited.as_ref().unwrap_or(cat);
            let next = base.find(from).zip(to.file_name());
            if let Some((i, name)) = next
                && let Some(c) = base.renamed(i, name)
            {
                edited = Some(c);
            }
        }
    }
    edited.map(Arc::new)
}

/// `patched` for the selection's guard test (one pass for a batch).
#[cfg(test)]
pub(crate) fn patched_for_tests(cat: &Catalog, changes: &[Change]) -> Option<Arc<Catalog>> {
    patched(cat, changes)
}

#[cfg(test)]
#[path = "files_tests.rs"]
mod tests;
