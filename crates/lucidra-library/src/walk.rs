// SPDX-License-Identifier: GPL-3.0-or-later
//! The parallel folder walk (ADR 0013 §4): a few threads share a stack of folders; each lists one
//! folder, pushes its subfolders and hands each media file (by extension) to `visit` on the same
//! thread, so the per-file work (stat, lookup, probe, hash) runs in parallel too. No crate: `std`
//! threads, a mutex and a condvar (jwalk / ignore would add rayon or a regex engine for what is a
//! work stack). Symbolic links are not followed (no cycles, no file indexed twice).
// ponytail: symlinked files and folders are skipped; follow file links (dedup by quick_id) if
// people keep media behind links.
use std::ffi::OsStr;
use std::fs;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Condvar, Mutex};
use std::time::Duration;

use crate::kind::{self, Kind};

/// Folders skipped by name (any case) when "Skip hidden and system folders" is on (the design's
/// `.thumbnails`, `$RECYCLE.BIN`, `AppData` and similar), besides every name starting with `.`
/// and, on Windows, folders with the hidden or system attribute.
pub const SKIPPED: &[&str] = &[
    "node_modules",
    "$recycle.bin",
    "system volume information",
    "appdata",
    "__pycache__",
    "@eadir",
    "#recycle",
    "#snapshot",
    "lost+found",
];

/// Folder name endings that are app bundles or libraries managed by another app (macOS packages).
const PACKAGES: &[&str] = &[".app", ".photoslibrary", ".bundle", ".framework", ".lrdata"];

/// A media file the walk found.
#[derive(Debug, Clone)]
pub struct Found {
    pub path: PathBuf,
    /// Relative to the root.
    pub rel: PathBuf,
    pub kind: Kind,
    pub size: u64,
    /// Modified time, UTC milliseconds (0 when the OS gives none).
    pub mtime: i64,
}

/// What a walk saw besides the files.
#[derive(Debug, Default)]
pub struct Counts {
    pub folders: AtomicU64,
    /// Folders that could not be listed (permission, gone meanwhile).
    pub unreadable: AtomicU64,
    /// The folders (absolute) not looked at in full: could not be listed, an entry of them failed,
    /// or a file's visit panicked. A sweep leaves everything under them alone (ADR 0024 §7).
    partial: Mutex<Vec<PathBuf>>,
    /// The films' notes (`.nfo`) met, absolute, without their extension (docs/specs/films.md).
    notes: Mutex<Vec<PathBuf>>,
}

impl Counts {
    fn mark_partial(&self, dir: &Path) {
        self.partial
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push(dir.to_path_buf());
    }

    /// The films' notes met, relative to `root`.
    pub fn notes_under(&self, root: &Path) -> Vec<PathBuf> {
        let all = self.notes.lock().unwrap_or_else(|e| e.into_inner());
        all.iter()
            .filter_map(|n| Some(n.strip_prefix(root).ok()?.to_path_buf()))
            .collect()
    }

    /// The folders the walk did not look at in full, relative to `root` (`""`: the root itself).
    pub fn partial_under(&self, root: &Path) -> Vec<PathBuf> {
        let dirs = self.partial.lock().unwrap_or_else(|e| e.into_inner());
        dirs.iter()
            .map(|d| d.strip_prefix(root).unwrap_or(d).to_path_buf())
            .collect()
    }
}

/// Whether a folder named `name` is skipped (`hidden`: the OS says hidden / system).
pub fn skip_folder(name: &OsStr, hidden: bool, skip_hidden: bool) -> bool {
    if !skip_hidden {
        return false;
    }
    // (checked on the bytes: a name that is not UTF-8 is still hidden when it starts with a dot)
    if hidden || name.as_encoded_bytes().starts_with(b".") {
        return true;
    }
    let Some(n) = name.to_str() else {
        return false;
    };
    let lower = n.to_lowercase();
    SKIPPED.contains(&lower.as_str()) || PACKAGES.iter().any(|p| lower.ends_with(p))
}

struct Work {
    stack: Vec<PathBuf>,
    /// Workers listing a folder now (the walk ends when none is and the stack is empty).
    busy: usize,
}

/// How often a thread waiting for folders looks at `cancel` again (nothing else wakes it then).
const WAIT: Duration = Duration::from_millis(100);

/// Walks `root` on `threads` threads (each with its own `state`, made by `init`), calling
/// `visit(state, found)` for every media file. Returns when every folder is listed or `cancel`
/// is set (then soon: each thread checks it between entries). A panic while visiting a file (a
/// decoder's bug) skips that file; one while listing a folder skips the folder: the walk always
/// ends.
#[allow(clippy::too_many_arguments)] // (the walk's inputs and its three callbacks)
pub fn walk<S>(
    root: &Path,
    threads: usize,
    skip_hidden: bool,
    cancel: &AtomicBool,
    counts: &Counts,
    init: impl Fn() -> S + Sync,
    visit: impl Fn(&mut S, Found) + Sync,
    finish: impl Fn(S) + Sync,
) {
    let work = Mutex::new(Work {
        stack: vec![root.to_path_buf()],
        busy: 0,
    });
    let wake = Condvar::new();
    std::thread::scope(|scope| {
        for i in 0..threads.max(1) {
            let (work, wake, init, visit, finish) = (&work, &wake, &init, &visit, &finish);
            let spawned = std::thread::Builder::new()
                .name(format!("lucidra-index-{i}"))
                .spawn_scoped(scope, move || {
                    let mut state = init();
                    loop {
                        let dir = {
                            let mut w = work.lock().unwrap_or_else(|e| e.into_inner());
                            loop {
                                if cancel.load(Ordering::Relaxed)
                                    || (w.stack.is_empty() && w.busy == 0)
                                {
                                    wake.notify_all();
                                    drop(w);
                                    return finish(state);
                                }
                                if let Some(d) = w.stack.pop() {
                                    w.busy += 1;
                                    break d;
                                }
                                w = wake
                                    .wait_timeout(w, WAIT)
                                    .unwrap_or_else(|e| e.into_inner())
                                    .0;
                            }
                        };
                        // (`busy` is given back whatever happens in there)
                        let subdirs = catch_unwind(AssertUnwindSafe(|| {
                            list(&dir, root, skip_hidden, cancel, counts, &mut state, visit)
                        }))
                        .unwrap_or_else(|_| {
                            counts.mark_partial(&dir);
                            Vec::new()
                        });
                        let mut w = work.lock().unwrap_or_else(|e| e.into_inner());
                        w.busy -= 1;
                        let n = subdirs.len();
                        w.stack.extend(subdirs);
                        drop(w);
                        match n {
                            0 => wake.notify_all(),
                            1 => wake.notify_one(),
                            _ => wake.notify_all(),
                        }
                    }
                });
            if spawned.is_err() && i == 0 {
                // (the OS refused every thread: walk here, on one)
                let mut state = init();
                let mut stack = vec![root.to_path_buf()];
                while let Some(d) = stack.pop() {
                    if cancel.load(Ordering::Relaxed) {
                        break;
                    }
                    stack.extend(list(
                        &d,
                        root,
                        skip_hidden,
                        cancel,
                        counts,
                        &mut state,
                        &visit,
                    ));
                }
                return finish(state);
            }
        }
    });
}

/// Lists `dir`: visits its media files, returns its subfolders to walk.
fn list<S>(
    dir: &Path,
    root: &Path,
    skip_hidden: bool,
    cancel: &AtomicBool,
    counts: &Counts,
    state: &mut S,
    visit: &(impl Fn(&mut S, Found) + Sync),
) -> Vec<PathBuf> {
    counts.folders.fetch_add(1, Ordering::Relaxed);
    let Ok(entries) = fs::read_dir(dir) else {
        counts.unreadable.fetch_add(1, Ordering::Relaxed);
        counts.mark_partial(dir);
        return Vec::new();
    };
    let mut subdirs = Vec::new();
    let mut partial = false;
    for entry in entries {
        if cancel.load(Ordering::Relaxed) {
            break;
        }
        let Ok(entry) = entry else {
            partial = true;
            continue;
        };
        let Ok(ft) = entry.file_type() else {
            partial = true;
            continue;
        };
        let path = entry.path();
        if ft.is_dir() {
            if !skip_folder(&entry.file_name(), os_hidden(&entry), skip_hidden) {
                subdirs.push(path);
            }
            continue;
        }
        if !ft.is_file() {
            continue; // links, devices, FIFOs, sockets
        }
        // (a cover Nyra put beside copied songs is no photo of the user's)
        if entry.file_name() == lucidra_core::folder_art::OWN {
            continue;
        }
        let Some(kind) = kind::by_extension(&path) else {
            if path
                .extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("nfo"))
            {
                let mut notes = counts.notes.lock().unwrap_or_else(|e| e.into_inner());
                notes.push(path.with_extension(""));
            }
            continue;
        };
        let Ok(meta) = entry.metadata() else {
            partial = true;
            continue;
        };
        if meta.len() == 0 {
            // an empty file is no media (and every empty file has the same content id: the
            // first one's kind would be every one's)
            continue;
        }
        let mtime = meta
            .modified()
            .ok()
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map_or(0, |d| d.as_millis() as i64);
        let rel = path.strip_prefix(root).unwrap_or(&path).to_path_buf();
        let found = Found {
            path,
            rel,
            kind,
            size: meta.len(),
            mtime,
        };
        if catch_unwind(AssertUnwindSafe(|| visit(state, found))).is_err() {
            eprintln!("nyra: indexing a file panicked; skipped");
            partial = true;
        }
    }
    if partial {
        counts.mark_partial(dir);
    }
    subdirs
}

/// The OS marks the entry hidden or system: Windows' attributes, macOS' hidden flag (`~/Library`
/// has it: app caches full of images); elsewhere names do it.
fn os_hidden(entry: &fs::DirEntry) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        const HIDDEN: u32 = 0x2;
        const SYSTEM: u32 = 0x4;
        entry
            .metadata()
            .is_ok_and(|m| m.file_attributes() & (HIDDEN | SYSTEM) != 0)
    }
    #[cfg(target_os = "macos")]
    {
        use std::os::macos::fs::MetadataExt;
        const UF_HIDDEN: u32 = 0x0000_8000;
        entry
            .metadata()
            .is_ok_and(|m| m.st_flags() & UF_HIDDEN != 0)
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        let _ = entry;
        false
    }
}

#[cfg(test)]
#[path = "walk_tests.rs"]
mod tests;
