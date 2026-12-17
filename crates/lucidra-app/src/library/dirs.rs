// SPDX-License-Identifier: GPL-3.0-or-later
//! Finding a folder in the catalog.

use super::*;

/// A folder by what it is, not by its place in one catalog: its root's id and the names down to
/// it.
pub(super) fn dir_key(cat: &Catalog, d: u32) -> Option<(i64, Vec<std::ffi::OsString>)> {
    let mut names = Vec::new();
    let mut at = cat.dirs.get(d as usize)?;
    while let Some(p) = at.parent {
        names.push(at.name.clone());
        at = cat.dirs.get(p as usize)?;
    }
    names.reverse();
    Some((cat.roots.get(at.root as usize)?.id, names))
}

/// The folder `key` names in `cat` (its children searched by name, level by level).
pub(super) fn find_dir(cat: &Catalog, key: &(i64, Vec<std::ffi::OsString>)) -> Option<u32> {
    let r = cat.roots.iter().position(|r| r.id == key.0)?;
    let mut at = *cat.root_dirs.get(r)?;
    for name in &key.1 {
        at = *cat
            .dirs
            .get(at as usize)?
            .children
            .iter()
            .find(|&&c| cat.dirs.get(c as usize).is_some_and(|d| d.name == *name))?;
    }
    Some(at)
}

/// The folder holding `file` and its item, when the library has both (the file's folder is
/// found from the roots down by names: no scan of every folder).
pub fn dir_of_file(cat: &Catalog, file: &std::path::Path) -> Option<(u32, u32)> {
    let parent = file.parent()?;
    let name = file.file_name()?;
    for (r, root) in cat.roots.iter().enumerate() {
        let Ok(rel) = parent.strip_prefix(&root.path) else {
            continue;
        };
        let mut at = *cat.root_dirs.get(r)?;
        for part in rel.components() {
            at = *cat.dirs.get(at as usize)?.children.iter().find(|&&c| {
                cat.dirs
                    .get(c as usize)
                    .is_some_and(|d| d.name == part.as_os_str())
            })?;
        }
        let item = cat.dirs.get(at as usize)?.items.iter().find(|&&i| {
            cat.items
                .get(i as usize)
                .is_some_and(|it| *it.name == *name)
        })?;
        return Some((at, *item));
    }
    None
}
