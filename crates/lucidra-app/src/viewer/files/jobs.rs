// SPDX-License-Identifier: GPL-3.0-or-later
//! The blocking work of Del, Undo and F2: plain functions that touch the disk and answer with
//! the `Done` the Viewer reads. They run on a thread of their own (`Viewer::spawn`), never on the
//! UI thread; tests call them directly on real files.
use std::path::{Path, PathBuf};

use lucidra_platform::fileop::Failure;
use lucidra_platform::wallpaper::{Desktop, Previous, Scope, Spot, store};
use lucidra_platform::{rename, trash};

use super::Done;

/// `path` to the OS trash.
pub fn trash(path: PathBuf) -> Done {
    let result = trash::trash(&path);
    Done::Trashed { path, result }
}

/// Each `(path, place)` put back from the OS trash, in the order given (newest trash first).
pub fn restore(each: Vec<(PathBuf, usize)>) -> Done {
    Done::Restored(
        each.into_iter()
            .map(|(path, at)| {
                let result = trash::restore(&path);
                (path, at, result)
            })
            .collect(),
    )
}

/// `from` named `name` in its folder.
pub fn rename(from: PathBuf, name: String, undo: bool) -> Done {
    let result = rename::rename(&from, &name);
    Done::Renamed { from, result, undo }
}

/// An Undo of a rename: `current` gets the exact old path back (not UTF-8 safe names too).
pub fn rename_back(current: PathBuf, old: PathBuf) -> Done {
    let result = rename::rename_back(&current, &old);
    Done::Renamed {
        from: current,
        result,
        undo: true,
    }
}

/// Makes the wallpaper copy of `photo` in `dir` for the screens of `scope` and points the OS at it
/// (AC-WP-2, AC-WP-3). The answer carries what the screens showed before, when the OS says.
///
/// Order matters: what the OS shows now is read first (those copies, and the previous pictures
/// Undo needs, survive the clean-up); the copy is written whole before the OS is told of it; the
/// clean-up runs last and only when the OS accepted the new one.
pub fn wallpaper(
    desktop: &dyn Desktop,
    photo: &Path,
    scope: Scope,
    spot: Spot,
    dir: &Path,
) -> Done {
    Done::Wallpaper(wallpaper_set(desktop, photo, scope, spot, dir))
}

fn wallpaper_set(
    desktop: &dyn Desktop,
    photo: &Path,
    scope: Scope,
    spot: Spot,
    dir: &Path,
) -> Result<Option<Previous>, Failure> {
    let resolved = desktop.resolve(scope, spot)?;
    let previous = desktop.previous(&resolved.target);
    let mut keep = desktop.in_use();
    let meta = std::fs::metadata(photo).map_err(|e| Failure::of_io(&e))?;
    let modified = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_secs());
    let copy = store::copy_path(
        dir,
        &store::Source {
            photo,
            len: meta.len(),
            modified_secs: modified,
            room: resolved.room,
        },
    );
    // (the same photo, edit and screen size made this copy before: it is reused)
    let fresh = !copy.is_file();
    if fresh {
        lucidra_media::image::wallpaper::write_copy(photo, resolved.room, &copy).map_err(|e| {
            match e {
                lucidra_media::image::Error::Missing => Failure::Missing,
                lucidra_media::image::Error::Denied => Failure::Denied,
                other => Failure::Failed(other.to_string()),
            }
        })?;
    }
    if let Err(why) = desktop.set(&resolved.target, &copy) {
        // (a copy made for a set the OS refused is not left behind, unless the OS may already
        // use it: it is listed as shown, or the OS cannot say; the next clean-up decides)
        let may_be_used = desktop
            .in_use()
            .is_none_or(|used| used.iter().any(|p| p.file_name() == copy.file_name()));
        if fresh && !may_be_used {
            store::discard(&copy);
        }
        return Err(why);
    }
    // (`None`: the OS could not say what it shows: nothing is deleted)
    if let Some(k) = keep.as_mut() {
        k.push(copy);
    }
    store::prune(dir, keep.as_deref());
    Ok(previous)
}

/// Undo of a wallpaper: each screen gets its previous picture back.
pub fn wallpaper_back(desktop: &dyn Desktop, previous: Previous) -> Done {
    Done::WallpaperBack(
        previous
            .iter()
            .try_for_each(|(t, path)| desktop.set(t, path)),
    )
}
