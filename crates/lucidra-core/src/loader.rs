// SPDX-License-Identifier: GPL-3.0-or-later
//! Loading a system library at run time (ADR 0010 §2, ADR 0020): libmpv and libheif are never
//! linked, so the app starts without them and shows a card where they are missing. One loader
//! for both: the candidates in order, the failures listed for "Show details", and on Windows
//! the hardened search.
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use libloading::Library;

/// `var`'s value as the one library to use instead of the search (a custom build, tests), when
/// it is set and not empty.
pub fn env_candidate(var: &str) -> Option<PathBuf> {
    std::env::var_os(var)
        .filter(|p| !p.is_empty())
        .map(PathBuf::from)
}

/// Loads the first of `candidates` that loads and that `resolve` accepts (it looks the symbols
/// up). A relative name goes to the OS search; an absolute path that is not there is skipped
/// quietly. The error lists what was tried, one line per candidate (empty when nothing was
/// there to try). A failure is not remembered: callers load again next time, so installing the
/// library needs no restart.
pub fn load<T>(
    candidates: &[PathBuf],
    resolve: impl Fn(Library, &Path) -> Result<T, libloading::Error>,
) -> Result<T, String> {
    let mut tried = Vec::new();
    for path in candidates {
        if path.is_absolute() && !path.exists() {
            continue;
        }
        match open(path) {
            Ok(lib) => match resolve(lib, path) {
                Ok(found) => return Ok(found),
                Err(e) => tried.push(format!("{}: {e}", path.display())),
            },
            Err(e) => tried.push(format!("{}: {e}", path.display())),
        }
    }
    Err(tried.join("\n"))
}

/// The library `slot` holds, or the one `load` makes now. Only a success is kept (leaked: its
/// function pointers point into it for the life of the process); a failure is looked at again
/// on the next call.
pub fn keep<T>(
    slot: &Mutex<Option<&'static T>>,
    load: impl FnOnce() -> Result<T, String>,
) -> Result<&'static T, String> {
    let mut held = slot.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(found) = *held {
        return Ok(found);
    }
    let found: &'static T = Box::leak(Box::new(load()?));
    *held = Some(found);
    Ok(found)
}

/// Opens one candidate. Windows: the DLL's own folder, the app's folder and System32 only
/// (`LOAD_LIBRARY_SEARCH_*`), for it and for the DLLs it needs, so a planted DLL in the working
/// folder or on the PATH is never picked up.
pub fn open(path: &Path) -> Result<Library, libloading::Error> {
    #[cfg(windows)]
    {
        use libloading::os::windows as win;
        let flags = win::LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR
            | win::LOAD_LIBRARY_SEARCH_APPLICATION_DIR
            | win::LOAD_LIBRARY_SEARCH_SYSTEM32;
        // SAFETY: loading a library runs its initialisers, which have no preconditions on our side.
        unsafe { win::Library::load_with_flags(path, flags) }.map(Library::from)
    }
    #[cfg(not(windows))]
    // SAFETY: as above.
    unsafe {
        Library::new(path)
    }
}

#[cfg(test)]
#[path = "loader_tests.rs"]
mod tests;
