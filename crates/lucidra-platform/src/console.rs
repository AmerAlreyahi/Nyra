// SPDX-License-Identifier: GPL-3.0-or-later
//! The terminal a Windows GUI-subsystem build was started from.
//!
//! Ported from OpenCircle (https://github.com/AmerAlreyahi/OpenCircle), src/main.rs
//! `attach_parent_console`. MIT License, Copyright (c) 2026 Amer Zuher Alreyahi — see
//! LICENSES/MIT-OpenCircle.txt. Lucidra modifications: GPL-3.0-or-later.

/// Windows: when started from a terminal, write stdout / stderr to it (a GUI-subsystem exe has
/// none of its own). A redirect (file, pipe) is already valid and is kept. A double-click has no
/// parent console: nothing happens, and no console window ever opens. Elsewhere: nothing.
///
/// Limit: `cmd.exe` does not wait for a GUI exe, so its prompt may print before the output
/// (`start /wait lucidra --version`, or PowerShell, which waits).
pub fn attach_parent() {
    #[cfg(windows)]
    windows::attach_parent();
}

#[cfg(windows)]
mod windows {
    use std::os::windows::io::IntoRawHandle;

    use windows_sys::Win32::System::Console::{
        ATTACH_PARENT_PROCESS, AttachConsole, GetStdHandle, STD_ERROR_HANDLE, STD_OUTPUT_HANDLE,
        SetStdHandle,
    };

    pub fn attach_parent() {
        // SAFETY: plain Win32 calls with no pointers; the opened console handle is leaked on
        // purpose (it is the process's stdout / stderr from now on).
        unsafe {
            if AttachConsole(ATTACH_PARENT_PROCESS) == 0 {
                return; // a double-click (or a service): no console to join
            }
            for which in [STD_OUTPUT_HANDLE, STD_ERROR_HANDLE] {
                let h = GetStdHandle(which);
                if h != 0 && h != -1 {
                    continue; // redirected: keep it
                }
                if let Ok(console) = std::fs::OpenOptions::new().write(true).open("CONOUT$") {
                    SetStdHandle(which, console.into_raw_handle() as isize);
                }
            }
        }
    }
}
