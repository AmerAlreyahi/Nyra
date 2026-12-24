// SPDX-License-Identifier: GPL-3.0-or-later
//! libmpv for Windows names `vulkan-1.dll` in its import table: where the PC has none, Nyra's own
//! empty one (`crates/lucidra-vulkan-stub`, shipped as `compat\vulkan-1.dll`) is loaded first. Windows
//! then finds a module of that name already in the process and libmpv loads.
use libloading::os::windows::{LOAD_LIBRARY_SEARCH_SYSTEM32, Library};

/// Before libmpv is loaded. The system's own always wins; no search outside the system folder and
/// the app's own (nobody can plant one).
pub(super) fn stand_in() {
    let Some(ours) = (std::env::current_exe().ok())
        .and_then(|exe| Some(exe.parent()?.join("compat").join("vulkan-1.dll")))
    else {
        return;
    };
    // SAFETY: the system's Vulkan loader, or our stub: neither runs anything of note when loaded.
    let loaded = unsafe {
        Library::load_with_flags("vulkan-1.dll", LOAD_LIBRARY_SEARCH_SYSTEM32)
            .or_else(|_| Library::load_with_flags(ours, 0))
    };
    // (kept for the life of the process, as libmpv is; none at all: libmpv's own error is shown)
    if let Ok(lib) = loaded {
        std::mem::forget(lib);
    }
}
